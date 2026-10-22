import AppKit
import AVFoundation
import Combine
import Security
import SonoriAudio
import SonoriCore

@MainActor protocol VoiceCredentialStore {
    /// Async so a keychain read waiting on a never-shown SecurityAgent dialog (#156)
    /// suspends the caller instead of blocking the main thread.
    func read(_ provider: VoiceProvider) async throws -> String?
    func save(_ key: String, for provider: VoiceProvider) async throws
    func remove(_ provider: VoiceProvider) async throws
}

#if DEBUG || SONORI_DEVELOPMENT
/// Explicit developer launch only: never persist or fall back for the managed provider.
@MainActor struct DevelopmentVoiceCredentials: VoiceCredentialStore {
    let environment: [String: String]
    let fallback: any VoiceCredentialStore
    func read(_ provider: VoiceProvider) async throws -> String? {
        if provider == .grok { return environment["XAI_API_KEY"] }
        if let name = DevelopmentEnvironment.variables[provider], let key = environment[name], !key.isEmpty { return key }
        return try await fallback.read(provider)
    }
    func save(_ key: String, for provider: VoiceProvider) async throws {
        guard provider != .grok else { throw SpeechSynthesisFailure.configuration }
        try await fallback.save(key, for: provider)
    }
    func remove(_ provider: VoiceProvider) async throws {
        guard provider != .grok else { throw SpeechSynthesisFailure.configuration }
        try await fallback.remove(provider)
    }
}
#endif

@MainActor final class MemoryVoiceCredentials: VoiceCredentialStore {
    private var keys: [VoiceProvider: String] = [:]
    func read(_ provider: VoiceProvider) async throws -> String? { keys[provider] }
    func save(_ key: String, for provider: VoiceProvider) throws { keys[provider] = key }
    func remove(_ provider: VoiceProvider) throws { keys[provider] = nil }
}

struct VoiceKeychainRead: Sendable {
    let key: String?
    let needsRepair: Bool
    init(_ key: String?, needsRepair: Bool = false) {
        self.key = key; self.needsRepair = needsRepair
    }
}

