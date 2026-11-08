//! Pure in-memory domain state machine (`SonoriCore` equivalent).
//!
//! Zero I/O, zero network, zero UI dependencies. All transitions are deterministic
//! pure functions over value types defined in `sonori-contract`.

use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, CoreReducer, DomainCommand, DomainEffect, GenerationId, IngestEvent,
    PlatformDescriptor, PlaybackPhase, PlaybackTransition, ReportPlaybackState, RetentionLimits,
    SourcePreferences, SpeakerIdentity, SpeakerPolicy, SpeakerProfile, UserIntent,
    ViewModelSnapshot, VoiceResolution, VoiceSource,
};
use std::collections::{BTreeMap, BTreeSet};

pub const CURRENT_SCHEMA_VERSION: u32 = 5;

pub fn normalize_source_id(raw: &str) -> String {
    match raw {
        "claude" | "claude_code" => "claude-code".to_string(),
        "deepseek_cli" => "deepseek-harness".to_string(),
        other => other.to_string(),
    }
}

/// `zcode` is an active canonical platform (`#367`) and is never retired.
pub fn is_retired_platform(source: &str) -> bool {
    let normalized = normalize_source_id(source);
    matches!(
        normalized.as_str(),
        "yobiru" | "grok-bot-cache" | "kimi-cli" | "cursor" | "opencode"
    )
}

pub fn normalize_speaker_identity(speaker: &SpeakerIdentity) -> SpeakerIdentity {
    SpeakerIdentity {
        source: normalize_source_id(&speaker.source),
        session_id: speaker.session_id.clone(),
    }
}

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
    let normalized = normalize_source_id(platform_id);
    if is_retired_platform(&normalized) {
        return;
    }
    if enabled {
        prefs.hook_enabled_sources.insert(normalized.clone());
        prefs.hook_disabled_sources.remove(&normalized);
    } else {
        prefs.hook_disabled_sources.insert(normalized.clone());
        prefs.hook_enabled_sources.remove(&normalized);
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

fn default_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

/// Settings-only persistent state (`state.json` schema v5).
/// Deliberately contains zero report bodies, queue items, dedupe cursors, or `is_paused`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainSettings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub preferences: SourcePreferences,
    #[serde(default)]
    pub platform_defaults: BTreeMap<String, String>,
    #[serde(default, with = "speakers_serde")]
    pub speakers: BTreeMap<SpeakerIdentity, SpeakerProfile>,
    #[serde(default)]
    pub pinned_speakers: BTreeSet<SpeakerIdentity>,
    #[serde(default)]
    pub platform_voices_unified: bool,
}

mod speakers_serde {
    use super::*;
    use serde::{Deserializer, Serializer};

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum SpeakersRepr {
        List(Vec<SpeakerProfile>),
        Map(BTreeMap<String, SpeakerProfile>),
    }

    pub fn serialize<S>(
        map: &BTreeMap<SpeakerIdentity, SpeakerProfile>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let values: Vec<&SpeakerProfile> = map.values().collect();
        values.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<SpeakerIdentity, SpeakerProfile>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let repr = Option::<SpeakersRepr>::deserialize(deserializer)?;
        let mut out = BTreeMap::new();
        match repr {
            Some(SpeakersRepr::List(list)) => {
                for profile in list {
                    out.insert(profile.identity.clone(), profile);
                }
            }
            Some(SpeakersRepr::Map(map)) => {
                for (_, profile) in map {
                    out.insert(profile.identity.clone(), profile);
                }
            }
            None => {}
        }
        Ok(out)
    }
}

impl Default for DomainSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            preferences: SourcePreferences::default(),
            platform_defaults: BTreeMap::new(),
            speakers: BTreeMap::new(),
            pinned_speakers: BTreeSet::new(),
            platform_voices_unified: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacySqliteDump {
    #[serde(default)]
    pub settings_snapshot: Option<DomainSettings>,
    #[serde(default)]
    pub ordered_agents: Vec<SpeakerProfile>,
    #[serde(default)]
    pub ignored_reports: Vec<serde_json::Value>,
    #[serde(default)]
    pub ignored_queue: Vec<serde_json::Value>,
}

impl DomainSettings {
    pub fn from_raw_state_json(raw: &str) -> Result<Self, serde_json::Error> {
        let parsed: Self = serde_json::from_str(raw)?;
        Ok(parsed.sanitized())
    }

    pub fn load_or_migrate(
        existing_state_json: Option<&DomainSettings>,
        legacy_sqlite: Option<&LegacySqliteDump>,
    ) -> Self {
        if let Some(existing) = existing_state_json {
            return existing.clone().sanitized();
        }
        if let Some(dump) = legacy_sqlite {
            let mut base = dump.settings_snapshot.clone().unwrap_or_default();
            base.speakers.clear();
            for agent in &dump.ordered_agents {
                base.speakers
                    .insert(agent.identity.clone(), agent.clone());
            }
            return base.sanitized();
        }
        Self::default().sanitized()
    }

