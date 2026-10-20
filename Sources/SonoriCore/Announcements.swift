import Foundation
import SonoriAudio

/// How a report opens: the prefix every announcement starts with (AgentVibes' "prefix phrase", so
/// a listener tells the agents apart without looking), and the introduction a session gives the
/// first time it speaks.
public enum PrefixMode: String, Codable, CaseIterable, Sendable {
    /// The speaker's name alone (how Sonori spoke before prefixes).
    case speakerName
    /// 「Claude Code，sonori 项目。」: the platform, then the project for project speakers.
    case platformProject
    /// One fixed phrase for every speaker (`AnnouncementPreferences.customPrefix`).
    case custom
    public var label: String {
        switch self { case .speakerName: "只念说话者名"; case .platformProject: "平台 + 项目名"; case .custom: "自定义" }
    }
}

/// A speaker the user silenced: its reports still arrive and stay in memory, nothing is queued.
public struct MutedSpeaker: Codable, Equatable, Sendable {
    public var speaker: AgentIdentity
    public var since: Date
    public init(speaker: AgentIdentity, since: Date = .now) { self.speaker = speaker; self.since = since }
}

/// Global announcement rules (设置 › 播报); a speaker may override the prefix and the introduction.
public struct AnnouncementPreferences: Codable, Equatable, Sendable {
    public var prefixMode = PrefixMode.speakerName
    public var customPrefix = ""
    /// Whether a session introduces itself before its first announcement.
    public var introducesSessions = true
    public var mutedSpeakers: [MutedSpeaker] = []
    public init() {}
    enum CodingKeys: String, CodingKey { case prefixMode, customPrefix, introducesSessions, mutedSpeakers }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        prefixMode = try c.decodeIfPresent(PrefixMode.self, forKey: .prefixMode) ?? .speakerName
        customPrefix = try c.decodeIfPresent(String.self, forKey: .customPrefix) ?? ""
        introducesSessions = try c.decodeIfPresent(Bool.self, forKey: .introducesSessions) ?? true
        mutedSpeakers = try c.decodeIfPresent([MutedSpeaker].self, forKey: .mutedSpeakers) ?? []
    }
    public func isMuted(_ speaker: AgentIdentity) -> Bool { mutedSpeakers.contains { $0.speaker == speaker } }
    public mutating func setMuted(_ muted: Bool, _ speaker: AgentIdentity, now: Date = .now) {
        mutedSpeakers.removeAll { $0.speaker == speaker }
        if muted { mutedSpeakers.append(MutedSpeaker(speaker: speaker, since: now)) }
    }
}

/// The words a report opens with, decided when the job is queued (frozen like its voice).
public enum SpeechPrefix {
    /// The prefix for `speaker` under `preferences`, or nil to read the job's own name as before.
    /// A speaker's own non-empty `prefix` wins over the global mode.
    public static func text(speaker: AgentProfile?, preferences: AnnouncementPreferences) -> String? {
        if let own = speaker?.prefix?.trimmingCharacters(in: .whitespacesAndNewlines), !own.isEmpty { return own }
        switch preferences.prefixMode {
        case .custom:
            let custom = preferences.customPrefix.trimmingCharacters(in: .whitespacesAndNewlines)
            return custom.isEmpty ? nil : custom
        case .platformProject:
            guard let speaker else { return nil }
            let platform = Platform.name(of: speaker.id.source)
            guard speaker.id.isProjectSpeaker else { return platform }
            let project = projectName(of: speaker)
            return project.isEmpty ? platform : "\(platform)，\(project) 项目"
        case .speakerName:
            // A merged session reads its speaker's name; a profile speaking for itself keeps its own.
            guard let speaker, speaker.id.isProjectSpeaker || speaker.id.isPlatformSpeaker else { return nil }
            return speaker.name
        }
    }
    /// 「Claude Code · sonori」 → 「sonori」; a renamed speaker keeps its whole name.
    public static func projectName(of speaker: AgentProfile) -> String {
        let marker = Platform.name(of: speaker.id.source) + " · "
        let name = speaker.name.trimmingCharacters(in: .whitespacesAndNewlines)
        return name.hasPrefix(marker) ? String(name.dropFirst(marker.count)) : name
    }
    /// What a session says the first time it speaks: who it is and whose voice it borrows.
    public static func introduction(name: String, persona: String?, language: VoiceLanguage) -> String {
        switch language {
        case .english: persona.map { "I'm \(name), speaking in the \($0) voice. " } ?? "I'm \(name). "
        case .japanese: persona.map { "\(name)です。\($0)の声で話します。" } ?? "\(name)です。"
        case .korean: persona.map { "저는 \(name)입니다. \($0) 목소리로 말합니다. " } ?? "저는 \(name)입니다. "
        case .chinese: persona.map { "我是\(name)，用\($0)的声音。" } ?? "我是\(name)。"
        }
    }
}
