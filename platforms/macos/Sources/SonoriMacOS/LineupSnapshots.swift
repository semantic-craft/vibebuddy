import Foundation

public struct LineupPlatformRowSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
    public let brandTile: BrandTileSpec
    public let enabled: Bool
    public let awaitsOptIn: Bool
    public let link: PlatformLinkState
    public let linkLabel: String
    public let speakerCount: Int
    public let defaultVoiceId: String
    public let isSelected: Bool
}

public struct LineupSpeakerCardSnapshot: Codable, Equatable, Sendable {
    public let identity: SpeakerIdentity
    public let resolvedSpeaker: SpeakerIdentity
    public let displayName: String
    public let scopeBadge: String
    public let brandTile: BrandTileSpec
    public let voiceResolution: VoiceResolution
    public let voiceChipLabel: String
    public let providerTile: BrandTileSpec
    public let isPinned: Bool
    public let isMuted: Bool
    public let overridesDefaults: Bool
    public let overriddenFields: [OverriddenField]
    public let rateMilli: UInt16
    public let volumeMilli: UInt16
    public let lastReportExcerpt: String?
    public let lastOccurredAtSecs: Int64?
    public let isSelected: Bool
}

public struct LineupWallSnapshot: Codable, Equatable, Sendable {
    public let windowTitle: String
    public let subtitle: String
    public let selectedPlatformId: String?
    public let lifecycleFilter: LineupLifecycleFilter
    public let searchQuery: String
    public let isSearchFocused: Bool
    public let activeSpeakerCount: Int
    public let inactiveSpeakerCount: Int
    public let mutedSpeakerCount: Int
    public let pendingQueueCount: Int
    public let platforms: [LineupPlatformRowSnapshot]
    public let speakers: [LineupSpeakerCardSnapshot]
    public let selectedSpeaker: SpeakerIdentity?
}

public struct ComboRowSnapshot: Codable, Equatable, Sendable {
    public let field: DrawerComboField
    public let title: String
    public let summaryLabel: String
    public let sourceBadge: String
    public let isOverridden: Bool
    public let isExpanded: Bool
    public let axRowId: String
    public let axToggleId: String
}

public struct VoiceCatalogItemSnapshot: Codable, Equatable, Sendable {
    public let voiceId: String
    public let displayName: String
    public let provider: VoiceProviderId?
    public let providerTile: BrandTileSpec
    public let language: String
    public let isSelected: Bool
}

public struct VoicePickerSnapshot: Codable, Equatable, Sendable {
    public let searchQuery: String
    public let currentVoiceId: String
    public let canResetToInherited: Bool
    public let items: [VoiceCatalogItemSnapshot]
}

public struct ComboSampleSnapshot: Codable, Equatable, Sendable {
    public let sampleText: String
    public let charCount: Int
    public let synthesisInstruction: String
    public let axPreviewId: String
}

public struct VoiceDrawerSnapshot: Codable, Equatable, Sendable {
    public let isOpen: Bool
    public let targetSpeaker: SpeakerIdentity?
    public let targetBrandTile: BrandTileSpec
    public let speakerTitle: String
    public let scopeCaption: String
    public let activeTab: DrawerTabId
    public let tabs: [DrawerTabId]
    public let expandedComboField: DrawerComboField?
    public let comboRows: [ComboRowSnapshot]
    public let voicePicker: VoicePickerSnapshot
    public let styleGroups: [StyleGroupSnapshot]
    public let deliveryCue: String
    public let readingShape: SummaryForm
    public let rateMilli: UInt16
    public let volumeMilli: UInt16
    public let isMuted: Bool
    public let sample: ComboSampleSnapshot
}