@MainActor struct KeychainVoiceCredentials: VoiceCredentialStore {
    /// A read may wait forever on a SecurityAgent dialog that never comes on screen
    /// (#156: after an install the item's ACL can require re-authorization while the
    /// dialog stays offscreen for this LSUIElement app). Read-only work and queued
    /// ACL repair share this budget. Once a repair starts mutating the item, await
    /// its actual result instead of reporting a timeout followed by a late write.
    static let readTimeout: TimeInterval = 5
    private let rawRead: @Sendable (VoiceProvider) throws -> VoiceKeychainRead
    private let rawRepairRead: @Sendable (VoiceProvider) throws -> VoiceKeychainRead
    private let rawRecreate: @Sendable (String, VoiceProvider) throws -> Void
    private let rawSave: @Sendable (String, VoiceProvider) throws -> Void
    private let rawRemove: @Sendable (VoiceProvider) throws -> Void
    private let timeout: TimeInterval
    private let mutations: CredentialMutations
    /// `rawRead` is the blocking SecItem path; tests substitute a stub. It always
    /// runs on `withTimeout`'s worker queue, never on the caller's thread.
    init(rawRead: @escaping @Sendable (VoiceProvider) throws -> VoiceKeychainRead = { try Self.copyItem($0) },
         rawRepairRead: (@Sendable (VoiceProvider) throws -> VoiceKeychainRead)? = nil,
         rawRecreate: @escaping @Sendable (String, VoiceProvider) throws -> Void = { try Self.recreate($0, for: $1) },
         rawSave: @escaping @Sendable (String, VoiceProvider) throws -> Void = { try Self.saveItem($0, for: $1) },
         rawRemove: @escaping @Sendable (VoiceProvider) throws -> Void = { try Self.removeItem($0) },
         readTimeout: TimeInterval = Self.readTimeout,
         mutations: CredentialMutations = CredentialVault.mutations) {
        self.rawRead = rawRead
        self.rawRepairRead = rawRepairRead ?? rawRead; self.rawRecreate = rawRecreate
        self.rawSave = rawSave; self.rawRemove = rawRemove
        self.timeout = readTimeout; self.mutations = mutations
    }
    /// Runs `operation` on the shared timeout helper (`KeychainTimeout.swift`).
    func read(_ provider: VoiceProvider) async throws -> String? {
        let raw = rawRead, confirm = rawRepairRead, recreate = rawRecreate
        let item = CredentialItem.voice(provider)
        let revision = mutations.revision(item)
        let deadline = ProcessInfo.processInfo.systemUptime + timeout
        let result = try await withTimeout(timeout, timingOutWith: SpeechSynthesisFailure.keychainTimedOut) { try raw(provider) }
        if result.needsRepair, let key = result.key {
            // Authorization reads never occupy the write queue. Their late
            // results cannot submit a repair after the read budget has elapsed.
            let remaining = deadline - ProcessInfo.processInfo.systemUptime
            guard remaining > 0 else { throw SpeechSynthesisFailure.keychainTimedOut }
            let current = try await withTimeout(remaining, timingOutWith: SpeechSynthesisFailure.keychainTimedOut) { try confirm(provider) }
            guard mutations.revision(item) == revision else { throw CredentialMutationFailure.superseded }
            guard current.key == key, current.needsRepair else { return current.key }
            try Task.checkCancellation()
            // The serial queue rechecks the write revision immediately before
            // starting. Once destructive work starts, await its actual outcome;
            // reporting a timeout would leave a misleading late mutation.
            try await mutations.repair(item, revision: revision, deadline: deadline) { try recreate(key, provider) }
        }
        return result.key
    }
    nonisolated static func query(_ provider: VoiceProvider) -> [String: Any] { CredentialItem.voice(provider).query }
    nonisolated static func failure(for status: OSStatus) -> SpeechSynthesisFailure { failure(CredentialVault.failure(for: status)) }
    nonisolated private static func failure(_ error: Error) -> SpeechSynthesisFailure {
        (error as? CredentialVault.Failure) == .denied ? .keychainDenied : .configuration
    }
    /// Read-only portion; a late result cannot recreate an item after deletion.
    nonisolated private static func copyItem(_ provider: VoiceProvider) throws -> VoiceKeychainRead {
        do {
            let read = try CredentialVault.copy(.voice(provider))
            return VoiceKeychainRead(read.key, needsRepair: read.key != nil && read.label != CredentialVault.ownerLabel)
        } catch { throw failure(error) }
    }
    nonisolated private static func recreate(_ key: String, for provider: VoiceProvider) throws {
        do { try CredentialVault.recreate(key, .voice(provider), label: CredentialVault.ownerLabel) }
        catch { throw SpeechSynthesisFailure.configuration }
    }
    func save(_ key: String, for provider: VoiceProvider) async throws {
        let raw = rawSave
        try await mutations.write(.voice(provider)) { try raw(key, provider) }
    }
    func remove(_ provider: VoiceProvider) async throws {
        let raw = rawRemove
        try await mutations.write(.voice(provider)) { try raw(provider) }
    }
    nonisolated private static func saveItem(_ key: String, for provider: VoiceProvider) throws {
        do { try CredentialVault.upsert(key, .voice(provider), label: CredentialVault.ownerLabel) }
        catch { throw SpeechSynthesisFailure.configuration }
    }
    nonisolated private static func removeItem(_ provider: VoiceProvider) throws {
        do { try CredentialVault.delete(.voice(provider)) }
        catch { throw SpeechSynthesisFailure.configuration }
    }
}

/// Where a provider's last successful test is kept across launches (#237); the App hands in the store.
@MainActor protocol ConnectionLedger: AnyObject {
    func verifiedAt(_ provider: VoiceProvider) -> Date?
    func setVerified(_ provider: VoiceProvider, at date: Date?)
}

