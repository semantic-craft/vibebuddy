import Combine
import CSonoriHostAPI
import Foundation

public enum SonoriBridgeError: Error, Equatable {
    case abiVersionMismatch(expected: UInt32, actual: UInt32)
    case runtimeInitializationFailed
    case snapshotUnavailable
    case snapshotDecodeFailed(String)
    case intentDispatchFailed(Int32)
    case credentialActionFailed(Int32)
}

@MainActor
public final class SonoriBridge: ObservableObject {
    @Published public private(set) var snapshot: WorkbenchSnapshot
    public private(set) var lastPolledRevision: UInt64 = 0
    public private(set) var snapshotDecodeCount: Int = 0

    private var runtime: OpaquePointer?
    private var pollTimer: Timer?
    private let decoder = JSONDecoder()

    public init(cliJson: String? = nil) throws {
        let actualVersion = sonori_host_api_version()
        guard actualVersion == UInt32(SONORI_HOST_API_VERSION) else {
            throw SonoriBridgeError.abiVersionMismatch(expected: UInt32(SONORI_HOST_API_VERSION), actual: actualVersion)
        }
        let ptr: OpaquePointer? = cliJson.map { $0.withCString { sonori_runtime_create_with_cli_json($0) } }
            ?? sonori_runtime_create_with_cli_json(nil)
        guard let validPtr = ptr else { throw SonoriBridgeError.runtimeInitializationFailed }
        self.runtime = validPtr
        self.snapshot = try Self.fetchSnapshot(from: validPtr, decoder: decoder)
        self.lastPolledRevision = self.snapshot.revision
        self.snapshotDecodeCount = 1
    }

    deinit {
        pollTimer?.invalidate()
        if let rt = runtime { sonori_runtime_destroy(rt) }
    }

    public func shutdown() {
        stopPolling()
        if let rt = runtime {
            sonori_runtime_destroy(rt)
            runtime = nil
        }
    }

    public func versionSnapshotJson() -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        if let data = try? encoder.encode(snapshot) {
            return String(decoding: data, as: UTF8.self)
        }
        return #"{"apiVersion":1}"#
    }

    public func startPolling(interval: TimeInterval = 0.05) {
        stopPolling()
        let timer = Timer(timeInterval: interval, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in _ = try? self?.pollOnce() }
        }
        RunLoop.main.add(timer, forMode: .common)
        pollTimer = timer
    }

    public func stopPolling() { pollTimer?.invalidate(); pollTimer = nil }

    @discardableResult
    public func pollOnce(force: Bool = false) throws -> Bool {
        guard let rt = runtime else { return false }
        let rev = sonori_runtime_poll_revision(rt)
        guard force || rev != lastPolledRevision else { return false }
        let next = try Self.fetchSnapshot(from: rt, decoder: decoder)
        lastPolledRevision = next.revision
        snapshotDecodeCount += 1
        snapshot = next
        return true
    }

    public func dispatch(_ intent: HostIntent) throws {
        guard let rt = runtime else { throw SonoriBridgeError.runtimeInitializationFailed }
        let data = try JSONSerialization.data(withJSONObject: intent.jsonObject())
        let json = String(decoding: data, as: UTF8.self)
        let status = json.withCString { sonori_runtime_dispatch_intent_json(rt, $0) }
        guard status == SONORI_STATUS_OK else { throw SonoriBridgeError.intentDispatchFailed(status) }
        _ = try pollOnce(force: true)
    }

    public func send(_ intent: HostIntent) { try? dispatch(intent) }

    public func dispatchCredentialAction(_ action: HostCredentialAction) throws {
        guard let rt = runtime else { throw SonoriBridgeError.runtimeInitializationFailed }
        let data = try JSONSerialization.data(withJSONObject: action.jsonObject())
        let json = String(decoding: data, as: UTF8.self)
        let status = json.withCString { sonori_runtime_credential_action_json(rt, $0) }
        guard status == SONORI_STATUS_OK else { throw SonoriBridgeError.credentialActionFailed(status) }
        _ = try pollOnce(force: true)
    }

    private static func fetchSnapshot(from rt: OpaquePointer, decoder: JSONDecoder) throws -> WorkbenchSnapshot {
        guard let rawPtr = sonori_runtime_snapshot_json(rt) else { throw SonoriBridgeError.snapshotUnavailable }
        defer { sonori_string_free(rawPtr) }
        let data = Data(String(cString: rawPtr).utf8)
        do { return try decoder.decode(WorkbenchSnapshot.self, from: data) }
        catch { throw SonoriBridgeError.snapshotDecodeFailed(String(describing: error)) }
    }
}