    pub fn sanitized(mut self) -> Self {
        self.schema_version = CURRENT_SCHEMA_VERSION;

        let mut enabled = BTreeSet::new();
        for src in &self.preferences.hook_enabled_sources {
            let norm = normalize_source_id(src);
            if !is_retired_platform(&norm) {
                enabled.insert(norm);
            }
        }
        let mut disabled = BTreeSet::new();
        for src in &self.preferences.hook_disabled_sources {
            let norm = normalize_source_id(src);
            if !is_retired_platform(&norm) && !enabled.contains(&norm) {
                disabled.insert(norm);
            }
        }
        self.preferences.hook_enabled_sources = enabled;
        self.preferences.hook_disabled_sources = disabled;

        let mut clean_defaults = BTreeMap::new();
        for (src, voice) in self.platform_defaults {
            let trimmed = voice.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            let norm = normalize_source_id(&src);
            if is_retired_platform(&norm) {
                continue;
            }
            let is_already_canonical = src == norm;
            if is_already_canonical || !clean_defaults.contains_key(&norm) {
                clean_defaults.insert(norm, trimmed);
            }
        }
        self.platform_defaults = clean_defaults;

        let mut clean_speakers: BTreeMap<SpeakerIdentity, SpeakerProfile> = BTreeMap::new();
        for (_, mut profile) in self.speakers {
            let norm_id = normalize_speaker_identity(&profile.identity);
            if is_retired_platform(&norm_id.source) {
                continue;
            }
            let was_canonical = profile.identity.source == norm_id.source;
            profile.identity = norm_id.clone();
            profile.project_speaker = profile.project_speaker.and_then(|proj| {
                let norm_proj = normalize_speaker_identity(&proj);
                if is_retired_platform(&norm_proj.source) {
                    None
                } else {
                    Some(norm_proj)
                }
            });
            profile.custom_voice = profile
                .custom_voice
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            if profile.custom_voice.is_none() {
                profile.overrides_defaults = false;
            }
            if was_canonical || !clean_speakers.contains_key(&norm_id) {
                clean_speakers.insert(norm_id, profile);
            }
        }
        self.speakers = clean_speakers;

        let mut clean_pins = BTreeSet::new();
        for speaker in self.pinned_speakers {
            let norm = normalize_speaker_identity(&speaker);
            if is_retired_platform(&norm.source) {
                continue;
            }
            if norm.is_platform_speaker() || norm.is_project_speaker() {
                clean_pins.insert(norm);
            }
        }
        self.pinned_speakers = clean_pins;

        self.unify_platform_voices();
        self
    }

    /// `#273`: Single ownership for platform default voices.
    pub fn unify_platform_voices(&mut self) {
        for profile in self.speakers.values_mut() {
            if profile.automatic_voice {
                profile.overrides_defaults = false;
                profile.custom_voice = None;
                profile.automatic_voice = false;
            }
        }

        if !self.platform_voices_unified {
            let mut promoted: Vec<(String, String)> = Vec::new();
            for profile in self.speakers.values() {
                if profile.identity.is_platform_speaker() && profile.overrides_defaults {
                    if let Some(voice) = &profile.custom_voice {
                        if !voice.trim().is_empty() {
                            promoted.push((
                                profile.identity.source.clone(),
                                voice.trim().to_string(),
                            ));
                        }
                    }
                }
            }
            for (source, voice) in promoted {
                self.platform_defaults.entry(source).or_insert(voice);
            }
            self.platform_voices_unified = true;
        }

        for profile in self.speakers.values_mut() {
            if profile.identity.is_platform_speaker() {
                profile.overrides_defaults = false;
                profile.custom_voice = None;
            }
        }
    }

    pub fn resolve_speaker(&self, target: &SpeakerIdentity) -> SpeakerIdentity {
        let norm = normalize_speaker_identity(target);
        if norm.is_platform_speaker() || norm.is_project_speaker() {
            return norm;
        }
        let policy = canonical_platforms()
            .into_iter()
            .find(|p| p.id == norm.source)
            .map(|p| p.speaker_policy)
            .unwrap_or(SpeakerPolicy::Platform);
        if policy == SpeakerPolicy::Project {
            if let Some(profile) = self.speakers.get(&norm) {
                if let Some(proj) = &profile.project_speaker {
                    let norm_proj = normalize_speaker_identity(proj);
                    if self.speakers.contains_key(&norm_proj) {
                        return norm_proj;
                    }
                }
            }
        }
        SpeakerIdentity::platform_speaker(&norm.source)
    }

    pub fn resolve_voice(
        &self,
        target: &SpeakerIdentity,
        system_default_voice: &str,
    ) -> VoiceResolution {
        let norm = normalize_speaker_identity(target);
        let eff = self.resolve_speaker(&norm);
        let platform_voice = self
            .platform_defaults
            .get(&norm.source)
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| system_default_voice.to_string());

        if norm.is_platform_speaker() {
            return VoiceResolution {
                speaker: eff,
                voice_id: platform_voice,
                source: VoiceSource::PlatformDefault,
            };
        }

        if norm.is_project_speaker() {
            if let Some(profile) = self.speakers.get(&norm) {
                if profile.overrides_defaults && !profile.automatic_voice {
                    if let Some(custom) = &profile.custom_voice {
                        if !custom.trim().is_empty() {
                            return VoiceResolution {
                                speaker: eff,
                                voice_id: custom.clone(),
                                source: VoiceSource::Own,
                            };
                        }
                    }
                }
            }
            return VoiceResolution {
                speaker: eff,
                voice_id: platform_voice,
                source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker(&norm.source)),
            };
        }

        let eff_res = self.resolve_voice(&eff, system_default_voice);
        VoiceResolution {
            speaker: eff.clone(),
            voice_id: eff_res.voice_id,
            source: VoiceSource::Speaker(eff),
        }
    }
}

/// Ephemeral in-memory inbox state. Deliberately does NOT implement `Serialize` so persisting
/// report bodies, queue items, dedupe cursors, or `is_paused` is a compile-time error.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EphemeralInbox {
    pub reports: Vec<IngestEvent>,
    pub report_states: BTreeMap<String, ReportPlaybackState>,
    pub queued_report_ids: Vec<String>,
    pub seen_report_ids: BTreeSet<String>,
    pub introduced_sessions: BTreeSet<SpeakerIdentity>,
    pub is_paused: bool,
    pub generation: u64,
}

/// In-memory core state (`InboxStore` equivalent) split into persistent `settings` and
/// non-serializable `ephemeral` runtime state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreState {
    pub settings: DomainSettings,
    pub ephemeral: EphemeralInbox,
}

