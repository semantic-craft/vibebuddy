import Foundation
import CryptoKit

/// Read-only sidecar for receipts written by an existing, locally trusted Yobiru receiver.
/// The selected receipt pins a verified host and sender agent; it never authorizes execution.
public enum YobiruSource {
    public enum Failure: Error { case invalidReceipt, identityChanged, tooLarge, changedDuringRead }
    private struct Receipt {
        let identity: AgentIdentity
        let report: Report
        let name: String
    }
    private static func files(_ seed: URL) throws -> [URL] {
        let root = seed.deletingLastPathComponent()
        guard root.lastPathComponent == "inbox", root.resolvingSymlinksInPath().path == root.standardizedFileURL.path else { throw Failure.invalidReceipt }
        let files = try FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "json" }.sorted { $0.lastPathComponent < $1.lastPathComponent }
        guard files.count <= 10_000 else { throw Failure.tooLarge }
        return files
    }
    public static func fingerprint(_ seed: URL) -> String {
        guard let paths = try? files(seed) else { return "unavailable" }
        return paths.map { $0.lastPathComponent + ":" + (SourceReader.revision($0) ?? "missing") }.joined(separator: "|")
    }
    private static func receipt(_ url: URL) throws -> Receipt {
        let values = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true else { throw Failure.invalidReceipt }
        guard (values.fileSize ?? Int.max) <= 1_048_576 else { throw Failure.tooLarge }
        let handle = try FileHandle(forReadingFrom: url); defer { try? handle.close() }
        let data = try handle.read(upToCount: 1_048_577) ?? Data()
        guard data.count <= 1_048_576,
              let object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let env = object["envelope"] as? [String: Any], env["v"] as? Int == 1,
              let received = object["received"] as? [String: Any],
              let peer = received["peer"] as? [String: Any],
              let node = peer["node"] as? String, !node.isEmpty,
              let from = env["from"] as? String,
              from.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ".")) == node,
              let sender = env["from_agent"] as? String, !sender.isEmpty,
              let destination = received["agent"] as? String, !destination.isEmpty,
              received["agent_status"] as? String == "known",
              (env["agent"] == nil || env["agent"] as? String == destination),
              let id = env["id"] as? String, !id.isEmpty,
              url.lastPathComponent == id + ".json",
              let kind = env["kind"] as? String, ["text", "task-result"].contains(kind),
              let text = env["text"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              let sent = env["ts"] as? String, let occurred = date(sent),
              let at = received["at"] as? String, let arrival = date(at),
              let wake = received["wake"] as? [String: Any], let effective = wake["effective"] as? String,
              ["now", "batch", "none"].contains(effective) else { throw Failure.invalidReceipt }
        // Scope includes receiver location and verified host; display name changes cannot merge voices.
        let scope = SHA256.hash(data: Data((url.deletingLastPathComponent().resolvingSymlinksInPath().standardizedFileURL.path.trimmingCharacters(in: CharacterSet(charactersIn: "/")) + "\n" + node).utf8)).map { String(format: "%02x", $0) }.joined()
        let identity = AgentIdentity(source: "yobiru", accountScope: scope, stableAgentID: sender)
        var report = Report(nativeID: id, agent: identity, text: text, occurredAt: occurred,
                            sourceStatus: "Yobiru 回报 · 任务状态未知", receivedAt: arrival)
        report.automaticEligible = effective == "now" && object["acked_at"] == nil
        return Receipt(identity: identity, report: report, name: "\(sender) @ \(node)")
    }
    private static func date(_ value: String) -> Date? {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter.date(from: value) ?? ISO8601DateFormatter().date(from: value)
    }
    public static func read(url: URL, expectedIdentity: AgentIdentity? = nil) throws -> CodexBatch {
        let paths = try files(url), before = fingerprint(url)
        // An existing binding survives retention of the original seed receipt.
        let selected = expectedIdentity == nil ? try receipt(url) : nil
        guard let identity = expectedIdentity ?? selected?.identity, identity.source == "yobiru" else { throw Failure.identityChanged }
        var reports: [Report] = []
        for file in paths {
            // Unrelated or unsupported receipts remain in Yobiru and do not create Sonori identities.
            guard let item = try? receipt(file), item.identity == identity else { continue }
            reports.append(item.report)
        }
        guard before == fingerprint(url) else { throw Failure.changedDuringRead }
        return CodexBatch(identity: identity, reports: reports.sorted { $0.receivedAt < $1.receivedAt }, displayName: selected?.name)
    }
}
