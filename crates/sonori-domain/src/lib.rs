//! Pure in-memory domain state machine (`SonoriCore` equivalent).
//!
//! Zero I/O, zero network, zero UI dependencies. All transitions are deterministic
//! pure functions over value types defined in `sonori-contract`.

use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, CoreReducer, DomainCommand, DomainEffect, GenerationId, IngestEvent,
    PlatformDescriptor, PlaybackPhase, RetentionLimits, SourcePreferences, SpeakerIdentity,
    UserIntent, ViewModelSnapshot,
};
use std::collections::{BTreeMap, BTreeSet};

/// Pure platform enablement rules matching `Platform.swift`.
pub fn is_platform_enabled(platform: &PlatformDescriptor, prefs: &SourcePreferences) -> bool {
    !prefs.hook_disabled_sources.contains(&platform.id)
        && (!platform.requires_opt_in || prefs.hook_enabled_sources.contains(&platform.id))
}

pub fn platform_awaits_opt_in(platform: &PlatformDescriptor, prefs: &SourcePreferences) -> bool {
    platform.requires_opt_in
        && !prefs.hook_enabled_sources.contains(&platform.id)
        && !prefs.hook_disabled_sources.contains(&platform.id)
}

pub fn set_platform_enabled(
    platform_id: &str,
    enabled: bool,
    prefs: &mut SourcePreferences,
) {
    if enabled {
        prefs.hook_enabled_sources.insert(platform_id.to_string());
        prefs.hook_disabled_sources.remove(platform_id);
    } else {
        prefs.hook_disabled_sources.insert(platform_id.to_string());
        prefs.hook_enabled_sources.remove(platform_id);
    }
}

/// Minimal report header used by pure retention rules (`LiveRetention.swift`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetainedReport {
    pub id: String,
    pub agent: SpeakerIdentity,
    pub occurred_at_secs: i64,
    pub received_at_secs: i64,
    pub source_time_unknown: bool,
}

pub fn is_protected_speaker(
    agent: &SpeakerIdentity,
    pinned: &BTreeSet<SpeakerIdentity>,
) -> bool {
    pinned.contains(agent) || pinned.contains(&SpeakerIdentity::platform_speaker(&agent.source))
}

/// History order: newest `received_at_secs` first, ties by `id` ascending.
pub fn ordered_reports(reports: &[RetainedReport]) -> Vec<RetainedReport> {
    let mut sorted = reports.to_vec();
    sorted.sort_by(|a, b| {
        if a.received_at_secs != b.received_at_secs {
            b.received_at_secs.cmp(&a.received_at_secs)
        } else {
            a.id.cmp(&b.id)
        }
    });
    sorted
}

/// Computes report IDs that leave memory under `LiveRetention.dropped`.
pub fn dropped_report_ids(
    reports: &[RetainedReport],
    now_secs: i64,
    pinned: &BTreeSet<SpeakerIdentity>,
    queued: &BTreeSet<String>,
    limits: RetentionLimits,
) -> BTreeSet<String> {
    let cutoff = now_secs - limits.max_age_secs;
    let mut dropped = BTreeSet::new();
    let mut per_session: BTreeMap<SpeakerIdentity, usize> = BTreeMap::new();

    for report in ordered_reports(reports) {
        if is_protected_speaker(&report.agent, pinned) {
            continue;
        }
        let expired = !(report.source_time_unknown || report.occurred_at_secs > 0)
            || report.received_at_secs <= 0
            || report.received_at_secs < cutoff;
        if expired {
            dropped.insert(report.id);
            continue;
        }
        if queued.contains(&report.id) {
            continue;
        }
        let allowed = match per_session.get(&report.agent) {
            Some(&count) => count < limits.reports_per_session,
            None => per_session.len() < limits.sessions,
        };
        if !allowed {
            dropped.insert(report.id);
            continue;
        }
        *per_session.entry(report.agent).or_insert(0) += 1;
    }
    dropped
}

/// In-memory core state (`InboxStore` equivalent).
#[derive(Debug, Clone)]
pub struct CoreState {
    pub preferences: SourcePreferences,
    pub reports: Vec<IngestEvent>,
    pub queued_report_ids: Vec<String>,
    pub pinned_speakers: BTreeSet<SpeakerIdentity>,
    pub is_paused: bool,
    pub generation: u64,
}

impl Default for CoreState {
    fn default() -> Self {
        Self {
            preferences: SourcePreferences::default(),
            reports: Vec::new(),
            queued_report_ids: Vec::new(),
            pinned_speakers: BTreeSet::new(),
            is_paused: false,
            generation: 0,
        }
    }
}

impl CoreState {
    fn trim_retention(&mut self, now_secs: i64) {
        let headers: Vec<RetainedReport> = self
            .reports
            .iter()
            .map(|r| RetainedReport {
                id: r.report_id.clone(),
                agent: r.agent.clone(),
                occurred_at_secs: r.occurred_at_secs,
                received_at_secs: r.received_at_secs,
                source_time_unknown: r.source_time_unknown,
            })
            .collect();
        let queued: BTreeSet<String> = self.queued_report_ids.iter().cloned().collect();
        let dropped = dropped_report_ids(
            &headers,
            now_secs,
            &self.pinned_speakers,
            &queued,
            RetentionLimits::LIVE,
        );
        if !dropped.is_empty() {
            self.reports.retain(|r| !dropped.contains(&r.report_id));
            self.queued_report_ids.retain(|id| !dropped.contains(id));
        }
    }
}

