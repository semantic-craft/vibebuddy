use super::CoreState;
use crate::bulletin::BulletinBoard;
use crate::settings::{set_platform_enabled, DeliveryEdit};
use sonori_contract::{
    is_canonical_platform, BroadcastMode, BroadcastStyle, DomainEffect, GenerationId, QuietMode,
    ReportPlaybackState, SpeakerIdentity, UserIntent,
};

impl CoreState {
    fn set_paused(&mut self, paused: bool, effects: &mut Vec<DomainEffect>) {
        if self.ephemeral.is_paused == paused {
            return;
        }
        self.ephemeral.is_paused = paused;
        if paused {
            for id in &self.ephemeral.queued_report_ids {
                if self.ephemeral.report_states.get(id) == Some(&ReportPlaybackState::Playing) {
                    self.ephemeral
                        .report_states
                        .insert(id.clone(), ReportPlaybackState::Queued);
                }
            }
            effects.push(DomainEffect::StopPlayback);
        } else {
            self.drain_queued_on_resume(effects);
        }
    }

    fn drain_queued_on_resume(&mut self, effects: &mut Vec<DomainEffect>) {
        let mode = self.settings.bulletin.mode;
        if !mode.speaks_audio() {
            return;
        }
        let queued_ids = self.ephemeral.queued_report_ids.clone();
        for report_id in queued_ids {
            let Some(event) = self
                .ephemeral
                .reports
                .iter()
                .rev()
                .find(|r| r.report_id == report_id)
                .cloned()
            else {
                continue;
            };
            self.ephemeral.generation += 1;
            let gen = GenerationId(self.ephemeral.generation);
            let resolved_speaker = self.resolve_speaker(&event.agent);
            if mode == BroadcastMode::Voice {
                effects.push(DomainEffect::SynthesizeAndSpeak {
                    report_id: event.report_id,
                    speaker: resolved_speaker,
                    text: event.body_text,
                    task_context: event.task_context,
                    generation: gen,
                    prepared_status: event.prepared_status,
                });
            } else {
                let conversation_key = BulletinBoard::effective_locator(&event).conversation_key;
                effects.push(self.build_editorial_effect(
                    &event,
                    resolved_speaker,
                    conversation_key,
                    gen,
                    true,
                ));
            }
        }
    }

    fn retry_report(&mut self, report_id: &str, effects: &mut Vec<DomainEffect>) {
        let Some(event) = self
            .ephemeral
            .reports
            .iter()
            .rev()
            .find(|r| r.report_id == report_id)
            .cloned()
        else {
            return;
        };
        if self
            .ephemeral
            .last_failure
            .as_ref()
            .is_some_and(|(id, _)| id == report_id)
        {
            self.ephemeral.last_failure = None;
        }
        let mode = self.settings.bulletin.mode;
        self.ephemeral.generation += 1;
        let gen = GenerationId(self.ephemeral.generation);
        let resolved_speaker = self.resolve_speaker(&event.agent);

        if mode.speaks_audio() {
            self.ephemeral
                .queued_report_ids
                .retain(|id| id != report_id);
            self.ephemeral
                .queued_report_ids
                .push(event.report_id.clone());
            self.ephemeral
                .report_states
                .insert(event.report_id.clone(), ReportPlaybackState::Queued);
            if !self.ephemeral.is_paused {
                if mode == BroadcastMode::Voice {
                    effects.push(DomainEffect::SynthesizeAndSpeak {
                        report_id: event.report_id,
                        speaker: resolved_speaker,
                        text: event.body_text,
                        task_context: event.task_context,
                        generation: gen,
                        prepared_status: event.prepared_status,
                    });
                } else {
                    let conversation_key =
                        BulletinBoard::effective_locator(&event).conversation_key;
                    effects.push(self.build_editorial_effect(
                        &event,
                        resolved_speaker,
                        conversation_key,
                        gen,
                        true,
                    ));
                }
            }
        } else if !event.is_opening {
            let conversation_key = BulletinBoard::effective_locator(&event).conversation_key;
            effects.push(self.build_editorial_effect(
                &event,
                resolved_speaker,
                conversation_key,
                gen,
                false,
            ));
        }
    }

    fn edit_delivery(
        &mut self,
        speaker: SpeakerIdentity,
        edit: DeliveryEdit,
        effects: &mut Vec<DomainEffect>,
    ) {
        if self.settings.edit_delivery(speaker, edit) {
            effects.push(DomainEffect::PersistSettingsOnly);
        }
    }

