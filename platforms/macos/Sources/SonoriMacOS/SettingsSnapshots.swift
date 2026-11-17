import Foundation

public struct SettingsSidebarItemSnapshot: Codable, Equatable, Sendable {
    public let id: SettingsTabId
    public let title: String
    public let sfSymbol: String
    public let isSelected: Bool
}

public struct GeneralSettingsSnapshot: Codable, Equatable, Sendable {
    public let automaticSpeech: Bool
    public let showTopCapsule: Bool
    public let launchAtLogin: Bool
    public let showMenuBar: Bool
}

public struct PlatformDetailSettingSnapshot: Codable, Equatable, Sendable {
    public let id: String
    public let name: String
    public let brandTile: BrandTileSpec
    public let enabled: Bool
    public let requiresOptIn: Bool
    public let awaitsOptIn: Bool
    public let speakerPolicy: SpeakerPolicy
    public let defaultVoiceId: String
    public let link: PlatformLinkState
    public let linkLabel: String
    public let isInspected: Bool
}

public struct PlatformsSettingsSnapshot: Codable, Equatable, Sendable {
    public let inspectedPlatformId: String?
    public let items: [PlatformDetailSettingSnapshot]
}

public struct ProviderRowSnapshot: Codable, Equatable, Sendable {
    public let provider: VoiceProviderId
    public let slug: String
    public let brandTile: BrandTileSpec
    public let requiresApiKey: Bool
    public let connectionState: ProviderConnectionState
    public let statusText: String
    public let primaryAction: ProviderAction?
    public let hasStoredKey: Bool
    public let showsOverflowMenu: Bool
    public let defaultVoiceId: String
    public let lastError: String?
}

public struct VoicesSettingsSnapshot: Codable, Equatable, Sendable {
    public let providers: [ProviderRowSnapshot]
    public let summaryProvider: SummaryProvider
    public let summaryForm: SummaryForm
    public let summaryConnected: Bool
    public let summaryStatusText: String
}

public struct PersonasSettingsSnapshot: Codable, Equatable, Sendable {
    public let globalPersonaId: String?
    public let styleGroups: [StyleGroupSnapshot]
    public let stylePrompt: String
}

public struct AnnounceSettingsSnapshot: Codable, Equatable, Sendable {
    public let announcesTurnFinish: Bool
    public let prefixMode: PrefixMode
    public let customPrefix: String
    public let quietHoursEnabled: Bool
    public let quietHoursStart: UInt8
    public let quietHoursEnd: UInt8
    public let bulletin: BulletinSettingsSnapshot
}

public struct PlatformEvidenceRowSnapshot: Codable, Equatable, Sendable {
    public let platformId: String
    public let platformName: String
    public let enabled: Bool
    public let link: PlatformLinkState
    public let receivedReports: Int
    public let healthStatus: String
}

public struct StatusSettingsSnapshot: Codable, Equatable, Sendable {
    public let activeFilter: StatusFilterId
    public let retainedReportsCount: Int
    public let maxSessionsLimit: Int
    public let maxReportsPerSession: Int
    public let boundHookPort: UInt16?
    public let platformEvidence: [PlatformEvidenceRowSnapshot]
    public let lastError: String?
}

public struct ShellSettingsSnapshot: Codable, Equatable, Sendable {
    public let windowTitle: String
    public let activeTab: SettingsTabId
    public let sidebarItems: [SettingsSidebarItemSnapshot]
    public let general: GeneralSettingsSnapshot
    public let platforms: PlatformsSettingsSnapshot
    public let voices: VoicesSettingsSnapshot
    public let personas: PersonasSettingsSnapshot
    public let announce: AnnounceSettingsSnapshot
    public let status: StatusSettingsSnapshot
    public internal(set) var about: AboutSettingsSnapshot
}

public struct OnboardingSourceRowSnapshot: Codable, Equatable, Sendable {
    public let platformId: String
    public let platformName: String
    public let brandTile: BrandTileSpec
    public let enabled: Bool
    public let hookState: OnboardingHookState
    public let hookStateLabel: String
}

public struct OnboardingSnapshot: Codable, Equatable, Sendable {
    public let windowTitle: String
    public let currentStep: OnboardingStep
    public let stepTitle: String
    public let steps: [OnboardingStep]
    public let isCompleted: Bool
    public let isDeferred: Bool
    public let previewSpeaker: SpeakerIdentity
    public let selectedVoiceId: String
    public let sources: [OnboardingSourceRowSnapshot]
    public let hasReadySource: Bool
    public let hasReceivedReport: Bool
}
