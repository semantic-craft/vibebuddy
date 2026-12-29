use super::{DrainedEventFlags, LiveHostSession};
use crate::runtime::{MobileBroadcastSignal, RuntimeEvent};
use crate::source_watchers::SourceRunState;
use sonori_audio::base64_encode;
use sonori_contract::{
    canonical_platforms_slice, persona_display_title, CoreReducer, DomainCommand,
    MobileBroadcastEvent, PlaybackTransition, ProviderConnectionState, ReportPlaybackState,
    MOBILE_BROADCAST_MAX_RAW_AUDIO_BYTES, MOBILE_BROADCAST_SCHEMA_VERSION,
};
use sonori_domain::{is_platform_id_enabled, project_title_for_speaker, BulletinBoard};
use std::time::{SystemTime, UNIX_EPOCH};

impl LiveHostSession {
    fn apply_ingest_batch(&mut self, events: Vec<sonori_contract::IngestEvent>, now_secs: i64) {
        for ingest in events {
            if ingest.is_opening {
                continue;
            }
            let effects = self.core.apply(DomainCommand::ingest(ingest), now_secs);
            self.apply_domain_effects(effects);
        }
    }

    pub fn drain_runtime_events(&mut self) -> bool {
        self.drain_runtime_events_summary().any
    }

    pub fn drain_runtime_events_summary(&mut self) -> DrainedEventFlags {
        let events = self.runtime.drain_events();
        if events.is_empty() {
            return DrainedEventFlags::default();
        }
        let mut flags = DrainedEventFlags {
            any: true,
            ..DrainedEventFlags::default()
        };
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        for ev in events {
            self.apply_runtime_event_with_flags(ev, now_secs, &mut flags);
        }
        flags
    }

    pub fn apply_runtime_event(&mut self, ev: RuntimeEvent, now_secs: i64) {
        let mut unused = DrainedEventFlags::default();
        self.apply_runtime_event_with_flags(ev, now_secs, &mut unused);
    }

    fn maybe_show_capsule_for_started(&mut self, tr: &PlaybackTransition) {
        if let PlaybackTransition::Started {
            report_id,
            generation,
        } = tr
        {
            if generation.0 != self.core.ephemeral.generation
                || self.core.report_state(report_id) != Some(ReportPlaybackState::Playing)
            {
                return;
            }
            if let Some(rep) = self
                .core
                .ephemeral
                .reports
                .iter()
                .rev()
                .find(|r| &r.report_id == report_id)
                .cloned()
            {
                self.show_capsule_for_report(report_id, &rep.agent, &rep.body_text, *generation);
            }
        }
    }

    fn record_mobile_broadcast_signal(&mut self, sig: MobileBroadcastSignal, now_secs: i64) {
        let report = self
            .core
            .ephemeral
            .reports
            .iter()
            .rev()
            .find(|r| r.report_id == sig.report_id);
        let effective_speaker = report.map(|r| &r.agent).unwrap_or(&sig.speaker);
        let platform = effective_speaker.source.clone();
        let platform_name = canonical_platforms_slice()
            .iter()
            .find(|p| p.id == platform)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| platform.clone());

        let slip = self
            .core
            .ephemeral
            .bulletin_board
            .entries
            .iter()
            .find(|s| s.report_id == sig.report_id);

        let speaker_label = slip
            .map(|s| s.project_title.clone())
            .unwrap_or_else(|| project_title_for_speaker(effective_speaker));

        let fallback_content = if slip.is_none() {
            let raw_body = report
                .map(|r| r.body_text.as_str())
                .unwrap_or(sig.spoken_text.as_str());
            let task_ctx = report.and_then(|r| r.task_context.as_deref());
            Some(BulletinBoard::instant_content(
                &speaker_label,
                raw_body,
                task_ctx,
            ))
        } else {
            None
        };
        let content = slip
            .map(|s| &s.content)
            .or(fallback_content.as_ref())
            .expect("content present");

        let persona_id = self.core.settings.resolve_persona_id(effective_speaker);
        let style_title = persona_display_title(persona_id.as_deref()).to_string();
        let created_at_secs = report
            .map(|r| r.occurred_at_secs)
            .filter(|&ts| ts > 0)
            .unwrap_or(now_secs);
        let spoken_script = if sig.spoken_text.trim().is_empty() {
            content
                .spoken
                .clone()
                .unwrap_or_else(|| content.lead.clone())
        } else {
            sig.spoken_text
        };
        let audio_raw_base64 = sig
            .audio_raw
            .filter(|bytes| {
                !bytes.is_empty() && bytes.len() <= MOBILE_BROADCAST_MAX_RAW_AUDIO_BYTES
            })
            .map(|bytes| base64_encode(&bytes));