/// One source for a voice provider row (#314): the status the row shows and reads out, and the one
/// button it offers for it. The summary service has its own `SummaryConnectionStatus`.
enum ConnectionStatus: Equatable {
    /// No key saved, or the keychain not read yet.
    case unconfigured
    /// Configured, not tested since the configuration last changed.
    case untested(keyless: Bool)
    /// The last test passed: nil this session, a date for a test kept from an earlier launch (#237).
    case verified(at: Date?)
    case reading, updatingKey, waitingForKeychain, testing
    /// An isolated run only confirms the configuration; no service is reached.
    case isolated
    case keychainDenied, keychainTimedOut, keychainUnreadable
    case saveFailed, deleteFailed
    case failed(String)
    static func tested(_ date: Date) -> String { "上次测试 " + DateText.short(date) }
    var text: String {
        switch self {
        case .unconfigured: "未连接"
        case .untested(keyless: true): "无需密钥 · 待测试"
        case .untested(keyless: false): "已保存 · 待测试"
        case .verified(.none): "已连接"
        case .verified(.some(let date)): "已连接 · " + Self.tested(date)
        case .reading: "读取中…"
        case .updatingKey: "正在更新密钥…"
        case .waitingForKeychain: "仍在等待钥匙串，请处理系统授权；结果尚未确认"
        case .testing: "正在测试…"
        case .isolated: "已配置 · 隔离模式"
        case .keychainDenied: "需要钥匙串授权"
        case .keychainTimedOut: "钥匙串读取超时"
        case .keychainUnreadable: "出错 · 无法读取钥匙串"
        case .saveFailed: "保存失败，请重试"
        case .deleteFailed: "删除失败，请重试"
        case .failed(let reason): "出错 · " + reason
        }
    }
    /// The row's one button; nil while the keychain or a test is busy, when the row shows a spinner.
    var action: ConnectionAction? {
        switch self {
        case .unconfigured, .keychainDenied, .keychainUnreadable, .saveFailed, .deleteFailed: .connect
        case .untested, .isolated: .test
        case .verified, .failed: .retest
        case .keychainTimedOut: .retryRead
        case .reading, .updatingKey, .waitingForKeychain, .testing: nil
        }
    }
}

/// What a connection row's button says and does for its status (#314).
enum ConnectionAction: Equatable {
    case connect, test, retest, retryRead
    var title: String {
        switch self { case .connect: "连接…"; case .test: "测试"; case .retest: "重新测试"; case .retryRead: "重试" }
    }
    /// 「动作 + 对象」 for assistive tech.
    func label(_ name: String) -> String {
        switch self {
        case .connect: "连接 " + name
        case .test: "测试 " + name
        case .retest: "重新测试 " + name
        case .retryRead: "重试读取 " + name + " 的密钥"
        }
    }
}

