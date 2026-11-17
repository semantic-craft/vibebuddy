mod intent;

use crate::bulletin::BulletinBoard;
use crate::settings::{
    is_platform_enabled, platform_awaits_opt_in, DomainSettings,
};
use crate::speaker::{dropped_report_ids, RetainedReport};
use sonori_contract::{
    canonical_platforms_slice, is_canonical_platform, AppStoreSnapshot, BroadcastMode,
    ConversationKey, CoreReducer, DomainCommand, DomainEffect, EditorialRequest, GenerationId,
    IngestEvent, PlatformLink, PlatformSnapshotEntry, PlaybackPhase, PlaybackTransition,
    QuietMode, ReportPlaybackState, RetentionLimits, SpeakerIdentity, SpeakerProfile,
    SpeakerSnapshotEntry, ViewModelSnapshot, VoiceResolution,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) const MAX_SEEN_REPORT_IDS: usize = 4096;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EphemeralInbox {
    pub reports: Vec<IngestEvent>,
    pub report_states: BTreeMap<String, ReportPlaybackState>,
    pub queued_report_ids: Vec<String>,
    pub seen_report_ids: BTreeSet<String>,
    pub seen_report_order: VecDeque<String>,
    pub bulletin_board: BulletinBoard,
    pub is_paused: bool,
    pub quiet_mode: QuietMode,
    pub local_utc_offset_secs: i32,
    pub generation: u64,
    pub last_failure: Option<(String, String)>,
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
        } else if let Some(queued_id) = self.ephemeral.queued_report_ids.iter().find(|id| {
            self.ephemeral.report_states.get(*id) == Some(&ReportPlaybackState::Queued)
        }) {
            PlaybackPhase::Preparing {
                report_id: queued_id.clone(),
                generation: GenerationId(self.ephemeral.generation),
            }
        } else if let Some((ref report_id, ref reason_code)) = self.ephemeral.last_failure {
            PlaybackPhase::Failed {
                report_id: report_id.clone(),
                reason_code: reason_code.clone(),
            }
        } else {
            PlaybackPhase::Idle
        }
    }

    pub fn platform_snapshots(&self, system_default_voice: &str) -> Vec<PlatformSnapshotEntry> {
        canonical_platforms_slice()
            .iter()
            .map(|p| {
                let enabled = is_platform_enabled(p, &self.settings.preferences);
                let awaits_opt_in = platform_awaits_opt_in(p, &self.settings.preferences);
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
                    id: p.id.clone(),
                    name: p.name.clone(),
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

    pub(crate) fn ensure_speaker_provisioned(&mut self, agent: &SpeakerIdentity) {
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

    pub(crate) fn trim_retention(&mut self, now_secs: i64) {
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
        self.bound_seen_report_ids(MAX_SEEN_REPORT_IDS);
    }

    pub(crate) fn bound_seen_report_ids(&mut self, max_seen: usize) {
        if self.ephemeral.seen_report_ids.len() <= max_seen {
            return;
        }
        let retained: BTreeSet<&str> = self
            .ephemeral
            .reports
            .iter()
            .map(|r| r.report_id.as_str())
            .chain(self.ephemeral.queued_report_ids.iter().map(String::as_str))
            .collect();
        let mut deferred = VecDeque::new();
        while self.ephemeral.seen_report_ids.len() > max_seen {
            let Some(oldest) = self.ephemeral.seen_report_order.pop_front() else {
                break;
            };
            if retained.contains(oldest.as_str()) {
                deferred.push_back(oldest);
            } else {
                self.ephemeral.seen_report_ids.remove(&oldest);
            }
        }
        while let Some(id) = deferred.pop_back() {
            self.ephemeral.seen_report_order.push_front(id);
        }
    }

    pub(crate) fn build_editorial_effect(
        &self,
        event: &IngestEvent,
        resolved_speaker: SpeakerIdentity,
        conversation_key: ConversationKey,
        generation: GenerationId,
        speak_audio: bool,
    ) -> DomainEffect {
        let delivery = self.settings.resolve_delivery(&event.agent);
        DomainEffect::PrepareEditorial(Box::new(EditorialRequest {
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
            generation,
            refine_bulletin: !event.is_opening && !event.prepared_status,
            speak_audio,
            prepared_status: event.prepared_status,
        }))
    }

    fn apply_ingest(&mut self, event: IngestEvent, now_secs: i64, effects: &mut Vec<DomainEffect>) {
        let enabled = canonical_platforms_slice()
            .iter()
            .find(|p| p.id == event.agent.source)
            .is_some_and(|p| is_platform_enabled(p, &self.settings.preferences));
        if !enabled || self.is_duplicate_event(&event) {
            return;
        }

        if self
            .ephemeral
            .seen_report_ids
            .insert(event.report_id.clone())
        {
            self.ephemeral
                .seen_report_order
                .push_back(event.report_id.clone());
        }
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
            }
        }

        self.ephemeral.generation += 1;
        let gen = GenerationId(self.ephemeral.generation);
        let resolved_speaker = self.resolve_speaker(&event.agent);
        let mode = self.settings.bulletin.mode;
        let speak_audio =
            mode.speaks_audio() && self.is_automatic_speech_allowed(&event.agent, now_secs);

        if speak_audio {
            self.ephemeral.last_failure = None;
            self.ephemeral.queued_report_ids.push(event.report_id.clone());
            self.ephemeral
                .report_states
                .insert(event.report_id.clone(), ReportPlaybackState::Queued);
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
                effects.push(self.build_editorial_effect(
                    &event,
                    resolved_speaker,
                    conversation_key,
                    gen,
                    speak_audio,
                ));
            }
        } else if !speak_audio && admitted_locator.is_some() {
            // SilentBulletin (or muted/manual-off speech with bulletin) still refines the slip while paused.
            let conversation_key = admitted_locator
                .map(|l| l.conversation_key)
                .unwrap_or_else(|| BulletinBoard::effective_locator(&event).conversation_key);
            effects.push(self.build_editorial_effect(
                &event,
                resolved_speaker,
                conversation_key,
                gen,
                false,
            ));
        }

        self.ephemeral.reports.push(event);
        self.trim_retention(now_secs);
    }

    fn apply_playback(&mut self, transition: PlaybackTransition) {
        match transition {
            PlaybackTransition::Started { report_id, .. } => {
                self.ephemeral.last_failure = None;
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
                if self
                    .ephemeral
                    .last_failure
                    .as_ref()
                    .is_some_and(|(id, _)| id == &report_id)
                {
                    self.ephemeral.last_failure = None;
                }
                self.ephemeral
                    .queued_report_ids
                    .retain(|id| id != &report_id);
            }
            PlaybackTransition::Failed {
                report_id,
                reason_code,
                ..
            } => {
                if self.ephemeral.report_states.get(&report_id)
                    != Some(&ReportPlaybackState::Skipped)
                {
                    self.ephemeral
                        .report_states
                        .insert(report_id.clone(), ReportPlaybackState::Failed);
                    self.ephemeral.last_failure = Some((report_id.clone(), reason_code));
                }
                self.ephemeral
                    .queued_report_ids
                    .retain(|id| id != &report_id);
            }
        }
    }
}

impl CoreReducer for CoreState {
    fn apply(&mut self, cmd: DomainCommand, now_secs: i64) -> Vec<DomainEffect> {
        let mut effects = Vec::new();
        match cmd {
            DomainCommand::Ingest(event) => {
                self.apply_ingest(*event, now_secs, &mut effects);
            }
            DomainCommand::Playback(transition) => {
                self.apply_playback(transition);
            }
            DomainCommand::BulletinRefined {
                conversation_key,
                report_id,
                generation,
                content,
            } => {
                self.ephemeral
                    .bulletin_board
                    .apply_refinement(&conversation_key, &report_id, generation, *content);
            }
            DomainCommand::SessionFocusFinished {
                conversation_key,
                failure,
            } => {
                self.ephemeral
                    .bulletin_board
                    .record_jump_failure(&conversation_key, failure);
            }
            DomainCommand::Intent(intent) => {
                self.apply_user_intent(intent, now_secs, &mut effects);
            }
            DomainCommand::TickRetention { now_secs } => {
                self.trim_retention(now_secs);
            }
        }
        effects
    }

    fn snapshot(&self) -> ViewModelSnapshot {
        let enabled_platforms = canonical_platforms_slice()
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
