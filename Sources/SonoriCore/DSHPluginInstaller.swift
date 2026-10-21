import Foundation

/// Installs Sonori's DeepSeek Harness plugin through the user's own `dsh` into the desktop app's profile.
/// Sonori never edits the profile itself: `dsh plugin` (pnpm) adds the dependency and selects the bundle.
public struct DSHPluginInstaller: Sendable {
    public static let package = "dsh-sonori"
    public static let profile = "desktop"
    public static let bundleID = "com.deepseek.dsh"
    public enum Failure: Error, Equatable { case dshMissing, profileMissing, failed(String) }

    public let home: URL
    public let candidates: [URL]
    public init(home: URL, candidates: [URL]? = nil) {
        self.home = home
        // A GUI app's PATH lacks /usr/local/bin, so look where the Harness installer and package managers put `dsh`.
        self.candidates = candidates ?? ["/usr/local/bin/dsh", "/opt/homebrew/bin/dsh", home.path + "/.local/bin/dsh",
            "/Applications/DeepSeek Harness.app/Contents/Resources/runtime/cli/bin/dsh",
            home.path + "/Applications/DeepSeek Harness.app/Contents/Resources/runtime/cli/bin/dsh"].map { URL(fileURLWithPath: $0) }
    }
    var dshHome: URL { home.appendingPathComponent(".dsh") }
    var manifest: URL { dshHome.appendingPathComponent("profiles/\(Self.profile)/package.json") }
    /// A copy outside the App bundle, so moving or updating Sonori.app does not break the profile's `link:`.
    public var pluginDirectory: URL { home.appendingPathComponent("Library/Application Support/Sonori/\(Self.package)") }

    public func locate() -> URL? { candidates.first { FileManager.default.isExecutableFile(atPath: $0.path) } }

    public func isInstalled() -> Bool {
        guard let data = try? Data(contentsOf: manifest),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return false }
        return (object["dependencies"] as? [String: Any])?[Self.package] != nil
    }

    public func install(from source: URL) async throws {
        let dsh = try ready()
        let manager = FileManager.default
        try manager.createDirectory(at: pluginDirectory.deletingLastPathComponent(), withIntermediateDirectories: true)
        if manager.fileExists(atPath: pluginDirectory.path) { try manager.removeItem(at: pluginDirectory) }
        try manager.copyItem(at: source, to: pluginDirectory)
        try await run(dsh, ["plugin", "--profile", Self.profile, "add", "link:" + pluginDirectory.path])
    }

    public func uninstall() async throws {
        try await run(try ready(), ["plugin", "--profile", Self.profile, "remove", Self.package])
    }

    private func ready() throws -> URL {
        guard let dsh = locate() else { throw Failure.dshMissing }
        // dsh refuses an uninitialized desktop profile; say so before spawning it.
        guard FileManager.default.fileExists(atPath: manifest.path) else { throw Failure.profileMissing }
        return dsh
    }

    private func run(_ dsh: URL, _ arguments: [String]) async throws {
        var environment = ProcessInfo.processInfo.environment
        environment["HOME"] = home.path; environment["DSH_HOME"] = dshHome.path
        environment["PATH"] = "/usr/bin:/bin:/usr/sbin:/sbin"
        let process = Process(), pipe = Pipe()
        process.executableURL = dsh; process.arguments = arguments; process.environment = environment
        process.standardOutput = pipe; process.standardError = pipe; process.standardInput = FileHandle.nullDevice
        let (status, output): (Int32, String) = try await Task.detached {
            try process.run()
            DispatchQueue.global().asyncAfter(deadline: .now() + 120) { if process.isRunning { process.terminate() } }
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            return (process.terminationStatus, String(decoding: data, as: UTF8.self))
        }.value
        guard status == 0 else {
            let line = output.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.last { !$0.isEmpty }
            throw Failure.failed(String((line ?? "dsh 退出码 \(status)").prefix(200)))
        }
    }
}
