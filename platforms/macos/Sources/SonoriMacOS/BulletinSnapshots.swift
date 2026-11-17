import Foundation

public struct BulletinSettingsSnapshot: Codable, Equatable, Sendable {
    public let mode: BroadcastMode
    public let surface: BulletinSurface
    public let capacity: BulletinCapacity
    public let anchor: CornerAnchor
    public let currentStyleTitle: String
    public let decisionTriageEnabled: Bool
    public let geminiDecisionKeyConfigured: Bool
    public let geminiDecisionStatusText: String
}

public struct BulletinSlipSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let conversationKey: ConversationKey
    public let reportId: String
    public let speaker: SpeakerIdentity
    public let brandTile: BrandTileSpec
    public let projectTitle: String
    public let sessionDisambiguator: String?
    public let headline: String
    public let lead: String
    public let highlights: [String]
    public let stage: BulletinStage
    public let readState: SlipReadState
    public let statusBadgeLabel: String
    public let turnCount: UInt32
    public let updatedAtSecs: Int64
    public let jumpLabel: String
    public let jumpFailure: JumpFailureReason?
    public let jumpFailureText: String?
    public let axSlipId: String
    public let axDismissId: String

    public var id: String { "\(conversationKey.platform):\(conversationKey.sessionKey)" }
}

public struct BulletinOverlaySnapshot: Codable, Equatable, Sendable {
    public let isVisible: Bool
    public let mode: BroadcastMode
    public let surface: BulletinSurface
    public let capacity: BulletinCapacity
    public let anchor: CornerAnchor
    public let notchExpanded: Bool
    public let overflowExpanded: Bool
    public let unreadCount: Int
    public let visitedCount: Int
    public let overflowTotal: Int
    public let overflowUnread: Int
    public let overflowBadgeLabel: String?
    public let collapsedBadgeTitle: String
    public let collapsedBadgeHeadline: String
    public let visibleSlips: [BulletinSlipSnapshot]
}
