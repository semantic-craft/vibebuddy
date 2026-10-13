import Foundation
import SonoriAudio

// Compiled only into debug builds (tests) and the local development bundle
// (`scripts/build-development-app.sh` passes -DSONORI_DEVELOPMENT). Release
// bundles carry no 1Password/direnv code path at all.
#if DEBUG || SONORI_DEVELOPMENT

/// Local development bundles only. The App evaluates the approved direnv project
/// itself, so LaunchServices starts the real executable (an exec'ing launcher
/// changes the pid version and macOS then refuses the status item). The key is
/// read from a pipe into memory; it is never written, logged or put in Keychain.
enum DevelopmentEnvironment {
    /// Provider → variable. Grok is strict (no Keychain fallback); the others
    /// prefer the environment and fall back to Keychain when it is empty.
    static let variables: [VoiceProvider: String] = [
        .grok: "XAI_API_KEY", .gemini: "GEMINI_API_KEY", .minimax: "MINIMAX_API_KEY",
        .qwen: "DASHSCOPE_API_KEY", .doubao: "DOUBAO_API_KEY",
        .openai: "OPENAI_API_KEY", .mimo: "MIMO_API_KEY",
    ]
    static let managedKeys = ["XAI_API_KEY", "GEMINI_API_KEY", "MINIMAX_API_KEY", "DASHSCOPE_API_KEY", "DOUBAO_API_KEY", "OPENAI_API_KEY", "MIMO_API_KEY"]
    static let shared: [String: String] = overlay(configuration: Bundle.main.url(forResource: "DevelopmentEnvironment", withExtension: "plist"))

    /// Empty for normal bundles. For a development bundle the managed keys are
    /// always present (empty when locked/missing) so inherited values never leak in.
    static func overlay(configuration: URL?, base: [String: String] = ProcessInfo.processInfo.environment) -> [String: String] {
        guard let configuration, let data = try? Data(contentsOf: configuration),
              let config = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: String],
              let project = config["ProjectDirectory"], let direnv = config["DirenvExecutable"] else { return [:] }
        var result = ["SONORI_DEVELOPMENT_CREDENTIALS": "1"]
        let exported = export(project: project, direnv: direnv, base: base)
        for key in managedKeys { result[key] = exported[key] ?? "" }
        return result
    }

    private static func export(project: String, direnv: String, base: [String: String]) -> [String: String] {
        guard FileManager.default.isExecutableFile(atPath: direnv) else { return [:] }
        var environment = base
        for key in managedKeys + ["DIRENV_DIFF", "DIRENV_DIR", "DIRENV_FILE", "DIRENV_WATCHES"] { environment[key] = nil }
        environment["PATH"] = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        let process = Process()
        process.executableURL = URL(fileURLWithPath: direnv)
        process.arguments = ["export", "json"]
        process.currentDirectoryURL = URL(fileURLWithPath: project, isDirectory: true)
        process.environment = environment
        let output = Pipe()
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        do { try process.run() } catch { return [:] }
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0,
              let json = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return [:] }
        return json.compactMapValues { $0 as? String }.filter { managedKeys.contains($0.key) && !$0.value.isEmpty }
    }
}
#endif