@MainActor final class VoiceServices: ObservableObject {
    /// The personas a voice's `style` id can name; set by the App from `PersonaLibrary`.
    var personaCatalog = PersonaCatalog.empty
    /// Last successful tests, kept across launches; nil keeps them in memory only (tests).
    weak var ledger: (any ConnectionLedger)?
    private func savedStatus(_ provider: VoiceProvider) -> ConnectionStatus {
        ledger?.verifiedAt(provider).map { ConnectionStatus.verified(at: $0) } ?? .untested(keyless: false)
    }
    /// A passed request is the test: the status says so and the ledger keeps the time.
    private func markVerified(_ provider: VoiceProvider) {
        statuses[provider] = .verified(at: nil); ledger?.setVerified(provider, at: .now)
    }
    /// A failed request or a changed configuration voids the last test.
    private func voidVerification(_ provider: VoiceProvider) { ledger?.setVerified(provider, at: nil) }
    static let providers: [VoiceProvider] = [.edgeTTS, .minimax, .gemini, .openai, .grok, .qwen, .doubao, .mimo]
    @Published private(set) var mutating: Set<VoiceProvider> = []
    @Published private(set) var configured: Set<VoiceProvider> = []
    @Published private(set) var statuses: [VoiceProvider: ConnectionStatus] = [:]
    /// What a row shows: the live status, else a key provider is unconfigured and a keyless one
    /// stands on its kept test (#237) or waits for its first.
    func status(_ provider: VoiceProvider) -> ConnectionStatus {
        if let status = statuses[provider] { return status }
        guard !provider.requiresApiKey else { return .unconfigured }
        return ledger?.verifiedAt(provider).map { ConnectionStatus.verified(at: $0) } ?? .untested(keyless: true)
    }
    private var configurationRevisions: [VoiceProvider: UUID] = [:]
    static let edgeDisclosure = "朗读文本会发送到微软服务，不经 Sonori 账号；Edge 使用非官方接口，可能失效。"
    private let confirmEdge: @MainActor () -> Bool
    private var edgeConfirmed = false
    private static func requestEdgeConsent() -> Bool {
        if ShellPreferences.runtimeDefaults.bool(forKey: "edgeTextSendingAllowed") { return true }
        let alert = NSAlert()
        alert.messageText = "允许 Edge 发送朗读文本？"
        alert.informativeText = edgeDisclosure
        alert.addButton(withTitle: "允许发送")
        alert.addButton(withTitle: "取消")
        guard alert.runModal() == .alertFirstButtonReturn else { return false }
        ShellPreferences.runtimeDefaults.set(true, forKey: "edgeTextSendingAllowed")
        return true
    }
    private let credentials: any VoiceCredentialStore
    private let makeSynthesizer: @Sendable (SpeechSynthesisConfiguration) -> (any SpeechSynthesizer)?
    /// Session-wide credential cache (#156): one read per provider per session, so
    /// repeated refresh never re-triggers keychain authorization. Absent keys and
    /// failures are cached too; save/disconnect supersede them via `credentialGenerations`.
    private var credentialCache: [VoiceProvider: Result<String?, Error>] = [:]
    private var inFlightReads: [VoiceProvider: (generation: Int, task: Task<String?, Error>)] = [:]
    /// Generation per provider: save/disconnect only invalidate their own provider,
    /// so a pending read for one provider still lands while another is saved (#157 审查).
    private var credentialGenerations: [VoiceProvider: Int] = [:]
    private let mutationWaiters = IdleWaiters<VoiceProvider>()
    private func generation(_ provider: VoiceProvider) -> Int { credentialGenerations[provider] ?? 0 }
    private func finishMutation(_ provider: VoiceProvider) {
        mutating.remove(provider)
        mutationWaiters.resumeAll(provider)
    }
    private func awaitMutation(_ provider: VoiceProvider) async throws {
        try await mutationWaiters.wait(for: provider) { mutating.contains(provider) }
    }
    init(credentials: (any VoiceCredentialStore)? = nil,
         confirmEdge: @escaping @MainActor () -> Bool = VoiceServices.requestEdgeConsent,
         makeSynthesizer: @escaping @Sendable (SpeechSynthesisConfiguration) -> (any SpeechSynthesizer)? = SpeechSynthesis.synthesizer) {
        self.confirmEdge = confirmEdge
        self.credentials = credentials ?? Self.defaultCredentials()
        self.makeSynthesizer = makeSynthesizer
    }
    /// Release: always the user's own Keychain entries, entered in Settings. A test
    /// host never touches the keychain (see `VerificationRuntime.isTestHost`).
    static func defaultCredentials(testHost: Bool = VerificationRuntime.isTestHost) -> any VoiceCredentialStore {
        if testHost { return MemoryVoiceCredentials() }
        #if DEBUG || SONORI_DEVELOPMENT
        let environment = ProcessInfo.processInfo.environment.merging(DevelopmentEnvironment.shared) { $1 }
        if environment["SONORI_DEVELOPMENT_CREDENTIALS"] == "1" {
            return DevelopmentVoiceCredentials(environment: environment, fallback: KeychainVoiceCredentials())
        }
        #endif
        return KeychainVoiceCredentials()
    }
    func isEnvironmentManaged(_ provider: VoiceProvider) -> Bool {
        #if DEBUG || SONORI_DEVELOPMENT
        guard let development = credentials as? DevelopmentVoiceCredentials else { return false }
        if provider == .grok { return true }
        guard let name = DevelopmentEnvironment.variables[provider] else { return false }
        return !(development.environment[name] ?? "").isEmpty
        #else
        return false
        #endif
    }
    // Explicit UI refresh only; app construction and system speech never read keys.
    /// Fire-and-forget (#156): returns before any keychain work; rows show 「读取中…」
    /// until `refreshNow` lands the results. An explicit refresh also drops cached
    /// `keychainTimedOut` outcomes so 「钥匙串读取超时，请重试」 really can retry;
    /// denials stay cached to avoid re-raising the same authorization prompt.
    func refresh() {
        for provider in Self.providers where provider.requiresApiKey {
            if case .failure(let error)? = credentialCache[provider],
               (error as? SpeechSynthesisFailure) == .keychainTimedOut {
                credentialCache[provider] = nil
            }
            if credentialCache[provider] == nil { statuses[provider] = .reading }
        }
        Task { await refreshNow() }
    }
    /// Awaitable refresh for programmatic callers and tests.
    func refreshNow() async {
        for provider in Self.providers where provider.requiresApiKey {
            do {
                applyRefresh(key: try await readKey(provider), provider: provider)
            } catch {
                guard !mutating.contains(provider) else { continue }
                configured.remove(provider)
                statuses[provider] = Self.refreshFailureStatus(error)
                // One timeout usually means SecurityAgent is wedged as a whole: mark
                // the round's remaining providers from what is already cached instead
                // of queueing a serial string of reads destined to hang (#157 审查).
                if (error as? SpeechSynthesisFailure) == .keychainTimedOut {
                    settleRemainingAfterTimeout(after: provider)
                    return
                }
            }
        }
    }
    /// Finishes a round cut short by a timeout: remaining providers apply their
    /// cached outcome without touching the keychain, or show the timeout status.
    private func settleRemainingAfterTimeout(after failed: VoiceProvider) {
        var seen = false
        for provider in Self.providers where provider.requiresApiKey {
            if provider == failed { seen = true; continue }
            guard seen else { continue }
            switch credentialCache[provider] {
            case .success(let key)?: applyRefresh(key: key, provider: provider)
            case .failure(let error)?: statuses[provider] = Self.refreshFailureStatus(error)
            case nil: statuses[provider] = .keychainTimedOut
            }
        }
    }
    private func applyRefresh(key: String?, provider: VoiceProvider) {
        guard !mutating.contains(provider) else { return }
        if let key, !key.isEmpty {
            configured.insert(provider)
            if statuses[provider] == nil || statuses[provider] == .reading { statuses[provider] = savedStatus(provider) }
        } else {
            configured.remove(provider)
            statuses[provider] = .unconfigured
        }
    }
    static func refreshFailureStatus(_ error: Error) -> ConnectionStatus {
        switch error as? SpeechSynthesisFailure {
        case .keychainDenied: .keychainDenied
        case .keychainTimedOut: .keychainTimedOut
        default: .keychainUnreadable
        }
    }
    /// One keychain read per provider per session. Concurrent callers share the
    /// in-flight task; the outcome (value, absent, or failure) is cached so a hung
    /// authorization is never re-triggered (#156). `credentialGenerations` lets
    /// save/disconnect supersede reads of the same provider that started before
    /// them: the superseding cache wins over the stale outcome, so a deleted key
    /// never reaches `storedKey` or synthesis (#157 审查).
    private func readKey(_ provider: VoiceProvider) async throws -> String? {
        try await awaitMutation(provider)
        if let cached = credentialCache[provider] { return try cached.get() }
        let generation = self.generation(provider)
        let task: Task<String?, Error>
        if let running = inFlightReads[provider] {
            task = running.task
        } else {
            let store = credentials
            task = Task { [weak self] in
                var warned = false
                var finalStatus: ConnectionStatus?
                let warning = Task { [weak self] in
                    do { try await Task.sleep(for: .seconds(5)) } catch { return }
                    guard let self, self.generation(provider) == generation, !self.mutating.contains(provider) else { return }
                    warned = true
                    self.statuses[provider] = .waitingForKeychain
                }
                defer {
                    warning.cancel()
                    if warned, let self, self.generation(provider) == generation, let finalStatus {
                        self.statuses[provider] = finalStatus
                    }
                }
                do {
                    let key = try await store.read(provider)
                    finalStatus = key?.isEmpty == false ? self?.savedStatus(provider) ?? ConnectionStatus.untested(keyless: false) : .unconfigured
                    return key
                } catch {
                    finalStatus = Self.refreshFailureStatus(error)
                    throw error
                }
            }
            inFlightReads[provider] = (generation: generation, task: task)
        }
        defer {
            // Retire only the entry this caller joined at its generation; a
            // superseding save/disconnect has already removed it.
            if inFlightReads[provider]?.generation == generation { inFlightReads[provider] = nil }
        }
        do {
            let key = try await task.value
            guard self.generation(provider) == generation else {
                if let superseding = credentialCache[provider] { return try superseding.get() }
                return try await readKey(provider)
            }
            credentialCache[provider] = .success(key)
            return key
        } catch {
            if self.generation(provider) != generation {
                if let superseding = credentialCache[provider] { return try superseding.get() }
                return try await readKey(provider)
            }
            // A separate credential-store instance can supersede this read.
            // Do not cache its old value or make this transient failure permanent.
            if (error as? CredentialMutationFailure) != .superseded {
                credentialCache[provider] = .failure(error)
            }
            throw error
        }
    }
    /// The stored voice key for a provider, for reuse by the matching summary provider (Qwen).
    func storedKey(_ provider: VoiceProvider) async -> String? {
        guard provider.requiresApiKey, let key = try? await readKey(provider), !key.isEmpty else { return nil }
        return key
    }
    func grokVoices() async throws -> [GrokSpeechSynthesizer.Voice] {
        let key = try await readKey(.grok) ?? ""
        return try await GrokSpeechSynthesizer.voices(apiKey: key)
    }
    func available(_ provider: String) -> Bool {
        provider == "system" || provider == "edgeTTS" || VoiceProvider(rawValue: provider).map { configured.contains($0) } == true
    }
    private func beginMutation(_ provider: VoiceProvider) throws -> Task<Void, Never> {
        guard !mutating.contains(provider) else { throw CredentialMutationFailure.inProgress }
        mutating.insert(provider)
        configurationRevisions[provider] = UUID()
        credentialGenerations[provider, default: 0] += 1
        inFlightReads[provider]?.task.cancel(); inFlightReads[provider] = nil
        credentialCache[provider] = nil
        statuses[provider] = .updatingKey
        return Task { [weak self] in
            do { try await Task.sleep(for: .seconds(5)) } catch { return }
            self?.statuses[provider] = .waitingForKeychain
        }
    }
    func save(_ key: String, provider: VoiceProvider) async throws {
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard provider.requiresApiKey, !key.isEmpty else { throw SpeechSynthesisFailure.configuration }
        let waiting = try beginMutation(provider)
        defer { waiting.cancel(); finishMutation(provider) }
        do { try await credentials.save(key, for: provider) }
        catch { statuses[provider] = .saveFailed; throw error }
        // The just-saved value is authoritative; a read of this provider that started
        // before the save must not overwrite the cache (#156). Other providers'
        // pending reads are untouched (#157 审查).
        credentialGenerations[provider, default: 0] += 1
        inFlightReads[provider]?.task.cancel()
        inFlightReads[provider] = nil
        credentialCache[provider] = .success(key)
        configurationRevisions[provider] = UUID()
        voidVerification(provider)
        configured.insert(provider); statuses[provider] = .untested(keyless: false)
    }
    func disconnect(_ provider: VoiceProvider) async throws {
        let waiting = try beginMutation(provider)
        defer { waiting.cancel(); finishMutation(provider) }
        do { try await credentials.remove(provider) }
        catch { statuses[provider] = .deleteFailed; throw error }
        // A deleted key must not keep a warm connection (#142). Speech sessions are
        // keyed by endpoint, so drop them all; the next request reconnects.
        SpeechSynthesis.invalidateSessions()
        credentialGenerations[provider, default: 0] += 1
        inFlightReads[provider]?.task.cancel()
        inFlightReads[provider] = nil
        credentialCache[provider] = .success(nil)
        configurationRevisions[provider] = UUID()
        voidVerification(provider)
        configured.remove(provider); statuses[provider] = .unconfigured
    }
    func routingChanged(_ provider: VoiceProvider) {
        configurationRevisions[provider] = UUID()
        voidVerification(provider)
        statuses[provider] = configured.contains(provider) ? .untested(keyless: false) : .unconfigured
    }
    static let testText = "这是 Sonori 的声音连接测试。"
    /// The row's one-click test (#314): 「正在测试…」 while the fixed sample is sent, then the result
    /// `synthesize` already records. An isolated run only confirms the configuration.
    @discardableResult
    func test(_ provider: VoiceProvider, settings: VoiceProviderSettings, isolated: Bool = VerificationRuntime.isolated) async -> Result<Void, Error> {
        guard !mutating.contains(provider) else { return .failure(CredentialMutationFailure.inProgress) }
        if isolated { statuses[provider] = .isolated; return .success(()) }
        guard let support = SpeechSynthesis.support(provider) else { return .failure(SpeechSynthesisFailure.configuration) }
        let previous = status(provider)
        statuses[provider] = .testing
        let voice = VoiceProfile(voiceID: support.defaultVoice, language: "zh-CN", provider: provider.rawValue, model: support.defaultModel)
        do {
            _ = try await synthesize(Self.testText, voice: voice, settings: settings)
            return .success(())
        } catch {
            // Cancelled or declined before any answer: the row goes back to what it said.
            if statuses[provider] == .testing { statuses[provider] = previous }
            return .failure(error)
        }
    }
    func synthesize(_ text: String, voice: VoiceProfile, settings: VoiceProviderSettings) async throws -> Data {
        let (provider, synth, key) = try await prepareSynthesis(voice: voice, settings: settings)
        let revision = configurationRevisions[provider]
        do {
            let data = try await synth.synthesize(text, apiKey: key)
            try Task.checkCancellation()
            guard !data.isEmpty else { throw SpeechSynthesisFailure.emptyAudio }
            if configurationRevisions[provider] == revision { markVerified(provider) }
            return data
        } catch {
            if !Task.isCancelled, !(error is CancellationError), configurationRevisions[provider] == revision { statuses[provider] = .failed(Self.message(error)); voidVerification(provider) }
            throw error
        }
    }
    /// Streaming experiment (off by default): the same pieces `ChunkedSpeechSynthesizer`
    /// would join, yielded in reading order as soon as each is ready, two requests in
    /// flight, so playback can start on the first piece instead of after the last.
    /// Consent, key and configuration are checked before the stream is returned.
    func synthesizePieces(_ text: String, voice: VoiceProfile, settings: VoiceProviderSettings) async throws -> AsyncThrowingStream<Data, Error> {
        guard text.count <= ChunkedSpeechSynthesizer.totalLimit else { throw SpeechSynthesisFailure.configuration }
        let pieces = ChunkedSpeechSynthesizer.pieces(text)
        guard !pieces.isEmpty else { throw SpeechSynthesisFailure.configuration }
        let (provider, synth, key) = try await prepareSynthesis(voice: voice, settings: settings)
        let revision = configurationRevisions[provider]
        let report: @MainActor (Error?) -> Void = { [weak self] error in
            guard let self, self.configurationRevisions[provider] == revision else { return }
            if let error { if !(error is CancellationError) { self.statuses[provider] = .failed(Self.message(error)); self.voidVerification(provider) } }
            else { self.markVerified(provider) }
        }
        return AsyncThrowingStream { continuation in
            let producer = Task {
                do {
                    try await withThrowingTaskGroup(of: (Int, Data).self) { group in
                        var next = 0, emitted = 0
                        var ready: [Int: Data] = [:]
                        func start() {
                            let index = next, piece = pieces[index]
                            group.addTask { (index, try await synth.synthesize(piece, apiKey: key)) }
                            next += 1
                        }
                        while next < min(ChunkedSpeechSynthesizer.concurrency, pieces.count) { start() }
                        while let (index, data) = try await group.next() {
                            guard !data.isEmpty else { throw SpeechSynthesisFailure.emptyAudio }
                            ready[index] = data
                            while let piece = ready.removeValue(forKey: emitted) {
                                if emitted == 0 { await report(nil) }
                                continuation.yield(piece); emitted += 1
                            }
                            try Task.checkCancellation()
                            if next < pieces.count { start() }
                        }
                    }
                    continuation.finish()
                } catch {
                    report(error)
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in producer.cancel() }
        }
    }
    private func prepareSynthesis(voice: VoiceProfile, settings: VoiceProviderSettings) async throws -> (VoiceProvider, any SpeechSynthesizer, String) {
        guard let provider = VoiceProvider(rawValue: voice.provider), let support = SpeechSynthesis.support(provider),
              let language = VoiceLanguage.allCases.first(where: { voice.language.hasPrefix($0.rawValue) }) else { throw SpeechSynthesisFailure.configuration }
        if provider == .edgeTTS && !edgeConfirmed {
            guard confirmEdge() else { throw CancellationError() }
            edgeConfirmed = true
        }
        try Task.checkCancellation()
        let key = provider.requiresApiKey ? try await readKey(provider) ?? "" : ""
        guard !provider.requiresApiKey || !key.isEmpty else { throw SpeechSynthesisFailure.configuration }
        let delivery = PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: personaCatalog,
                                         qwenUseIntl: settings.qwenUseIntl).delivery
        let config = SpeechSynthesisConfiguration(provider: provider, model: voice.model ?? support.defaultModel,
            voice: voice.voiceID, qwenUseIntl: settings.qwenUseIntl, language: language, delivery: delivery)
        guard let synth = makeSynthesizer(config) else { throw SpeechSynthesisFailure.configuration }
        return (provider, synth, key)
    }
    static func message(_ error: Error) -> String {
        if error is CancellationError { return "已取消发送朗读文本" }
        return switch error as? SpeechSynthesisFailure ?? .transport {
        case .configuration: "请检查密钥、模型和音色配置"
        case .rejected: "服务商拒绝请求，请检查密钥与权限"
        case .rateLimited: "请求过于频繁，请稍后重试"
        case .quotaExceeded: "额度或余额不足"
        case .unreachable: "无法连接服务商，请检查网络"
        case .timedOut: "语音请求超时"
        case .emptyAudio: "服务商返回空音频"
        case .excessiveAudio: "音频超过大小限制"
        case .transport: "语音生成或播放失败"
        case .keychainDenied: "需要钥匙串授权，请重新连接"
        case .keychainTimedOut: "钥匙串读取超时，请重试"
        }
    }
    static func edgeFallback(for voice: VoiceProfile) -> VoiceProfile? {
        let id: String, language: String
        switch String(voice.language.prefix(2)) {
        case "zh": id = "zh-CN-XiaoxiaoNeural"; language = "zh-CN"
        case "ja": id = "ja-JP-NanamiNeural"; language = "ja-JP"
        case "ko": id = "ko-KR-SunHiNeural"; language = "ko-KR"
        case "en": id = "en-US-JennyNeural"; language = "en-US"
        default: return nil
        }
        var fallback = VoiceProfile(voiceID: id, language: language, rate: voice.rate, volume: voice.volume, provider: "edgeTTS")
        fallback.style = voice.style; fallback.delivery = voice.delivery; fallback.deliveryCue = voice.deliveryCue
        return fallback
    }
}