impl CoreState {
    pub fn from_settings(settings: DomainSettings) -> Self {
        Self {
            settings: settings.sanitized(),
            ephemeral: EphemeralInbox::default(),
        }
    }

    pub fn stored_settings(&self) -> DomainSettings {
        self.settings.clone().sanitized()
    }

    pub fn resolve_speaker(&self, target: &SpeakerIdentity) -> SpeakerIdentity {
        self.settings.resolve_speaker(target)
    }

    pub fn resolve_voice(
        &self,
        target: &SpeakerIdentity,
        system_default_voice: &str,
    ) -> VoiceResolution {
        self.settings.resolve_voice(target, system_default_voice)
    }

    pub fn report_state(&self, report_id: &str) -> Option<ReportPlaybackState> {
        self.ephemeral.report_states.get(report_id).copied()
    }

    fn ensure_speaker_provisioned(&mut self, agent: &SpeakerIdentity) {
        let norm = normalize_speaker_identity(agent);
        let platform_id = SpeakerIdentity::platform_speaker(&norm.source);
        self.settings
            .speakers
            .entry(platform_id.clone())
            .or_insert_with(|| SpeakerProfile::new(platform_id));
        self.settings
            .speakers
            .entry(norm.clone())
            .or_insert_with(|| SpeakerProfile::new(norm));
    }

    fn is_duplicate_event(&self, event: &IngestEvent) -> bool {
        if self.ephemeral.seen_report_ids.contains(&event.report_id)
            || self
                .ephemeral
                .reports
                .iter()
                .any(|r| r.report_id == event.report_id)
        {
            return true;
        }
        let trimmed = event.body_text.trim();
        self.ephemeral.reports.iter().any(|r| {
            let active_in_flight = matches!(
                self.ephemeral.report_states.get(&r.report_id),
                Some(ReportPlaybackState::Queued | ReportPlaybackState::Playing)
            );
            active_in_flight
                && r.agent == event.agent
                && r.is_opening == event.is_opening
                && r.body_text.trim() == trimmed
        })
    }

    fn trim_retention(&mut self, now_secs: i64) {
        let headers: Vec<RetainedReport> = self
            .ephemeral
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
        let queued: BTreeSet<String> = self.ephemeral.queued_report_ids.iter().cloned().collect();
        let dropped = dropped_report_ids(
            &headers,
            now_secs,
            &self.settings.pinned_speakers,
            &queued,
            RetentionLimits::LIVE,
        );
        if !dropped.is_empty() {
            self.ephemeral
                .reports
                .retain(|r| !dropped.contains(&r.report_id));
            self.ephemeral
                .queued_report_ids
                .retain(|id| !dropped.contains(id));
            for id in dropped {
                self.ephemeral.report_states.remove(&id);
            }
        }
    }
}

