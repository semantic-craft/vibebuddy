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
            home.path + "/.local/share/pnpm/dsh", home.path + "/.local/share/pnpm/bin/dsh", home.path + "/Library/pnpm/dsh",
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

    /// Only what the Harness desktop app itself runs pnpm with: an inherited `PNPM_HOME` or `npm_config_*`
    /// points pnpm at another store, and pnpm then refuses the profile's existing `node_modules`.
    /// PATH still reaches `node`: an npm/pnpm-installed `dsh` is a `#!/usr/bin/env node` script.
    static func environment(home: URL, dshHome: URL, dsh: URL, inherited: [String: String]) -> [String: String] {
        let kept = ["USER", "LOGNAME", "TMPDIR", "LANG", "LC_ALL", "SSH_AUTH_SOCK",
                    "http_proxy", "https_proxy", "no_proxy", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY", "ALL_PROXY", "all_proxy"]
        var environment = inherited.filter { kept.contains($0.key) }
        environment["HOME"] = home.path; environment["DSH_HOME"] = dshHome.path
        var path = [dsh.deletingLastPathComponent().path, dsh.resolvingSymlinksInPath().deletingLastPathComponent().path,
                    "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        path = path.enumerated().filter { path.firstIndex(of: $0.element) == $0.offset }.map(\.element)
        environment["PATH"] = path.joined(separator: ":")
        return environment
    }

    private func run(_ dsh: URL, _ arguments: [String]) async throws {
        let environment = Self.environment(home: home, dshHome: dshHome, dsh: dsh, inherited: ProcessInfo.processInfo.environment)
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
            // dsh ends with a pointer to its log; pnpm's own `[ERR_PNPM_…]` line says what went wrong.
            let lines = output.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            let line = lines.last { $0.hasPrefix("[ERR_") } ?? lines.last
            throw Failure.failed(String((line ?? "dsh 退出码 \(status)").prefix(200)))
        }
    }
}
