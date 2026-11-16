use crate::bulletin::BulletinBoard;
use crate::settings::{
    is_platform_enabled, platform_awaits_opt_in, set_platform_enabled, DomainSettings,
};
use crate::speaker::{dropped_report_ids, RetainedReport};
use sonori_contract::{
    canonical_platforms, is_canonical_platform, AppStoreSnapshot, BroadcastMode, BroadcastStyle,
    CoreReducer, DomainCommand, DomainEffect, EditorialRequest, GenerationId, IngestEvent,
    PlatformLink, PlatformSnapshotEntry, PlaybackPhase, PlaybackTransition, QuietMode,
    ReportPlaybackState, RetentionLimits, SpeakerDeliveryOverride, SpeakerIdentity, SpeakerPolicy,
    SpeakerProfile, SpeakerSnapshotEntry, UserIntent, ViewModelSnapshot, VoiceResolution,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EphemeralInbox {
    pub reports: Vec<IngestEvent>,
    pub report_states: BTreeMap<String, ReportPlaybackState>,
    pub queued_report_ids: Vec<String>,
    pub seen_report_ids: BTreeSet<String>,
    pub introduced_sessions: BTreeSet<SpeakerIdentity>,
    pub bulletin_board: BulletinBoard,
    pub is_paused: bool,
    pub quiet_mode: QuietMode,
    pub local_utc_offset_secs: i32,
    pub generation: u64,
}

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

    pub fn is_automatic_speech_allowed(
        &self,
        resolved_speaker: &SpeakerIdentity,
        now_secs: i64,
    ) -> bool {
        let p = &self.settings.playback;
        matches!(self.ephemeral.quiet_mode, QuietMode::Off)
            && p.automatic_speech
            && p.announces_turn_finish
            && !p.is_quiet_at(now_secs, self.ephemeral.local_utc_offset_secs)
            && !self.settings.resolve_delivery(resolved_speaker).muted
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

    pub fn current_skippable_report_id(&self) -> Option<String> {
        self.ephemeral
            .queued_report_ids
            .iter()
            .find(|id| {
                self.ephemeral.report_states.get(*id) == Some(&ReportPlaybackState::Playing)
            })
            .cloned()
            .or_else(|| self.ephemeral.queued_report_ids.first().cloned())
    }

    pub fn playback_phase(&self) -> PlaybackPhase {
        if self.ephemeral.is_paused {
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
        }
    }

    pub fn platform_snapshots(&self, system_default_voice: &str) -> Vec<PlatformSnapshotEntry> {
        canonical_platforms()
            .into_iter()
            .map(|p| {
                let enabled = is_platform_enabled(&p, &self.settings.preferences);
                let awaits_opt_in = platform_awaits_opt_in(&p, &self.settings.preferences);
                let default_voice_id = self
                    .settings
                    .platform_defaults
                    .get(&p.id)
                    .cloned()
                    .unwrap_or_else(|| system_default_voice.to_string());
                let received_count = self
                    .ephemeral
                    .reports
                    .iter()
                    .filter(|r| r.agent.source == p.id)
                    .count();
                let link = if !enabled {
                    if awaits_opt_in {
                        PlatformLink::AwaitingOptIn
                    } else {
                        PlatformLink::TurnedOff
                    }
                } else if received_count > 0 {
                    PlatformLink::HookReceived {
                        count: received_count,
                    }
                } else {
                    PlatformLink::Watching
                };
                PlatformSnapshotEntry {
                    id: p.id,
                    name: p.name,
                    enabled,
                    awaits_opt_in,
                    default_voice_id,
                    link,
                }
            })
            .collect()
    }

    pub fn app_store_snapshot(&self, system_default_voice: &str) -> AppStoreSnapshot {
        let base = self.snapshot();
        let platforms = self.platform_snapshots(system_default_voice);

        let speakers = self
            .settings
            .speakers
            .values()
            .map(|profile| {
                let resolved_speaker = self.resolve_speaker(&profile.identity);
                let voice_resolution =
                    self.resolve_voice(&profile.identity, system_default_voice);
                SpeakerSnapshotEntry {
                    identity: profile.identity.clone(),
                    resolved_speaker,
                    voice_resolution,
                    is_pinned: self.settings.pinned_speakers.contains(&profile.identity),
                    overrides_defaults: profile.overrides_defaults,
                }
            })
            .collect();

        AppStoreSnapshot {
            playback_phase: base.playback_phase,
            pending_queue_count: base.pending_queue_count,
            active_report_ids: base.active_report_ids,
            enabled_platforms: base.enabled_platforms,
            platforms,
            speakers,
            pinned_speakers: self.settings.pinned_speakers.clone(),
        }
    }

    fn ensure_speaker_provisioned(&mut self, agent: &SpeakerIdentity) {
        if !is_canonical_platform(&agent.source) {
            return;
        }
        let platform_id = SpeakerIdentity::platform_speaker(&agent.source);
        self.settings
            .speakers
            .entry(platform_id.clone())
            .or_insert_with(|| SpeakerProfile::new(platform_id));
        if DomainSettings::should_provision_speaker_profile(agent) {
            self.settings
                .speakers
                .entry(agent.clone())
                .or_insert_with(|| SpeakerProfile::new(agent.clone()));
        }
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
            DomainCommand::Ingest(event) => {
                let event = *event;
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
                let resolved_speaker = self.resolve_speaker(&event.agent);
                let mode = self.settings.bulletin.mode;
                let speak_audio = mode.speaks_audio()
                    && self.is_automatic_speech_allowed(&event.agent, now_secs);

                if speak_audio {
                    self.ephemeral.queued_report_ids.push(event.report_id.clone());
                    self.ephemeral
                        .report_states
                        .insert(event.report_id.clone(), ReportPlaybackState::Queued);
                    self.ephemeral.introduced_sessions.insert(event.agent.clone());
                } else {
                    self.ephemeral
                        .report_states
                        .insert(event.report_id.clone(), ReportPlaybackState::Skipped);
                }

                let admitted_locator = (!event.is_opening && mode.shows_bulletin()).then(|| {
                    self.ephemeral.bulletin_board.admit_or_supersede(
                        &event,
                        resolved_speaker.clone(),
                        self.settings.bulletin.capacity,
                        gen,
                    )
                });

                if !self.ephemeral.is_paused {
                    if mode == BroadcastMode::Voice && speak_audio {
                        effects.push(DomainEffect::SynthesizeAndSpeak {
                            report_id: event.report_id.clone(),
                            speaker: resolved_speaker,
                            text: event.body_text.clone(),
                            task_context: event.task_context.clone(),
                            generation: gen,
                            prepared_status: event.prepared_status,
                        });
                    } else if speak_audio || admitted_locator.is_some() {
                        let conversation_key = admitted_locator
                            .map(|l| l.conversation_key)
                            .unwrap_or_else(|| BulletinBoard::effective_locator(&event).conversation_key);
                        let delivery = self.settings.resolve_delivery(&event.agent);
                        effects.push(DomainEffect::PrepareEditorial(Box::new(EditorialRequest {
                            report_id: event.report_id.clone(),
                            conversation_key,
                            speaker: resolved_speaker,
                            raw_text: event.body_text.clone(),
                            task_context: event.task_context.clone(),
                            persona_id: delivery
                                .persona_id
                                .or_else(|| self.settings.playback.global_persona_id.clone()),
                            style_prompt: self.settings.bulletin.style_prompt.clone(),
                            custom_delivery_cue: delivery.custom_delivery_cue,
                            generation: gen,
                            refine_bulletin: !event.is_opening && !event.prepared_status,
                            speak_audio,
                            prepared_status: event.prepared_status,
                        })));
                    }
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
                    if self.ephemeral.report_states.get(&report_id)
                        != Some(&ReportPlaybackState::Skipped)
                    {
                        self.ephemeral
                            .report_states
                            .insert(report_id.clone(), ReportPlaybackState::Played);
                    }
                    self.ephemeral
                        .queued_report_ids
                        .retain(|id| id != &report_id);
                }
                PlaybackTransition::Failed { report_id, .. } => {
                    if self.ephemeral.report_states.get(&report_id)
                        != Some(&ReportPlaybackState::Skipped)
                    {
                        self.ephemeral
                            .report_states
                            .insert(report_id.clone(), ReportPlaybackState::Failed);
                    }
                    self.ephemeral
                        .queued_report_ids
                        .retain(|id| id != &report_id);
                }
            },
            DomainCommand::BulletinRefined { conversation_key, report_id, generation, content } => {
                self.ephemeral.bulletin_board.apply_refinement(&conversation_key, &report_id, generation, *content);
            }
            DomainCommand::SessionFocusFinished { conversation_key, failure } => {
                self.ephemeral.bulletin_board.record_jump_failure(&conversation_key, failure);
            }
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
                UserIntent::SkipPlayback => {
                    if let Some(id) = self.current_skippable_report_id() {
                        self.ephemeral
                            .queued_report_ids
                            .retain(|queued_id| queued_id != &id);
                        self.ephemeral
                            .report_states
                            .insert(id, ReportPlaybackState::Skipped);
                    }
                }
                UserIntent::ToggleQuiet { enabled } => {
                    self.ephemeral.quiet_mode = if enabled {
                        for id in self.ephemeral.queued_report_ids.drain(..) {
                            self.ephemeral
                                .report_states
                                .insert(id, ReportPlaybackState::Skipped);
                        }
                        QuietMode::Manual
                    } else {
                        QuietMode::Off
                    };
                }
                UserIntent::RetryReport { .. }
                | UserIntent::OpenWindow { .. }
                | UserIntent::CloseWindow { .. }
                | UserIntent::SelectSettingsPanel { .. }
                | UserIntent::PreviewAnnouncementSample
                | UserIntent::TriggerVoiceProviderAction { .. }
                | UserIntent::TriggerSummaryAction { .. }
                | UserIntent::PreviewPersona { .. }
                | UserIntent::CheckForUpdates
                | UserIntent::DownloadUpdate
                | UserIntent::InstallUpdateAndRelaunch
                | UserIntent::DismissUpdateError => {}
                UserIntent::SetAutoCheckUpdates { enabled } => {
                    self.settings.playback.auto_check_updates = enabled;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SelectSummaryProvider { provider } => {
                    self.settings.summary_provider = Some(provider);
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SelectSummaryForm { form } => {
                    self.settings.summary_form = Some(form);
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetLaunchAtLogin { enabled } => {
                    self.settings.playback.launch_at_login = enabled;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetShowTopCapsule { enabled } => {
                    self.settings.playback.show_top_capsule = enabled;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetShowMenuBar { show } => {
                    self.settings.playback.show_menu_bar = show;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetAutomaticSpeech { enabled } => {
                    self.settings.playback.automatic_speech = enabled;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetQuietHours {
                    enabled,
                    start_hour,
                    end_hour,
                } => {
                    self.settings.playback.quiet_hours_enabled = enabled;
                    self.settings.playback.quiet_hours_start = start_hour.min(23);
                    self.settings.playback.quiet_hours_end = end_hour.min(23);
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetAnnouncesTurnStart { .. } => {
                    self.settings.playback.announces_turn_start = false;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetAnnouncesTurnFinish { enabled } => {
                    self.settings.playback.announces_turn_finish = enabled;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetPrefixMode {
                    mode,
                    custom_prefix,
                } => {
                    self.settings.playback.prefix_mode = mode;
                    self.settings.playback.custom_prefix = custom_prefix.trim().to_string();
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetIntroducesSessions { .. } => {
                    self.settings.playback.introduces_sessions = false;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetGlobalPersona { persona_id } => {
                    self.settings.playback.global_persona_id =
                        BroadcastStyle::normalize_global_slug(persona_id.as_deref());
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetSpeakerPersona {
                    speaker,
                    persona_id,
                } => {
                    if is_canonical_platform(&speaker.source) {
                        self.ensure_speaker_provisioned(&speaker);
                        let reset_override = persona_id.as_deref().is_none_or(|s| s.trim().is_empty());
                        let cleaned = BroadcastStyle::normalize_override_slug(persona_id.as_deref());
                        let entry = self.settings.delivery_mut(speaker.clone());
                        entry.persona_id = cleaned;
                        if reset_override {
                            entry.custom_delivery_cue = None;
                        }
                        if self
                            .settings
                            .speaker_delivery
                            .get(&speaker)
                            .is_some_and(SpeakerDeliveryOverride::is_empty)
                        {
                            self.settings.speaker_delivery.remove(&speaker);
                        }
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::InstallPlatformHook { .. }
                | UserIntent::UninstallPlatformHook { .. } => {
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::CompleteOnboarding => {
                    self.settings.playback.onboarding_completed = true;
                    self.settings.playback.onboarding_deferred = false;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::DeferOnboarding => {
                    self.settings.playback.onboarding_deferred = true;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetSpeakerRate { speaker, rate_milli } => {
                    if is_canonical_platform(&speaker.source) {
                        self.ensure_speaker_provisioned(&speaker);
                        self.settings.delivery_mut(speaker).rate_milli =
                            Some(rate_milli.clamp(500, 2000));
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::SetSpeakerVolume { speaker, volume_milli } => {
                    if is_canonical_platform(&speaker.source) {
                        self.ensure_speaker_provisioned(&speaker);
                        self.settings.delivery_mut(speaker).volume_milli =
                            Some(volume_milli.min(2000));
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::SetSpeakerMuted { speaker, muted } => {
                    if is_canonical_platform(&speaker.source) {
                        self.ensure_speaker_provisioned(&speaker);
                        self.settings.delivery_mut(speaker).muted = Some(muted);
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::SetCustomDeliveryCue { speaker, cue } => {
                    if is_canonical_platform(&speaker.source) {
                        self.ensure_speaker_provisioned(&speaker);
                        let cleaned: String = cue
                            .chars()
                            .filter(|c| !c.is_control() || *c == ' ')
                            .take(sonori_contract::MAX_BULLETIN_STYLE_PROMPT_CHARS)
                            .collect();
                        self.settings.delivery_mut(speaker.clone()).custom_delivery_cue = None;
                        let parent_has_cue = !self
                            .settings
                            .resolve_delivery(&speaker)
                            .custom_delivery_cue
                            .is_empty();
                        self.settings.delivery_mut(speaker.clone()).custom_delivery_cue =
                            if cleaned.trim().is_empty() {
                                parent_has_cue.then(String::new)
                            } else {
                                Some(cleaned)
                            };
                        if self
                            .settings
                            .speaker_delivery
                            .get(&speaker)
                            .is_some_and(SpeakerDeliveryOverride::is_empty)
                        {
                            self.settings.speaker_delivery.remove(&speaker);
                        }
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::SelectReadingShape { speaker, shape } => {
                    if is_canonical_platform(&speaker.source) {
                        self.ensure_speaker_provisioned(&speaker);
                        self.settings.delivery_mut(speaker).reading_shape = Some(shape);
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::PinSpeaker { speaker, pinned } => {
                    if is_canonical_platform(&speaker.source) {
                        if pinned {
                            self.settings.pinned_speakers.insert(speaker);
                        } else {
                            self.settings.pinned_speakers.remove(&speaker);
                        }
                        self.trim_retention(now_secs);
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::SetSpeakerVoice { speaker, voice_id } => {
                    let trimmed = voice_id.trim().to_string();
                    if is_canonical_platform(&speaker.source) && !trimmed.is_empty() {
                        let policy = canonical_platforms()
                            .into_iter()
                            .find(|p| p.id == speaker.source)
                            .map(|p| p.speaker_policy)
                            .unwrap_or(SpeakerPolicy::Platform);
                        if speaker.is_platform_speaker() || policy == SpeakerPolicy::Platform {
                            self.settings
                                .platform_defaults
                                .insert(speaker.source.clone(), trimmed);
                            let plat_id = SpeakerIdentity::platform_speaker(&speaker.source);
                            let entry = self
                                .settings
                                .speakers
                                .entry(plat_id.clone())
                                .or_insert_with(|| SpeakerProfile::new(plat_id));
                            entry.overrides_defaults = false;
                            entry.custom_voice = None;
                        } else {
                            let target_id = if speaker.is_project_speaker() {
                                speaker
                            } else {
                                self.resolve_speaker(&speaker)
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
                            }
                        }
                        effects.push(DomainEffect::PersistSettingsOnly);
                    }
                }
                UserIntent::FollowPlatformVoice { speaker } => {
                    if speaker.is_platform_speaker() {
                        self.settings.platform_defaults.remove(&speaker.source);
                    }
                    if let Some(profile) = self.settings.speakers.get_mut(&speaker) {
                        profile.overrides_defaults = false;
                        profile.custom_voice = None;
                    }
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetBroadcastMode { mode } => {
                    self.settings.bulletin.mode = mode;
                    if mode == BroadcastMode::SilentBulletin {
                        for id in self.ephemeral.queued_report_ids.drain(..) {
                            self.ephemeral
                                .report_states
                                .insert(id, ReportPlaybackState::Skipped);
                        }
                    }
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetBulletinSurface { surface } => { self.settings.bulletin.surface = surface; effects.push(DomainEffect::PersistSettingsOnly); }
                UserIntent::SetBulletinCapacity { capacity } => { self.settings.bulletin.capacity = capacity; effects.push(DomainEffect::PersistSettingsOnly); }
                UserIntent::SetBulletinAnchor { anchor } => { self.settings.bulletin.anchor = anchor.sanitized(); effects.push(DomainEffect::PersistSettingsOnly); }
                UserIntent::SetBulletinStyle { prompt } => {
                    self.settings.bulletin.style_prompt = prompt
                        .chars()
                        .filter(|c| !c.is_control() || *c == ' ')
                        .take(sonori_contract::MAX_BULLETIN_STYLE_PROMPT_CHARS)
                        .collect();
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::SetDecisionTriageEnabled { enabled } => {
                    self.settings.bulletin.decision_triage_enabled = enabled;
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
                UserIntent::ActivateBulletinSlip { conversation_key } => {
                    if let Some(locator) = self
                        .ephemeral
                        .bulletin_board
                        .mark_visited(&conversation_key)
                    {
                        effects.push(DomainEffect::FocusSession {
                            conversation_key,
                            locator: Box::new(locator),
                        });
                    }
                }
                UserIntent::DismissBulletinSlip { conversation_key } => { self.ephemeral.bulletin_board.dismiss(&conversation_key); }
                UserIntent::ClearVisitedBulletins => { self.ephemeral.bulletin_board.clear_visited(); }
                UserIntent::ClearAllBulletins => { self.ephemeral.bulletin_board.clear_all(); }
                UserIntent::SetBulletinOverflowExpanded { expanded } => { self.ephemeral.bulletin_board.overflow_expanded = expanded; }
                UserIntent::SetNotchTrayExpanded { expanded } => { self.ephemeral.bulletin_board.notch_expanded = expanded; }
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
        let playback_phase = self.playback_phase();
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
