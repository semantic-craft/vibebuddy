import Foundation
import SonoriCore

@MainActor extension AppModel {
    func startHooks(directory: URL, preview: Bool, port: UInt16, tokenFile: URL?) {
        do {
            var tokens: [String]
            if preview {
                guard let tokenFile, tokenFile.standardizedFileURL.path.hasPrefix(directory.standardizedFileURL.path + "/") else { throw HookFailure.invalid }
                tokens = [try HookToken.read(tokenFile)]
            } else {
                tokens = [try HookToken.loadOrCreate(in: directory)]
                // Compatibility is deliberately limited to the local hook transport token.
                // No VibeBuddy keychain, provider credentials, preferences or inbox is read.
                let legacy = sourceRoots.home.appendingPathComponent("Library/Application Support/vibebuddy/token")
                if FileManager.default.fileExists(atPath: legacy.path) { tokens.append(try HookToken.read(legacy)) }
            }
            hookListener = HookListener(tokens: tokens, handler: { [weak self] request in
                guard let self else { return 503 }
                guard request.path == "/hook" else { return 202 }
                do {
                    guard let completion = try HookPayload.decode(request.body, agent: request.agent, home: self.sourceRoots.home) else {
                        self.hookStatus = "Hook 已收到生命周期事件；尚无最终正文"
                        self.writeHookPreview(directory, preview: preview, result: "lifecycle")
                        return 202
                    }
                    let inserted = try HookIngest.receive(completion, in: self.store, roots: self.sourceRoots, silent: preview)
                    if inserted { self.notice = "已收到 Hook 回报，可在历史中查看。" }
                    self.hookStatus = inserted ? "Hook 回报已保存" : "Hook 重试已去重"
                    self.writeHookPreview(directory, preview: preview, result: inserted ? "received" : "duplicate")
                    return inserted ? 201 : 200
                } catch HookFailure.disabled { return 403 }
                catch InboxFailure.conflict { return 409 }
                catch HookFailure.missingCompletion { return 422 }
                catch {
                    self.hookStatus = "Hook 回报未保存：载荷、身份或存储检查失败"
                    self.writeHookPreview(directory, preview: preview, result: "rejected:" + ((error as? HookFailure).map { String(describing: $0) } ?? String(describing: type(of: error))))
                    return 422
                }
            }, status: { [weak self] value in
                self?.hookStatus = value
                self?.writeHookPreview(directory, preview: preview, result: "listener")
            })
            hookListener?.start(port: port)
            AppDelegate.hooksToStop = hookListener
        } catch { hookStatus = "Hook 接收不可用：本机鉴权文件无效" }
    }
    private func writeHookPreview(_ directory: URL, preview: Bool, result: String) {
        guard preview else { return }
        let evidence: [String: Any] = ["processID": ProcessInfo.processInfo.processIdentifier, "status": hookStatus,
                                      "result": result, "reports": store.snapshot.reports.count, "queue": store.snapshot.queue.count,
                                      "sourceMonitoring": false, "automaticPlayback": false]
        if let data = try? JSONSerialization.data(withJSONObject: evidence, options: [.sortedKeys]) {
            try? data.write(to: directory.appendingPathComponent("hook-preview-status.json"), options: .atomic)
        }
    }
}
