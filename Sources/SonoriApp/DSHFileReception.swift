import AppKit
import SonoriCore

/// The child only imports Node built-ins: it never starts the DSH agent/runtime,
/// loads profiles, reads credentials, or writes session data. Its stdin lifetime
/// is tied to Sonori, including an unclean Sonori exit.
@MainActor final class DSHFileReception {
    private let process = Process()
    private let input = Pipe()
    private var reader: Task<Void, Never>?
    init(root: URL, receive: @escaping @MainActor @Sendable (Data) async -> Void,
         status: @escaping @MainActor @Sendable (String) -> Void) throws {
        let application = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.deepseek.dsh")
        guard let application, let bundle = Bundle(url: application), let executable = bundle.executableURL,
              let script = Bundle.module.url(forResource: "dsh-watch", withExtension: "cjs", subdirectory: "Resources") else {
            throw CocoaError(.fileNoSuchFile)
        }
        let output = Pipe()
        let node = application.appendingPathComponent("Contents/Resources/runtime/primary-runtime/dependencies/node/bin/node")
        process.executableURL = FileManager.default.isExecutableFile(atPath: node.path) ? node : executable
        process.arguments = [script.path, root.path]
        process.environment = ["ELECTRON_RUN_AS_NODE": "1", "PATH": "/usr/bin:/bin"]
        process.standardInput = input; process.standardOutput = output; process.standardError = FileHandle.nullDevice
        try process.run()
        let handle = output.fileHandleForReading
        reader = Task.detached {
            var pending = Data()
            while !Task.isCancelled {
                let bytes = handle.availableData
                if bytes.isEmpty { break }
                pending.append(bytes)
                // Each completion is at most 256 KiB before JSON escaping.
                guard pending.count <= 2 * 1024 * 1024 else { break }
                while let end = pending.firstIndex(of: 10) {
                    let line = pending.prefix(upTo: end)
                    await receive(Data(line))
                    pending.removeSubrange(...end)
                }
            }
            await status("DSH 监听已停止；可关闭再启用该平台重试")
        }
    }
    func stop() {
        reader?.cancel(); reader = nil
        try? input.fileHandleForWriting.close()
        if process.isRunning { process.terminate() }
    }
    deinit {
        reader?.cancel()
        try? input.fileHandleForWriting.close()
        if process.isRunning { process.terminate() }
    }
}

@MainActor extension AppModel {
    func updateDSHReception() {
        dshReceptionGeneration = UUID()
        let generation = dshReceptionGeneration
        dshReception?.stop(); dshReception = nil
        guard dshReceptionAllowed, sourceEnabled("deepseek-harness") else {
            dshStatus = "未启用只读监听"; return
        }
        let root = sourceRoots.home.appendingPathComponent(".dsh/sessions")
        do {
            dshReception = try DSHFileReception(root: root, receive: { [weak self] data in
                guard let self, self.dshReceptionGeneration == generation, self.sourceEnabled("deepseek-harness"),
                      let message = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return }
                if message["kind"] as? String == "status" {
                    self.dshStatus = message["value"] as? String ?? "监听状态未知"
                } else if ["completion", "start"].contains(message["kind"] as? String ?? "") {
                    do {
                        guard var completion = try HookPayload.decode(data, agent: "deepseek-harness") else { return }
                        completion.transport = "file"
                        let outcome = try await HookIngest.receive(completion, in: self.store, roots: self.sourceRoots)
                        switch outcome {
                        case .received: self.dshStatus = completion.phase == .finished ? "已收到桌面任务完成回报" : "已收到桌面任务开始"; self.player.pump()
                        case .duplicate: self.dshStatus = "已忽略重复回报"
                        case .disabled, .ignored: break
                        }
                    } catch { self.dshStatus = "DSH 完成回报未保存：\(Self.failureMessage(error))" }
                }
            }, status: { [weak self] status in
                guard self?.dshReceptionGeneration == generation else { return }
                self?.dshStatus = status
            })
            AppDelegate.dshToStop = dshReception
        } catch { dshStatus = "无法启动 DSH 监听，请确认 Desktop 已安装且会话目录存在" }
    }
}