@MainActor protocol SpeechAudioPlayer: AnyObject {
    var onCompletion: ((Bool) -> Void)? { get set }
    var isPlaying: Bool { get }
    var failed: Bool { get }
    var volume: Float { get set }
    var rate: Float { get set }
    func play() -> Bool
    func pause()
    func stop()
}
extension SpeechAudioPlayer { var failed: Bool { false } }

@MainActor final class NativeSpeechAudioPlayer: NSObject, SpeechAudioPlayer, AVAudioPlayerDelegate {
    var onCompletion: ((Bool) -> Void)?
    private let player: AVAudioPlayer
    private(set) var failed = false
    var isPlaying: Bool { player.isPlaying }
    var volume: Float { get { player.volume } set { player.volume = newValue } }
    var rate: Float { get { player.rate } set { player.rate = newValue } }
    init(data: Data) throws {
        player = try AVAudioPlayer(data: data)
        super.init(); player.enableRate = true; player.delegate = self
    }
    func play() -> Bool { player.play() }
    func pause() { player.pause() }
    func stop() { player.stop() }
    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor [weak self] in
            self?.failed = !flag
            self?.onCompletion?(flag)
        }
    }
    nonisolated func audioPlayerDecodeErrorDidOccur(_ player: AVAudioPlayer, error: Error?) {
        Task { @MainActor [weak self] in self?.failed = true; self?.onCompletion?(false) }
    }
}

/// The state file keeps each provider's last passed test (#237).
extension InboxStore: ConnectionLedger {
    func verifiedAt(_ provider: VoiceProvider) -> Date? { connectionVerified(Self.voiceConnectionKey(provider.rawValue)) }
    func setVerified(_ provider: VoiceProvider, at date: Date?) {
        guard connectionVerified(Self.voiceConnectionKey(provider.rawValue)) != date else { return }
        try? setConnectionVerified(Self.voiceConnectionKey(provider.rawValue), at: date)
    }
}