impl CoreReducer for CoreState {
    fn apply(&mut self, cmd: DomainCommand, now_secs: i64) -> Vec<DomainEffect> {
        let mut effects = Vec::new();
        match cmd {
            DomainCommand::Ingest(event) => {
                let platforms = canonical_platforms();
                let enabled = platforms
                    .iter()
                    .find(|p| p.id == event.agent.source)
                    .map(|p| is_platform_enabled(p, &self.preferences))
                    .unwrap_or(false);
                if !enabled {
                    return effects;
                }
                if self.reports.iter().any(|r| r.report_id == event.report_id) {
                    return effects;
                }
                self.generation += 1;
                let gen = GenerationId(self.generation);
                self.queued_report_ids.push(event.report_id.clone());
                if !self.is_paused {
                    effects.push(DomainEffect::SynthesizeAndSpeak {
                        report_id: event.report_id.clone(),
                        speaker: event.agent.clone(),
                        text: event.body_text.clone(),
                        generation: gen,
                    });
                }
                self.reports.push(event);
                self.trim_retention(now_secs);
            }
            DomainCommand::Intent(intent) => match intent {
                UserIntent::SetPlatformEnabled {
                    platform_id,
                    enabled,
                } => {
                    set_platform_enabled(&platform_id, enabled, &mut self.preferences);
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetPaused { paused } => {
                    self.is_paused = paused;
                }
                UserIntent::TogglePause => {
                    self.is_paused = !self.is_paused;
                }
                UserIntent::SkipPlayback
                | UserIntent::ToggleQuiet { .. }
                | UserIntent::OpenWindow { .. }
                | UserIntent::CloseWindow { .. }
                | UserIntent::SelectSettingsPanel { .. } => {}
                UserIntent::PinSpeaker { speaker, pinned } => {
                    if pinned {
                        self.pinned_speakers.insert(speaker);
                    } else {
                        self.pinned_speakers.remove(&speaker);
                    }
                    self.trim_retention(now_secs);
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::FollowPlatformVoice { .. } => {
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
            },
            DomainCommand::TickRetention { now_secs } => {
                self.trim_retention(now_secs);
            }
        }
        effects
    }

    fn snapshot(&self) -> ViewModelSnapshot {
        let platforms = canonical_platforms();
        let enabled_platforms = platforms
            .iter()
            .filter(|p| is_platform_enabled(p, &self.preferences))
            .map(|p| p.id.clone())
            .collect();
        let playback_phase = if self.is_paused {
            PlaybackPhase::Paused {
                pending_count: self.queued_report_ids.len(),
            }
        } else {
            PlaybackPhase::Idle
        };
        ViewModelSnapshot {
            playback_phase,
            pending_queue_count: self.queued_report_ids.len(),
            active_report_ids: self.reports.iter().map(|r| r.report_id.clone()).collect(),
            enabled_platforms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenFile {
        platforms: Vec<PlatformDescriptor>,
        retention_limits: RetentionLimits,
        enablement_vectors: Vec<EnablementVector>,
        retention_vectors: Vec<RetentionVector>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct EnablementVector {
        description: String,
        enabled: Vec<String>,
        disabled: Vec<String>,
        expected_enabled_ids: Vec<String>,
        expected_awaits_opt_in_ids: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RetentionVector {
        description: String,
        now_secs: i64,
        limits: RetentionLimits,
        pinned: Vec<SpeakerIdentity>,
        queued: Vec<String>,
        reports: Vec<RetainedReport>,
        expected_dropped_ids: Vec<String>,
    }

    fn load_golden() -> GoldenFile {
        let raw = include_str!("../../../tests/golden/domain_invariants.json");
        serde_json::from_str(raw).expect("valid golden JSON")
    }

    #[test]
    fn canonical_platforms_match_golden_registry() {
        let golden = load_golden();
        assert_eq!(canonical_platforms(), golden.platforms);
        assert_eq!(RetentionLimits::LIVE, golden.retention_limits);
    }

    #[test]
    fn platform_enablement_matches_golden_vectors() {
        let golden = load_golden();
        let platforms = canonical_platforms();
        for vec in golden.enablement_vectors {
            let prefs = SourcePreferences {
                hook_enabled_sources: vec.enabled.into_iter().collect(),
                hook_disabled_sources: vec.disabled.into_iter().collect(),
            };
            let actual_enabled: Vec<String> = platforms
                .iter()
                .filter(|p| is_platform_enabled(p, &prefs))
                .map(|p| p.id.clone())
                .collect();
            let actual_awaits: Vec<String> = platforms
                .iter()
                .filter(|p| platform_awaits_opt_in(p, &prefs))
                .map(|p| p.id.clone())
                .collect();
            assert_eq!(
                actual_enabled, vec.expected_enabled_ids,
                "enablement mismatch in {}",
                vec.description
            );
            assert_eq!(
                actual_awaits, vec.expected_awaits_opt_in_ids,
                "awaits_opt_in mismatch in {}",
                vec.description
            );
        }
    }

    #[test]
    fn live_retention_matches_golden_vectors() {
        let golden = load_golden();
        for vec in golden.retention_vectors {
            let pinned: BTreeSet<SpeakerIdentity> = vec.pinned.into_iter().collect();
            let queued: BTreeSet<String> = vec.queued.into_iter().collect();
            let dropped = dropped_report_ids(
                &vec.reports,
                vec.now_secs,
                &pinned,
                &queued,
                vec.limits,
            );
            let expected: BTreeSet<String> = vec.expected_dropped_ids.into_iter().collect();
            assert_eq!(dropped, expected, "retention mismatch in {}", vec.description);
        }
    }
}