    pub(crate) fn apply_user_intent(
        &mut self,
        intent: UserIntent,
        now_secs: i64,
        effects: &mut Vec<DomainEffect>,
    ) {
        match intent {
            UserIntent::SetPlatformEnabled {
                platform_id,
                enabled,
            } => {
                set_platform_enabled(&platform_id, enabled, &mut self.settings.preferences);
                effects.push(DomainEffect::PersistSettingsOnly);
            }
            UserIntent::SetPaused { paused } => {
                self.set_paused(paused, effects);
            }
            UserIntent::TogglePause => {
                self.set_paused(!self.ephemeral.is_paused, effects);
            }
            UserIntent::SkipPlayback => {
                if let Some(id) = self.current_skippable_report_id() {
                    self.ephemeral
                        .queued_report_ids
                        .retain(|queued_id| queued_id != &id);
                    if self
                        .ephemeral
                        .last_failure
                        .as_ref()
                        .is_some_and(|(failed_id, _)| failed_id == &id)
                    {
                        self.ephemeral.last_failure = None;
                    }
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
                    self.ephemeral.last_failure = None;
                    effects.push(DomainEffect::StopPlayback);
                    QuietMode::Manual
                } else {
                    QuietMode::Off
                };
            }
            UserIntent::RetryReport { report_id } => {
                self.retry_report(&report_id, effects);
            }
            UserIntent::OpenWindow { .. }
            | UserIntent::CloseWindow { .. }
            | UserIntent::SelectSettingsTab { .. }
            | UserIntent::PreviewAnnouncementSample
            | UserIntent::PreviewSpeaker { .. }
            | UserIntent::TriggerVoiceProviderAction { .. }
            | UserIntent::PreviewPersona { .. }
            | UserIntent::CheckForUpdates
            | UserIntent::DownloadUpdate
            | UserIntent::InstallUpdateAndRelaunch
            | UserIntent::DismissUpdateError
            | UserIntent::SendTestMobileBroadcast => {}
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
            UserIntent::SetGlobalPersona { persona_id } => {
                self.settings.playback.global_persona_id =
                    BroadcastStyle::normalize_global_slug(persona_id.as_deref());
                effects.push(DomainEffect::PersistSettingsOnly);
            }
            UserIntent::SetSpeakerPersona { speaker, persona_id } => {
                self.edit_delivery(speaker, DeliveryEdit::Persona(persona_id), effects);
            }
            UserIntent::InstallPlatformHook { .. } | UserIntent::UninstallPlatformHook { .. } => {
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
                self.edit_delivery(speaker, DeliveryEdit::Rate(rate_milli), effects);
            }
            UserIntent::SetSpeakerVolume { speaker, volume_milli } => {
                self.edit_delivery(speaker, DeliveryEdit::Volume(volume_milli), effects);
            }
            UserIntent::SetSpeakerMuted { speaker, muted } => {
                self.edit_delivery(speaker, DeliveryEdit::Muted(muted), effects);
            }
            UserIntent::SetCustomDeliveryCue { speaker, cue } => {
                self.edit_delivery(speaker, DeliveryEdit::Cue(cue), effects);
            }
            UserIntent::SelectReadingShape { speaker, shape } => {
                self.edit_delivery(speaker, DeliveryEdit::Shape(shape), effects);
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
                if self.settings.set_voice(speaker, &voice_id) {
                    effects.push(DomainEffect::PersistSettingsOnly);
                }
            }
            UserIntent::FollowPlatformVoice { speaker } => {
                self.settings.follow_platform_voice(&speaker);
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
                    self.ephemeral.last_failure = None;
                    effects.push(DomainEffect::StopPlayback);
                }
                effects.push(DomainEffect::PersistSettingsOnly);
            }
            UserIntent::SetBulletinSurface { surface } => {
                self.settings.bulletin.surface = surface;
                effects.push(DomainEffect::PersistSettingsOnly);
            }
            UserIntent::SetBulletinCapacity { capacity } => {
                self.settings.bulletin.capacity = capacity;
                effects.push(DomainEffect::PersistSettingsOnly);
            }
            UserIntent::SetBulletinAnchor { anchor } => {
                self.settings.bulletin.anchor = anchor.sanitized();
                effects.push(DomainEffect::PersistSettingsOnly);
            }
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
            UserIntent::DismissBulletinSlip { conversation_key } => {
                self.ephemeral.bulletin_board.dismiss(&conversation_key);
            }
            UserIntent::ClearVisitedBulletins => {
                self.ephemeral.bulletin_board.clear_visited();
            }
            UserIntent::ClearAllBulletins => {
                self.ephemeral.bulletin_board.clear_all();
            }
            UserIntent::SetBulletinOverflowExpanded { expanded } => {
                self.ephemeral.bulletin_board.overflow_expanded = expanded;
            }
            UserIntent::SetNotchTrayExpanded { expanded } => {
                self.ephemeral.bulletin_board.notch_expanded = expanded;
            }
        }
    }
}
