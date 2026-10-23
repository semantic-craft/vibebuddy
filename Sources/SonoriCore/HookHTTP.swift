import Foundation
import Network
import OSLog

/// One bounded HTTP/1 request per connection. No CORS, chunking, pipelining or bodies in logs.
public enum HookHTTP {
    /// `event` is the hook event named in the query (`&event=Stop`) for agents whose payload does
    /// not carry one (Antigravity); empty otherwise.
    public struct Request: Sendable { public let agent: String; public let event: String; public let body: Data; public let path: String }
    public enum Parse: Sendable { case incomplete, rejected(Int), request(Request) }
    public static func parse(_ data: Data, tokens: [String]) -> Parse {
        guard data.count <= HookPayload.maximumBytes + 8192 else { return .rejected(413) }
        guard let end = data.range(of: Data("\r\n\r\n".utf8)) else { return data.count > 8192 ? .rejected(431) : .incomplete }
        guard end.upperBound <= 8192, let header = String(data: data[..<end.lowerBound], encoding: .utf8) else { return .rejected(400) }
        let lines = header.components(separatedBy: "\r\n")
        let first = lines[0].split(separator: " ")
        guard first.count == 3, first[0] == "POST", first[2] == "HTTP/1.1",
              first[1].hasPrefix("/"), !first[1].hasPrefix("//"),
              let url = URLComponents(string: "http://127.0.0.1" + first[1]) else { return .rejected(400) }
        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            guard let colon = line.firstIndex(of: ":") else { return .rejected(400) }
            let key = line[..<colon].lowercased()
            guard headers[key] == nil, !key.contains(" "), !key.contains("\t") else { return .rejected(400) }
            headers[key] = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
        }
        guard headers["origin"] == nil, headers["transfer-encoding"] == nil else { return .rejected(403) }
        let authorization = Array((headers["authorization"] ?? "").utf8)
        let authenticated = tokens.contains { token in
            let expected = Array(("Bearer " + token).utf8)
            guard expected.count == authorization.count else { return false }
            return zip(expected, authorization).reduce(UInt8(0)) { $0 | ($1.0 ^ $1.1) } == 0
        }
        guard authenticated else { return .rejected(401) }
        guard let countText = headers["content-length"], !countText.isEmpty,
              countText.allSatisfy({ $0.isASCII && $0.isNumber }), let count = Int(countText), count <= HookPayload.maximumBytes else { return .rejected(413) }
        let available = data.count - end.upperBound
        guard available >= count else { return .incomplete }
        guard available == count else { return .rejected(400) }
        guard url.path == "/hook" else { return .rejected(404) }
        let agents = url.queryItems?.filter { $0.name == "agent" } ?? []
        let events = url.queryItems?.filter { $0.name == "event" } ?? []
        guard agents.count <= 1, events.count <= 1 else { return .rejected(400) }
        return .request(Request(agent: agents.first?.value ?? "", event: events.first?.value ?? "", body: Data(data[end.upperBound...]), path: url.path))
    }
}

/// All socket state lives on one serial queue. Requests are handled on the MainActor;
/// a handler may suspend (waiting for its receipt to reach disk) without blocking it.
/// The unchecked conformance is limited to queue-confined NW state.
public final class HookListener: @unchecked Sendable {
    private let queue = DispatchQueue(label: "Sonori.hooks", qos: .utility)
    private var listener: NWListener?
    private var connections: [UUID: NWConnection] = [:]
    private let tokens: [String]
    private let handler: @MainActor @Sendable (HookHTTP.Request) async -> Int
    private let status: @MainActor @Sendable (String) -> Void
    public init(tokens: [String], handler: @escaping @MainActor @Sendable (HookHTTP.Request) async -> Int, status: @escaping @MainActor @Sendable (String) -> Void) {
        self.tokens = tokens; self.handler = handler; self.status = status
    }
    public func start(port: UInt16 = 9876) {
        queue.async { [self] in
            guard listener == nil, !tokens.isEmpty, let port = NWEndpoint.Port(rawValue: port) else { return }
            do {
                let parameters = NWParameters.tcp
                parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: port)
                parameters.allowLocalEndpointReuse = false
                let server = try NWListener(using: parameters)
                listener = server
                server.stateUpdateHandler = { [weak self] state in
                    guard let self else { return }
                    switch state {
                    case .ready: Task { @MainActor in self.status("Hook 接收已监听 127.0.0.1:\(port.rawValue)") }
                    case .failed: Task { @MainActor in self.status("Hook 接收不可用：127.0.0.1:\(port.rawValue) 被占用或无法监听，退出占用它的程序后重新打开 Sonori；未接管其他服务") }; self.stopOnQueue()
                    default: break
                    }
                }
                server.newConnectionHandler = { [weak self] connection in self?.accept(connection) }
                server.start(queue: queue)
            } catch { Task { @MainActor in status("Hook 接收不可用：监听初始化失败") } }
        }
    }
    public func stop() { queue.async { [self] in stopOnQueue() } }
    private func stopOnQueue() {
        listener?.cancel(); listener = nil
        for connection in connections.values { connection.cancel() }
        connections.removeAll()
    }
    private func accept(_ connection: NWConnection) {
        guard connections.count < 16 else { connection.cancel(); return }
        let id = UUID(); connections[id] = connection
        connection.start(queue: queue)
        queue.asyncAfter(deadline: .now() + 5) { [weak self] in self?.finish(id) }
        read(connection, id: id, buffer: Data())
    }
    private func read(_ connection: NWConnection, id: UUID, buffer: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 16_384) { [weak self] data, _, complete, error in
            guard let self, self.connections[id] != nil else { return }
            var buffer = buffer
            if let data { buffer.append(data) }
            switch HookHTTP.parse(buffer, tokens: self.tokens) {
            case .incomplete:
                if complete || error != nil { self.refuse(connection, id: id, code: 400) }
                else { self.read(connection, id: id, buffer: buffer) }
            case .rejected(let code): self.refuse(connection, id: id, code: code)
            case .request(let request):
                Task { @MainActor in
                    let code = await self.handler(request)
                    self.queue.async { self.respond(connection, id: id, code: code) }
                }
            }
        }
    }
    /// Refused before decoding; the status names the check: 401 token, 403 browser origin or
    /// chunked body, 404 path, 413/431 size, 400 malformed or cut off.
    private func refuse(_ connection: NWConnection, id: UUID, code: Int) {
        Logger(subsystem: "Sonori", category: "Hook").notice("Listener refused a request: HTTP \(code, privacy: .public)")
        respond(connection, id: id, code: code)
    }
    private func respond(_ connection: NWConnection, id: UUID, code: Int) {
        guard connections[id] != nil else { return }
        let response = "HTTP/1.1 \(code) Result\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
        connection.send(content: Data(response.utf8), completion: .contentProcessed { [weak self] _ in self?.finish(id) })
    }
    private func finish(_ id: UUID) { connections.removeValue(forKey: id)?.cancel() }
}