        self.enqueue_mobile_broadcast(MobileBroadcastEvent {
            schema_version: MOBILE_BROADCAST_SCHEMA_VERSION,
            id: sig.report_id,
            created_at_secs,
            platform,
            platform_name,
            speaker_label,
            headline: content.headline.clone(),
            lead: content.lead.clone(),
            highlights: content.highlights.clone(),
            spoken_script,
            style_title,
            needs_attention: sig.needs_attention,
            audio_raw_base64,
        });
    }

    fn apply_runtime_event_with_flags(
        &mut self,
        ev: RuntimeEvent,
        now_secs: i64,
        flags: &mut DrainedEventFlags,
    ) {
        match ev {
            RuntimeEvent::HookIngest(ingest_events) => {
                flags.report_or_playback = true;
                for e in &ingest_events {
                    if !e.is_opening {
                        flags.ingested_speakers.push(e.agent.clone());
                    }
                }
                self.apply_ingest_batch(ingest_events, now_secs);
            }
            RuntimeEvent::SourceStatusUpdated {
                platform_id,
                epoch,
                state,
            } => {
                if epoch != self.runtime.source_epoch(&platform_id) {
                    return;
                }
                flags.source_status = true;
                let state = if is_platform_id_enabled(&platform_id, &self.core.settings.preferences)
                {
                    state
                } else {
                    SourceRunState::Disabled
                };
                match &state {
                    SourceRunState::MissingSource { detail }
                    | SourceRunState::Disconnected { detail }
                    | SourceRunState::Failed { detail } => {
                        self.source_errors
                            .insert(platform_id.clone(), detail.clone());
                    }
                    _ => {
                        self.source_errors.remove(&platform_id);
                    }
                }
                self.source_states.insert(platform_id, state);
                self.sync_last_error();
            }
            RuntimeEvent::SourceIngest {
                platform_id,
                epoch,
                events,
            } => {
                if epoch == self.runtime.source_epoch(&platform_id)
                    && is_platform_id_enabled(&platform_id, &self.core.settings.preferences)
                {
                    flags.report_or_playback = true;
                    for e in &events {
                        if !e.is_opening {
                            flags.ingested_speakers.push(e.agent.clone());
                        }
                    }
                    self.apply_ingest_batch(events, now_secs);
                }
            }
            RuntimeEvent::HookBindFailed { port, error } => {
                flags.settings_only = true;
                self.hook_bind_error = Some(format!(
                    "本机 Hook 端口 127.0.0.1:{port} 绑定失败: {error}"
                ));
                self.sync_last_error();
            }
            RuntimeEvent::CredentialStatusUpdated {
                provider,
                state,
                error,
            } => {
                flags.credentials = true;
                let next_state = match (&error, state, self.provider_states.get(&provider)) {
                    (
                        None,
                        ProviderConnectionState::Verified { env_managed },
                        Some(ProviderConnectionState::IsolatedReady { .. }),
                    ) => ProviderConnectionState::IsolatedReady { env_managed },
                    (
                        None,
                        ProviderConnectionState::Verified { env_managed },
                        Some(ProviderConnectionState::TestFailed { reason, .. }),
                    ) => ProviderConnectionState::TestFailed {
                        reason: *reason,
                        env_managed,
                    },
                    (_, incoming, _) => incoming,
                };
                self.provider_states.insert(provider, next_state);
                if let Some(err) = error {
                    self.credential_errors.insert(provider, err);
                } else {
                    self.credential_errors.remove(&provider);
                }
                self.sync_last_error();
            }
            RuntimeEvent::ProviderAuditionFinished { provider, error } => {
                flags.credentials = true;
                let env_managed = self
                    .provider_states
                    .get(&provider)
                    .is_some_and(ProviderConnectionState::is_environment_managed);
                let state = if let Some(reason) = error {
                    ProviderConnectionState::TestFailed {
                        reason,
                        env_managed,
                    }
                } else if self.runtime.is_isolated() {
                    ProviderConnectionState::IsolatedReady { env_managed }
                } else {
                    ProviderConnectionState::Verified { env_managed }
                };
                self.provider_states.insert(provider, state);
            }
            RuntimeEvent::BulletinRefined {
                conversation_key,
                report_id,
                generation,
                content,
            } => {
                flags.bulletin = true;
                let effects = self.core.apply(
                    DomainCommand::BulletinRefined {
                        conversation_key,
                        report_id,
                        generation,
                        content,
                    },
                    now_secs,
                );
                self.apply_domain_effects(effects);
            }
            RuntimeEvent::SessionFocusFinished {
                conversation_key,
                failure,
            } => {
                flags.bulletin = true;
                let effects = self.core.apply(
                    DomainCommand::SessionFocusFinished {
                        conversation_key,
                        failure,
                    },
                    now_secs,
                );
                self.apply_domain_effects(effects);
            }
            RuntimeEvent::PlaybackTransition(tr) => {
                flags.report_or_playback = true;
                let effects = self.core.apply(DomainCommand::Playback(tr.clone()), now_secs);
                self.maybe_show_capsule_for_started(&tr);
                self.apply_domain_effects(effects);
            }
            RuntimeEvent::MobileBroadcastReady(sig) => {
                flags.mobile_broadcasts = true;
                self.record_mobile_broadcast_signal(*sig, now_secs);
            }
            RuntimeEvent::UpdateStateChanged(state) => {
                flags.update_state = true;
                self.update_state = *state;
            }
            RuntimeEvent::UpdateRelaunchReady => {
                flags.relaunch_ready = true;
                self.relaunch_requested = true;
            }
            RuntimeEvent::SettingsPersisted { error } => {
                let prev_err = self.last_error.clone();
                self.set_persistence_error(error);
                if self.last_error != prev_err {
                    flags.settings_only = true;
                }
            }
            RuntimeEvent::SpeakerPathsProbed => {
                flags.speaker_paths_probed = true;
            }
        }
    }
}
