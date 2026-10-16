import Foundation

/// What one `InboxStore.update` changed, in terms a storage backend can apply (#136).
/// The v4 JSON writer only consumes `isEmpty`; the SQLite backend (#137) applies the detail.
public struct InboxChangeSet: Sendable {
    public var addedReports: Set<String> = []
    public var changedReports: Set<String> = []
    public var removedReports: Set<String> = []
    /// Reports whose stored body (text, requirement context) changed.
    public var changedBodies: Set<String> = []
    public var addedAgents: Set<AgentIdentity> = []
    public var changedAgents: Set<AgentIdentity> = []
    public var removedAgents: Set<AgentIdentity> = []
    public var addedQueueJobs: Set<UUID> = []
    public var changedQueueJobs: Set<UUID> = []
    public var removedQueueJobs: Set<UUID> = []
    public var connectionsChanged = false
    /// Everything outside the collections above: onboarding, text service, reading
    /// defaults, source preferences, aliases, favorites, departments, provider
    /// settings, paused/automatic and quiet hours.
    public var settingsChanged = false

    public var isEmpty: Bool {
        addedReports.isEmpty && changedReports.isEmpty && removedReports.isEmpty && changedBodies.isEmpty
            && addedAgents.isEmpty && changedAgents.isEmpty && removedAgents.isEmpty
            && addedQueueJobs.isEmpty && changedQueueJobs.isEmpty && removedQueueJobs.isEmpty
            && !connectionsChanged && !settingsChanged
    }

    public init() {}

    /// `isEmpty` is authoritative: it is decided by whole-snapshot equality, so a
    /// difference the per-collection attribution misses still counts as a change.
    public static func diff(_ old: InboxSnapshot, _ new: InboxSnapshot) -> InboxChangeSet {
        var change = InboxChangeSet()
        guard old != new else { return change }
        let oldReports = Dictionary(uniqueKeysWithValues: old.reports.map { ($0.id, $0) })
        var newReportIDs = Set<String>()
        for report in new.reports {
            newReportIDs.insert(report.id)
            guard let before = oldReports[report.id] else { change.addedReports.insert(report.id); continue }
            if before != report {
                change.changedReports.insert(report.id)
                if before.text != report.text || before.requirementContext != report.requirementContext {
                    change.changedBodies.insert(report.id)
                }
            }
        }
        for id in oldReports.keys where !newReportIDs.contains(id) { change.removedReports.insert(id) }

        let oldAgents = Dictionary(uniqueKeysWithValues: old.agents.map { ($0.id, $0) })
        var newAgentIDs = Set<AgentIdentity>()
        for agent in new.agents {
            newAgentIDs.insert(agent.id)
            guard let before = oldAgents[agent.id] else { change.addedAgents.insert(agent.id); continue }
            if before != agent { change.changedAgents.insert(agent.id) }
        }
        for id in oldAgents.keys where !newAgentIDs.contains(id) { change.removedAgents.insert(id) }

        let oldJobs = Dictionary(uniqueKeysWithValues: old.queue.map { ($0.id, $0) })
        var newJobIDs = Set<UUID>()
        for job in new.queue {
            newJobIDs.insert(job.id)
            guard let before = oldJobs[job.id] else { change.addedQueueJobs.insert(job.id); continue }
            if before != job { change.changedQueueJobs.insert(job.id) }
        }
        for id in oldJobs.keys where !newJobIDs.contains(id) { change.removedQueueJobs.insert(id) }

        change.connectionsChanged = old.connections != new.connections
        change.settingsChanged = old.onboarding != new.onboarding
            || old.textService != new.textService || old.milestoneReading != new.milestoneReading
            || old.sourcePreferences != new.sourcePreferences || old.favoriteVoices != new.favoriteVoices
            || old.lineupDepartments != new.lineupDepartments || old.voiceProviderSettings != new.voiceProviderSettings
            || old.sourceReportAliases != new.sourceReportAliases || old.version != new.version
            || old.paused != new.paused || old.automatic != new.automatic
            || old.quietHoursEnabled != new.quietHoursEnabled || old.quietStart != new.quietStart
            || old.quietEnd != new.quietEnd
        // Snapshots differ but nothing above was attributed: treat settings as changed
        // conservatively so an unattributed field can never be dropped.
        if change.isEmpty { change.settingsChanged = true }
        return change
    }
}