impl CoreReducer for CoreState {
    fn apply(&mut self, cmd: DomainCommand, now_secs: i64) -> Vec<DomainEffect> {
        let mut effects = Vec::new();
        match cmd {
            DomainCommand::Ingest(mut event) => {
                event.agent = normalize_speaker_identity(&event.agent);
                let platforms = canonical_platforms();
                let enabled = platforms
                    .iter()
                    .find(|p| p.id == event.agent.source)
                    .map(|p| is_platform_enabled(p, &self.settings.preferences))
                    .unwrap_or(false);
                if !enabled || self.is_duplicate_event(&event) {
                    return effects;
                }

                self.ephemeral
                    .seen_report_ids
                    .insert(event.report_id.clone());
                self.ensure_speaker_provisioned(&event.agent);

                if !event.is_opening {
                    let unplayed_opening_ids: Vec<String> = self
                        .ephemeral
                        .reports
                        .iter()
                        .filter(|r| {
                            r.is_opening
                                && r.agent == event.agent
                                && self.ephemeral.report_states.get(&r.report_id)
                                    == Some(&ReportPlaybackState::Queued)
                        })
                        .map(|r| r.report_id.clone())
                        .collect();
                    if !unplayed_opening_ids.is_empty() {
                        for id in &unplayed_opening_ids {
                            self.ephemeral
                                .report_states
                                .insert(id.clone(), ReportPlaybackState::Skipped);
                        }
                        self.ephemeral
                            .queued_report_ids
                            .retain(|id| !unplayed_opening_ids.contains(id));
                        self.ephemeral.introduced_sessions.remove(&event.agent);
                    }
                }

                self.ephemeral.generation += 1;
                let gen = GenerationId(self.ephemeral.generation);
                self.ephemeral
                    .queued_report_ids
                    .push(event.report_id.clone());
                self.ephemeral
                    .report_states
                    .insert(event.report_id.clone(), ReportPlaybackState::Queued);
                self.ephemeral
                    .introduced_sessions
                    .insert(event.agent.clone());

                let resolved_speaker = self.resolve_speaker(&event.agent);
                if !self.ephemeral.is_paused {
                    effects.push(DomainEffect::SynthesizeAndSpeak {
                        report_id: event.report_id.clone(),
                        speaker: resolved_speaker,
                        text: event.body_text.clone(),
                        generation: gen,
                    });
                }
                self.ephemeral.reports.push(event);
                self.trim_retention(now_secs);
            }
            DomainCommand::Playback(transition) => match transition {
                PlaybackTransition::Started { report_id, .. } => {
                    if self.ephemeral.report_states.get(&report_id)
                        == Some(&ReportPlaybackState::Queued)
                    {
                        self.ephemeral
                            .report_states
                            .insert(report_id, ReportPlaybackState::Playing);
                    }
                }
                PlaybackTransition::Finished { report_id, .. } => {
                    self.ephemeral
                        .report_states
                        .insert(report_id.clone(), ReportPlaybackState::Played);
                    self.ephemeral
                        .queued_report_ids
                        .retain(|id| id != &report_id);
                }
                PlaybackTransition::Failed { report_id, .. } => {
                    self.ephemeral
                        .report_states
                        .insert(report_id.clone(), ReportPlaybackState::Failed);
                    self.ephemeral
                        .queued_report_ids
                        .retain(|id| id != &report_id);
                }
            },
            DomainCommand::Intent(intent) => match intent {
                UserIntent::SetPlatformEnabled {
                    platform_id,
                    enabled,
                } => {
                    set_platform_enabled(&platform_id, enabled, &mut self.settings.preferences);
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetPaused { paused } => {
                    self.ephemeral.is_paused = paused;
                }
                UserIntent::TogglePause => {
                    self.ephemeral.is_paused = !self.ephemeral.is_paused;
                }
                UserIntent::SkipPlayback
                | UserIntent::ToggleQuiet { .. }
                | UserIntent::RetryReport { .. }
                | UserIntent::OpenWindow { .. }
                | UserIntent::CloseWindow { .. }
                | UserIntent::SelectSettingsPanel { .. }
                | UserIntent::PreviewAnnouncementSample
                | UserIntent::TriggerVoiceProviderAction { .. }
                | UserIntent::TriggerSummaryAction { .. }
                | UserIntent::PreviewPersona { .. } => {}
                UserIntent::SetLaunchAtLogin { .. }
                | UserIntent::SetShowTopCapsule { .. }
                | UserIntent::SetShowMenuBar { .. }
                | UserIntent::SetAutomaticSpeech { .. }
                | UserIntent::SetQuietHours { .. }
                | UserIntent::SetAnnouncesTurnStart { .. }
                | UserIntent::SetAnnouncesTurnFinish { .. }
                | UserIntent::SetPrefixMode { .. }
                | UserIntent::SetIntroducesSessions { .. }
                | UserIntent::SelectSummaryProvider { .. }
                | UserIntent::SelectSummaryForm { .. }
                | UserIntent::SetGlobalPersona { .. }
                | UserIntent::InstallPlatformHook { .. }
                | UserIntent::UninstallPlatformHook { .. }
                | UserIntent::CompleteOnboarding
                | UserIntent::DeferOnboarding => {
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::ApplyQuickPreset { speaker, .. }
                | UserIntent::SetSpeakerRate { speaker, .. }
                | UserIntent::SetSpeakerVolume { speaker, .. }
                | UserIntent::SetSpeakerMuted { speaker, .. } => {
                    let norm = normalize_speaker_identity(&speaker);
                    if !is_retired_platform(&norm.source) {
                        self.ensure_speaker_provisioned(&norm);
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::PinSpeaker { speaker, pinned } => {
                    let norm = normalize_speaker_identity(&speaker);
                    if !is_retired_platform(&norm.source) {
                        if pinned {
                            self.settings.pinned_speakers.insert(norm);
                        } else {
                            self.settings.pinned_speakers.remove(&norm);
                        }
                        self.trim_retention(now_secs);
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::SetSpeakerVoice { speaker, voice_id } => {
                    let norm = normalize_speaker_identity(&speaker);
                    let trimmed = voice_id.trim().to_string();
                    if !is_retired_platform(&norm.source) && !trimmed.is_empty() {
                        let policy = canonical_platforms()
                            .into_iter()
                            .find(|p| p.id == norm.source)
                            .map(|p| p.speaker_policy)
                            .unwrap_or(SpeakerPolicy::Platform);
                        if norm.is_platform_speaker() || policy == SpeakerPolicy::Platform {
                            self.settings
                                .platform_defaults
                                .insert(norm.source.clone(), trimmed);
                            let plat_id = SpeakerIdentity::platform_speaker(&norm.source);
                            let entry = self
                                .settings
                                .speakers
                                .entry(plat_id.clone())
                                .or_insert_with(|| SpeakerProfile::new(plat_id));
                            entry.overrides_defaults = false;
                            entry.custom_voice = None;
                            entry.automatic_voice = false;
                        } else {
                            let target_id = if norm.is_project_speaker() {
                                norm
                            } else {
                                self.resolve_speaker(&norm)
                            };
                            if target_id.is_platform_speaker() {
                                self.settings
                                    .platform_defaults
                                    .insert(target_id.source.clone(), trimmed);
                            } else {
                                let entry = self
                                    .settings
                                    .speakers
                                    .entry(target_id.clone())
                                    .or_insert_with(|| SpeakerProfile::new(target_id));
                                entry.overrides_defaults = true;
                                entry.custom_voice = Some(trimmed);
                                entry.automatic_voice = false;
                            }
                        }
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::FollowPlatformVoice { speaker } => {
                    let norm = normalize_speaker_identity(&speaker);
                    if norm.is_platform_speaker() {
                        self.settings.platform_defaults.remove(&norm.source);
                        if let Some(profile) = self.settings.speakers.get_mut(&norm) {
                            profile.overrides_defaults = false;
                            profile.custom_voice = None;
                            profile.automatic_voice = false;
                        }
                    } else if let Some(profile) = self.settings.speakers.get_mut(&norm) {
                        profile.overrides_defaults = false;
                        profile.custom_voice = None;
                        profile.automatic_voice = false;
                    }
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
            .filter(|p| is_platform_enabled(p, &self.settings.preferences))
            .map(|p| p.id.clone())
            .collect();
        let playback_phase = if self.ephemeral.is_paused {
            PlaybackPhase::Paused {
                pending_count: self.ephemeral.queued_report_ids.len(),
            }
        } else if let Some(playing_id) = self.ephemeral.queued_report_ids.iter().find(|id| {
            self.ephemeral.report_states.get(*id) == Some(&ReportPlaybackState::Playing)
        }) {
            PlaybackPhase::Speaking {
                report_id: playing_id.clone(),
                generation: GenerationId(self.ephemeral.generation),
            }
        } else {
            PlaybackPhase::Idle
        };
        ViewModelSnapshot {
            playback_phase,
            pending_queue_count: self.ephemeral.queued_report_ids.len(),
            active_report_ids: self
                .ephemeral
                .reports
                .iter()
                .map(|r| r.report_id.clone())
                .collect(),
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

    #[test]
    fn speaker_and_voice_inheritance_follow_platform_and_project_hierarchy() {
        let mut settings = DomainSettings::default();
        let codex_plat = SpeakerIdentity::platform_speaker("codex");
        let codex_proj = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/Users/dev/sonori".to_string(),
        };
        let codex_sess = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "sess-1".to_string(),
        };

        settings
            .platform_defaults
            .insert("codex".to_string(), "grok:ara".to_string());
        settings
            .speakers
            .insert(codex_plat.clone(), SpeakerProfile::new(codex_plat.clone()));
        settings
            .speakers
            .insert(codex_proj.clone(), SpeakerProfile::new(codex_proj.clone()));
        settings.speakers.insert(
            codex_sess.clone(),
            SpeakerProfile {
                identity: codex_sess.clone(),
                project_speaker: Some(codex_proj.clone()),
                overrides_defaults: false,
                custom_voice: None,
                automatic_voice: false,
            },
        );

        let plat_res = settings.resolve_voice(&codex_plat, "edge:xiaoxiao");
        assert_eq!(plat_res.voice_id, "grok:ara");
        assert_eq!(plat_res.source, VoiceSource::PlatformDefault);

        let proj_res = settings.resolve_voice(&codex_proj, "edge:xiaoxiao");
        assert_eq!(proj_res.voice_id, "grok:ara");
        assert_eq!(proj_res.source, VoiceSource::Speaker(codex_plat.clone()));

        let sess_res = settings.resolve_voice(&codex_sess, "edge:xiaoxiao");
        assert_eq!(sess_res.voice_id, "grok:ara");
        assert_eq!(sess_res.source, VoiceSource::Speaker(codex_proj.clone()));

        let proj_entry = settings.speakers.get_mut(&codex_proj).unwrap();
        proj_entry.overrides_defaults = true;
        proj_entry.custom_voice = Some("qwen:cherry".to_string());

        let proj_own = settings.resolve_voice(&codex_proj, "edge:xiaoxiao");
        assert_eq!(proj_own.voice_id, "qwen:cherry");
        assert_eq!(proj_own.source, VoiceSource::Own);

        let sess_via_proj = settings.resolve_voice(&codex_sess, "edge:xiaoxiao");
        assert_eq!(sess_via_proj.voice_id, "qwen:cherry");
        assert_eq!(sess_via_proj.source, VoiceSource::Speaker(codex_proj));
    }

    #[test]
    fn unify_platform_voices_enforces_single_ownership_and_strips_automatic_voices() {
        let codex_plat = SpeakerIdentity::platform_speaker("codex");
        let cindy_plat = SpeakerIdentity::platform_speaker("cindy");
        let codex_proj = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/sonori".to_string(),
        };

        let mut settings = DomainSettings {
            schema_version: 4,
            preferences: SourcePreferences::default(),
            platform_defaults: BTreeMap::from([("cindy".to_string(), "openai:alloy".to_string())]),
            speakers: BTreeMap::from([
                (
                    codex_plat.clone(),
                    SpeakerProfile {
                        identity: codex_plat.clone(),
                        project_speaker: None,
                        overrides_defaults: true,
                        custom_voice: Some("grok:eve".to_string()),
                        automatic_voice: false,
                    },
                ),
                (
                    cindy_plat.clone(),
                    SpeakerProfile {
                        identity: cindy_plat.clone(),
                        project_speaker: None,
                        overrides_defaults: true,
                        custom_voice: Some("grok:stale".to_string()),
                        automatic_voice: false,
                    },
                ),
                (
                    codex_proj.clone(),
                    SpeakerProfile {
                        identity: codex_proj.clone(),
                        project_speaker: None,
                        overrides_defaults: true,
                        custom_voice: Some("auto:assigned".to_string()),
                        automatic_voice: true,
                    },
                ),
            ]),
            pinned_speakers: BTreeSet::new(),
            platform_voices_unified: false,
        }
        .sanitized();

        assert!(settings.platform_voices_unified);
        assert_eq!(
            settings.platform_defaults.get("codex").map(String::as_str),
            Some("grok:eve")
        );
        assert_eq!(
            settings.platform_defaults.get("cindy").map(String::as_str),
            Some("openai:alloy"),
            "existing platform_defaults entry must win over legacy platform speaker custom_voice"
        );
        assert!(!settings.speakers[&codex_plat].overrides_defaults);
        assert_eq!(settings.speakers[&codex_plat].custom_voice, None);
        assert!(!settings.speakers[&codex_proj].overrides_defaults);
        assert_eq!(settings.speakers[&codex_proj].custom_voice, None);

        settings
            .speakers
            .get_mut(&codex_plat)
            .unwrap()
            .custom_voice = Some("late:override".to_string());
        settings
            .speakers
            .get_mut(&codex_plat)
            .unwrap()
            .overrides_defaults = true;
        settings.platform_defaults.remove("codex");
        let second = settings.sanitized();
        assert_eq!(
            second.platform_defaults.get("codex"),
            None,
            "once platform_voices_unified is true, platform speaker custom_voice is never re-promoted"
        );
        assert!(!second.speakers[&codex_plat].overrides_defaults);
    }

    #[test]
    fn completion_skips_queued_opening_for_same_session_but_preserves_playing_opening() {
        let mut state = CoreState::default();
        let sess_a = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "sess-a".to_string(),
        };
        let sess_b = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "sess-b".to_string(),
        };

        state.apply(
            DomainCommand::Ingest(IngestEvent {
                report_id: "open-a1".to_string(),
                agent: sess_a.clone(),
                is_opening: true,
                body_text: "开始检查代码".to_string(),
                occurred_at_secs: 100,
                received_at_secs: 100,
                source_time_unknown: false,
            }),
            100,
        );
        state.apply(
            DomainCommand::Ingest(IngestEvent {
                report_id: "open-b1".to_string(),
                agent: sess_b.clone(),
                is_opening: true,
                body_text: "另一个会话的开场".to_string(),
                occurred_at_secs: 101,
                received_at_secs: 101,
                source_time_unknown: false,
            }),
            101,
        );
        assert_eq!(
            state.report_state("open-a1"),
            Some(ReportPlaybackState::Queued)
        );

        state.apply(
            DomainCommand::Ingest(IngestEvent {
                report_id: "done-a1".to_string(),
                agent: sess_a.clone(),
                is_opening: false,
                body_text: "检查完成，测试全部通过。".to_string(),
                occurred_at_secs: 105,
                received_at_secs: 105,
                source_time_unknown: false,
            }),
            105,
        );

        assert_eq!(
            state.report_state("open-a1"),
            Some(ReportPlaybackState::Skipped),
            "unplayed Queued opening for sess_a must be skipped when completion arrives"
        );
        assert_eq!(
            state.report_state("open-b1"),
            Some(ReportPlaybackState::Queued),
            "opening for sess_b must remain untouched"
        );
        assert_eq!(
            state.ephemeral.queued_report_ids,
            vec!["open-b1".to_string(), "done-a1".to_string()]
        );

        state.apply(
            DomainCommand::Playback(PlaybackTransition::Started {
                report_id: "open-b1".to_string(),
                generation: GenerationId(2),
            }),
            106,
        );
        assert_eq!(
            state.report_state("open-b1"),
            Some(ReportPlaybackState::Playing)
        );

        state.apply(
            DomainCommand::Ingest(IngestEvent {
                report_id: "done-b1".to_string(),
                agent: sess_b,
                is_opening: false,
                body_text: "会话 B 完成。".to_string(),
                occurred_at_secs: 107,
                received_at_secs: 107,
                source_time_unknown: false,
            }),
            107,
        );
        assert_eq!(
            state.report_state("open-b1"),
            Some(ReportPlaybackState::Playing),
            "already-Playing opening must not be skipped when completion arrives"
        );
        assert_eq!(
            state.ephemeral.queued_report_ids,
            vec![
                "open-b1".to_string(),
                "done-a1".to_string(),
                "done-b1".to_string()
            ]
        );

        state.apply(
            DomainCommand::Playback(PlaybackTransition::Finished {
                report_id: "done-b1".to_string(),
                generation: GenerationId(4),
            }),
            108,
        );
        let repeat_effects = state.apply(
            DomainCommand::Ingest(IngestEvent {
                report_id: "done-b2".to_string(),
                agent: SpeakerIdentity {
                    source: "codex".to_string(),
                    session_id: "sess-b".to_string(),
                },
                is_opening: false,
                body_text: "会话 B 完成。".to_string(),
                occurred_at_secs: 109,
                received_at_secs: 109,
                source_time_unknown: false,
            }),
            109,
        );
        assert_eq!(
            repeat_effects.len(),
            1,
            "new turn with new report_id after previous report finished must not be suppressed as duplicate"
        );
    }

    #[test]
    fn raw_state_json_and_sqlite_migration_strip_ephemeral_fields_and_normalize_sources() {
        let raw_json = r#"{
            "schemaVersion": 3,
            "paused": true,
            "automaticallySeparateVoices": true,
            "preferences": {
                "hookEnabledSources": ["claude_code", "zcode", "cursor", "deepseek_cli"],
                "hookDisabledSources": ["yobiru", "claude"]
            },
            "platformDefaults": {
                "claude_code": "grok:ara",
                "cursor": "grok:gone"
            },
            "speakers": [
                {
                    "identity": { "source": "claude", "sessionId": "__platform__" },
                    "overridesDefaults": true,
                    "customVoice": "grok:ignored"
                },
                {
                    "identity": { "source": "zcode", "sessionId": "project:/app" },
                    "overridesDefaults": true,
                    "customVoice": "qwen:ethan"
                }
            ],
            "pinnedSpeakers": [
                { "source": "claude_code", "sessionId": "__platform__" },
                { "source": "zcode", "sessionId": "project:/app" },
                { "source": "codex", "sessionId": "ephemeral-session-42" },
                { "source": "opencode", "sessionId": "__platform__" }
            ],
            "reports": [{ "reportId": "r-secret", "bodyText": "should never persist" }],
            "queue": ["r-secret"]
        }"#;

        let settings = DomainSettings::from_raw_state_json(raw_json).expect("parse raw state.json");
        assert_eq!(settings.schema_version, 5);
        assert!(settings.platform_voices_unified);
        assert_eq!(
            settings.preferences.hook_enabled_sources,
            BTreeSet::from([
                "claude-code".to_string(),
                "deepseek-harness".to_string(),
                "zcode".to_string()
            ])
        );
        assert!(settings.preferences.hook_disabled_sources.is_empty());
        assert_eq!(
            settings.platform_defaults.get("claude-code").map(String::as_str),
            Some("grok:ara")
        );
        assert!(!settings.platform_defaults.contains_key("cursor"));
        assert_eq!(settings.pinned_speakers.len(), 2);

        let reserialized = serde_json::to_string(&settings).expect("serialize v5 state.json");
        assert!(!reserialized.contains("reports"));
        assert!(!reserialized.contains("queue"));
        assert!(!reserialized.contains("paused"));
        assert!(!reserialized.contains("r-secret"));

        let sqlite_dump = LegacySqliteDump {
            settings_snapshot: Some(DomainSettings {
                schema_version: 2,
                preferences: SourcePreferences {
                    hook_enabled_sources: BTreeSet::from(["deepseek_cli".to_string()]),
                    hook_disabled_sources: BTreeSet::new(),
                },
                platform_defaults: BTreeMap::new(),
                speakers: BTreeMap::from([(
                    SpeakerIdentity::platform_speaker("codex"),
                    SpeakerProfile {
                        identity: SpeakerIdentity::platform_speaker("codex"),
                        project_speaker: None,
                        overrides_defaults: true,
                        custom_voice: Some("stale:snapshot".to_string()),
                        automatic_voice: false,
                    },
                )]),
                pinned_speakers: BTreeSet::new(),
                platform_voices_unified: false,
            }),
            ordered_agents: vec![SpeakerProfile {
                identity: SpeakerIdentity::platform_speaker("codex"),
                project_speaker: None,
                overrides_defaults: true,
                custom_voice: Some("grok:from-agents-table".to_string()),
                automatic_voice: false,
            }],
            ignored_reports: vec![serde_json::json!({"id": "old-sqlite-report"})],
            ignored_queue: vec![serde_json::json!("old-sqlite-report")],
        };

        let migrated = DomainSettings::load_or_migrate(None, Some(&sqlite_dump));
        assert_eq!(
            migrated.platform_defaults.get("codex").map(String::as_str),
            Some("grok:from-agents-table"),
            "agents table must overwrite stale settings.snapshot speakers during SQLite import"
        );

        let existing_preferred = DomainSettings::load_or_migrate(Some(&settings), Some(&sqlite_dump));
        assert_eq!(
            existing_preferred.platform_defaults.get("codex"),
            None,
            "when state.json already exists, legacy SQLite must be ignored"
        );
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenDomainStateFile {
        voice_inheritance_vectors: Vec<VoiceInheritanceVector>,
        unify_platform_voices_vectors: Vec<UnifyPlatformVoicesVector>,
        intake_lifecycle_vectors: Vec<IntakeLifecycleVector>,
        persistence_sanitization_vectors: Vec<PersistenceSanitizationVector>,
        legacy_sqlite_migration_vectors: Vec<LegacySqliteMigrationVector>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct VoiceInheritanceVector {
        description: String,
        system_default_voice: String,
        platform_defaults: BTreeMap<String, String>,
        speakers: Vec<SpeakerProfile>,
        target: SpeakerIdentity,
        expected_resolved_speaker: SpeakerIdentity,
        expected_resolution: VoiceResolution,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct UnifyPlatformVoicesVector {
        description: String,
        input: DomainSettings,
        expected_platform_defaults: BTreeMap<String, String>,
        expected_platform_voices_unified: bool,
        expected_speaker_overrides: BTreeMap<String, bool>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "camelCase")]
    enum GoldenIntakeStep {
        #[serde(rename_all = "camelCase")]
        Ingest {
            report_id: String,
            agent: SpeakerIdentity,
            is_opening: bool,
            body_text: String,
            occurred_at_secs: i64,
            received_at_secs: i64,
            source_time_unknown: bool,
        },
        #[serde(rename_all = "camelCase")]
        Playback {
            transition: String,
            report_id: String,
            generation: u64,
        },
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct IntakeLifecycleVector {
        description: String,
        initial_enabled_platforms: Vec<String>,
        steps: Vec<GoldenIntakeStep>,
        expected_queued_report_ids: Vec<String>,
        expected_report_states: BTreeMap<String, ReportPlaybackState>,
        expected_emitted_speak_report_ids: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PersistenceSanitizationVector {
        description: String,
        raw_json: String,
        expected_schema_version: u32,
        expected_enabled_sources: Vec<String>,
        expected_disabled_sources: Vec<String>,
        expected_platform_defaults: BTreeMap<String, String>,
        expected_pinned_speakers: Vec<SpeakerIdentity>,
        forbidden_substrings_in_serialized: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct LegacySqliteMigrationVector {
        description: String,
        existing_state_json: Option<DomainSettings>,
        legacy_sqlite: LegacySqliteDump,
        expected_platform_defaults: BTreeMap<String, String>,
        expected_enabled_sources: Vec<String>,
        expected_pinned_speakers: Vec<SpeakerIdentity>,
        expected_speaker_custom_voices: BTreeMap<String, Option<String>>,
    }

    fn load_domain_state_golden() -> GoldenDomainStateFile {
        let raw = include_str!("../../../Tests/golden/domain_state.json");
        serde_json::from_str(raw).expect("valid domain_state.json")
    }

    #[test]
    fn golden_voice_inheritance_and_platform_unification_vectors_pass() {
        let golden = load_domain_state_golden();
        assert!(golden.voice_inheritance_vectors.len() >= 8);
        for vec in golden.voice_inheritance_vectors {
            let mut settings = DomainSettings {
                platform_defaults: vec.platform_defaults,
                ..DomainSettings::default()
            };
            for sp in vec.speakers {
                settings.speakers.insert(sp.identity.clone(), sp);
            }
            assert_eq!(
                settings.resolve_speaker(&vec.target),
                vec.expected_resolved_speaker,
                "speaker resolution mismatch in {}",
                vec.description
            );
            assert_eq!(
                settings.resolve_voice(&vec.target, &vec.system_default_voice),
                vec.expected_resolution,
                "voice resolution mismatch in {}",
                vec.description
            );
        }

        for vec in golden.unify_platform_voices_vectors {
            let unified = vec.input.sanitized();
            assert_eq!(
                unified.platform_defaults, vec.expected_platform_defaults,
                "platform_defaults mismatch in {}",
                vec.description
            );
            assert_eq!(
                unified.platform_voices_unified, vec.expected_platform_voices_unified,
                "platform_voices_unified mismatch in {}",
                vec.description
            );
            for (key, expected_override) in vec.expected_speaker_overrides {
                let (src, sess) = key.split_once(':').expect("source:sessionId key");
                let id = SpeakerIdentity {
                    source: src.to_string(),
                    session_id: sess.to_string(),
                };
                let profile = unified.speakers.get(&id).expect("speaker present");
                assert_eq!(
                    profile.overrides_defaults, expected_override,
                    "overrides_defaults mismatch for {key} in {}",
                    vec.description
                );
            }
        }
    }

    #[test]
    fn golden_intake_lifecycle_persistence_and_sqlite_migration_vectors_pass() {
        let golden = load_domain_state_golden();
        for vec in golden.intake_lifecycle_vectors {
            let mut state = CoreState::default();
            for p in &vec.initial_enabled_platforms {
                set_platform_enabled(p, true, &mut state.settings.preferences);
            }
            if !vec.initial_enabled_platforms.iter().any(|p| p == "codex") {
                set_platform_enabled("codex", false, &mut state.settings.preferences);
            }
            let mut emitted_speak_ids = Vec::new();
            for step in vec.steps {
                let effects = match step {
                    GoldenIntakeStep::Ingest {
                        report_id,
                        agent,
                        is_opening,
                        body_text,
                        occurred_at_secs,
                        received_at_secs,
                        source_time_unknown,
                    } => state.apply(
                        DomainCommand::Ingest(IngestEvent {
                            report_id,
                            agent,
                            is_opening,
                            body_text,
                            occurred_at_secs,
                            received_at_secs,
                            source_time_unknown,
                        }),
                        received_at_secs,
                    ),
                    GoldenIntakeStep::Playback {
                        transition,
                        report_id,
                        generation,
                    } => {
                        let trans = match transition.as_str() {
                            "started" => PlaybackTransition::Started {
                                report_id,
                                generation: GenerationId(generation),
                            },
                            "finished" => PlaybackTransition::Finished {
                                report_id,
                                generation: GenerationId(generation),
                            },
                            other => PlaybackTransition::Failed {
                                report_id,
                                generation: GenerationId(generation),
                                reason_code: other.to_string(),
                            },
                        };
                        state.apply(DomainCommand::Playback(trans), 0)
                    }
                };
                for eff in effects {
                    if let DomainEffect::SynthesizeAndSpeak { report_id, .. } = eff {
                        emitted_speak_ids.push(report_id);
                    }
                }
            }
            assert_eq!(
                state.ephemeral.queued_report_ids, vec.expected_queued_report_ids,
                "queued_report_ids mismatch in {}",
                vec.description
            );
            assert_eq!(
                state.ephemeral.report_states, vec.expected_report_states,
                "report_states mismatch in {}",
                vec.description
            );
            assert_eq!(
                emitted_speak_ids, vec.expected_emitted_speak_report_ids,
                "emitted speak IDs mismatch in {}",
                vec.description
            );
        }

        for vec in golden.persistence_sanitization_vectors {
            let sanitized =
                DomainSettings::from_raw_state_json(&vec.raw_json).expect("parse raw_json");
            assert_eq!(sanitized.schema_version, vec.expected_schema_version);
            let enabled: Vec<String> = sanitized
                .preferences
                .hook_enabled_sources
                .iter()
                .cloned()
                .collect();
            let disabled: Vec<String> = sanitized
                .preferences
                .hook_disabled_sources
                .iter()
                .cloned()
                .collect();
            assert_eq!(
                enabled, vec.expected_enabled_sources,
                "enabled sources mismatch in {}",
                vec.description
            );
            assert_eq!(
                disabled, vec.expected_disabled_sources,
                "disabled sources mismatch in {}",
                vec.description
            );
            assert_eq!(
                sanitized.platform_defaults, vec.expected_platform_defaults,
                "platform_defaults mismatch in {}",
                vec.description
            );
            let pinned: Vec<SpeakerIdentity> =
                sanitized.pinned_speakers.iter().cloned().collect();
            assert_eq!(
                pinned, vec.expected_pinned_speakers,
                "pinned_speakers mismatch in {}",
                vec.description
            );
            let serialized = serde_json::to_string(&sanitized).expect("serialize sanitized");
            for forbidden in vec.forbidden_substrings_in_serialized {
                assert!(
                    !serialized.contains(&forbidden),
                    "serialized state.json leaked forbidden substring {forbidden:?} in {}",
                    vec.description
                );
            }
        }

        for vec in golden.legacy_sqlite_migration_vectors {
            let migrated = DomainSettings::load_or_migrate(
                vec.existing_state_json.as_ref(),
                Some(&vec.legacy_sqlite),
            );
            assert_eq!(
                migrated.platform_defaults, vec.expected_platform_defaults,
                "platform_defaults mismatch in {}",
                vec.description
            );
            let enabled: Vec<String> = migrated
                .preferences
                .hook_enabled_sources
                .iter()
                .cloned()
                .collect();
            assert_eq!(
                enabled, vec.expected_enabled_sources,
                "enabled sources mismatch in {}",
                vec.description
            );
            let pinned: Vec<SpeakerIdentity> =
                migrated.pinned_speakers.iter().cloned().collect();
            assert_eq!(
                pinned, vec.expected_pinned_speakers,
                "pinned_speakers mismatch in {}",
                vec.description
            );
            for (key, expected_voice) in vec.expected_speaker_custom_voices {
                let (src, sess) = key.split_once(':').expect("source:sessionId key");
                let id = SpeakerIdentity {
                    source: src.to_string(),
                    session_id: sess.to_string(),
                };
                let profile = migrated.speakers.get(&id).expect("migrated speaker present");
                assert_eq!(
                    profile.custom_voice, expected_voice,
                    "custom_voice mismatch for {key} in {}",
                    vec.description
                );
            }
        }
    }
}
