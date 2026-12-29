use super::{LiveHostSession, EMBEDDED_HOOK_SCRIPT};
use crate::editorial::{AuditionVoicePayload, SynthesizeAndPlayPayload, VoiceDispatchTarget};
use crate::runtime::RuntimeCommand;
use crate::source_watchers::SourceRunState;
use crate::voice_locale::resolve_voice_language;
use sonori_audio::{format_news_broadcast, resolve_project_name, spoken_failure_notice};
use sonori_contract::{
    BroadcastMode, CoreReducer, DomainCommand, DomainEffect, GenerationId, HostTransition,
    MobileBroadcastEvent, ProviderAction, QuietMode, SpeakerIdentity, UserIntent,
    MOBILE_BROADCAST_SCHEMA_VERSION,
};
use sonori_ingest::{HookInstaller, PlatformId};
use std::time::{SystemTime, UNIX_EPOCH};

impl LiveHostSession {
    pub fn audition_command_for_speaker(
        &self,
        speaker: &SpeakerIdentity,
        text: String,
    ) -> RuntimeCommand {
        let config = self.core.settings.resolve_delivery(speaker);
        let persona_id = self.core.settings.resolve_persona_id(speaker);
        let combined_cue = sonori_contract::compose_style_custom_hint(
            &self.core.settings.bulletin.style_prompt,
            &config.custom_delivery_cue,
        );
        let instructions =
            sonori_contract::resolve_voice_style_instructions(persona_id.as_deref(), &combined_cue);
        let (provider, voice_id) = self.resolve_speaker_voice(speaker);
        RuntimeCommand::AuditionVoice(Box::new(AuditionVoicePayload {
            speaker: speaker.clone(),
            provider,
            voice_id,
            instructions,
            text,
            rate: config.rate_milli as f32 / 1000.0,
            volume: config.volume_milli as f32 / 1000.0,
        }))
    }

    pub fn preview_persona_command(&self, persona_id: &str) -> RuntimeCommand {
        let speaker = SpeakerIdentity::platform_speaker("codex");
        let style = sonori_contract::BroadcastStyle::from_persisted_opt(Some(persona_id));
        let config = self.core.settings.resolve_delivery(&speaker);
        let (provider, voice_id) = self.resolve_speaker_voice(&speaker);
        let instructions = sonori_contract::resolve_voice_style_instructions(
            Some(style.slug()),
            &self.core.settings.bulletin.style_prompt,
        );
        RuntimeCommand::AuditionVoice(Box::new(AuditionVoicePayload {
            speaker,
            provider,
            voice_id,
            instructions,
            text: style.preview_sample().to_string(),
            rate: config.rate_milli as f32 / 1000.0,
            volume: config.volume_milli as f32 / 1000.0,
        }))
    }

    pub fn audition_speaker(&self, speaker: &SpeakerIdentity, text: String) {
        self.runtime
            .dispatch(self.audition_command_for_speaker(speaker, text));
    }

    fn voice_dispatch_target(&self, speaker: &SpeakerIdentity) -> Option<VoiceDispatchTarget> {
        let config = self.core.settings.resolve_delivery(speaker);
        if config.muted {
            return None;
        }
        let persona_id = self.core.settings.resolve_persona_id(speaker);
        let combined_cue = sonori_contract::compose_style_custom_hint(
            &self.core.settings.bulletin.style_prompt,
            &config.custom_delivery_cue,
        );
        let instructions =
            sonori_contract::resolve_voice_style_instructions(persona_id.as_deref(), &combined_cue);
        let (provider, voice_id) = self.resolve_speaker_voice(speaker);
        Some(VoiceDispatchTarget {
            provider,
            voice_id,
            instructions,
            rate: config.rate_milli as f32 / 1000.0,
            volume: config.volume_milli as f32 / 1000.0,
        })
    }

    pub(crate) fn show_capsule_for_report(
        &mut self,
        report_id: &str,
        speaker: &SpeakerIdentity,
        text: &str,
        generation: GenerationId,
    ) {
        if !self.core.settings.playback.show_top_capsule
            || self.core.settings.bulletin.mode == BroadcastMode::SilentBulletin
            || self.core.ephemeral.is_paused
            || !matches!(self.core.ephemeral.quiet_mode, QuietMode::Off)
        {
            return;
        }
        // Playback can start after a newer report was shown or dismissed.
        // Keep its dismissal token valid even when the older audio starts.
        if self
            .last_capsule_shown
            .as_ref()
            .is_some_and(|(_, last)| generation <= *last)
        {
            return;
        }
        let project_name = resolve_project_name(speaker);
        self.machine.step(HostTransition::ShowCapsule {
            text: format_news_broadcast(&project_name, text),
            speaker_title: project_name,
        });
        self.last_capsule_shown = Some((report_id.to_string(), generation));
    }

    pub(crate) fn runtime_command_for_effect(
        &self,
        effect: &DomainEffect,
    ) -> Option<RuntimeCommand> {
        match effect {
            DomainEffect::SynthesizeAndSpeak {
                report_id,
                speaker,
                text,
                task_context,
                generation,
                prepared_status,
            } => {
                let effective_agent = self
                    .core
                    .ephemeral
                    .reports
                    .iter()
                    .rev()
                    .find(|r| r.report_id == *report_id)
                    .map(|r| &r.agent)
                    .unwrap_or(speaker);
                let target = self.voice_dispatch_target(effective_agent)?;
                let delivery = self.core.settings.resolve_delivery(effective_agent);
                Some(RuntimeCommand::SynthesizeAndPlay(Box::new(
                    SynthesizeAndPlayPayload {
                        report_id: report_id.clone(),
                        speaker: speaker.clone(),
                        provider: target.provider,
                        voice_id: target.voice_id,
                        instructions: target.instructions,
                        text: text.clone(),
                        task_context: task_context.clone(),
                        persona_id: self.core.settings.resolve_persona_id(effective_agent),
                        style_prompt: self.core.settings.bulletin.style_prompt.clone(),
                        custom_delivery_cue: delivery.custom_delivery_cue,
                        rate: target.rate,
                        volume: target.volume,
                        generation: *generation,
                        summary_provider: self.core.settings.summary_provider(),
                        summary_form: self.core.settings.reading_shape(effective_agent),
                        prepared_status: *prepared_status,
                    },
                )))
            }
            DomainEffect::SpeakFailureNotice {
                report_id,
                speaker,
                reason,
            } => {
                let report = self
                    .core
                    .ephemeral
                    .reports
                    .iter()
                    .rev()
                    .find(|r| r.report_id == *report_id);
                let effective_agent = report.map(|r| &r.agent).unwrap_or(speaker);
                let is_opening = report.is_some_and(|r| r.is_opening);
                let target = self.voice_dispatch_target(effective_agent)?;
                let project_name = resolve_project_name(effective_agent);
                let voice_locale =
                    resolve_voice_language(target.provider, &target.voice_id).unwrap_or("zh-CN");
                let notice_text =
                    spoken_failure_notice(*reason, &project_name, Some(voice_locale), is_opening)?;
                Some(RuntimeCommand::SynthesizeAndPlay(Box::new(
                    SynthesizeAndPlayPayload {
                        report_id: report_id.clone(),
                        speaker: speaker.clone(),
                        provider: target.provider,
                        voice_id: target.voice_id,
                        instructions: None,
                        text: notice_text,
                        task_context: None,
                        persona_id: None,
                        style_prompt: String::new(),
                        custom_delivery_cue: String::new(),
                        rate: target.rate,
                        volume: target.volume,
                        generation: GenerationId(self.core.ephemeral.generation),
                        summary_provider: self.core.settings.summary_provider(),
                        summary_form: self.core.settings.reading_shape(effective_agent),
                        prepared_status: true,
                    },
                )))
            }
            DomainEffect::PrepareEditorial(request) => {
                let effective_agent = self
                    .core
                    .ephemeral
                    .reports
                    .iter()
                    .rev()
                    .find(|r| r.report_id == request.report_id)
                    .map(|r| &r.agent)
                    .unwrap_or(&request.speaker);
                let voice_target = request
                    .speak_audio
                    .then(|| self.voice_dispatch_target(effective_agent))
                    .flatten();
                let mut request = request.clone();
                request.speak_audio = voice_target.is_some();
                Some(RuntimeCommand::RunEditorial {
                    summary_provider: self.core.settings.summary_provider(),
                    summary_form: self.core.settings.reading_shape(effective_agent),
                    request,
                    voice_target,
                })
            }
            DomainEffect::FocusSession {
                conversation_key,
                locator,
            } => Some(RuntimeCommand::FocusSession {
                conversation_key: conversation_key.clone(),
                locator: locator.clone(),
            }),
            DomainEffect::StopPlayback => Some(RuntimeCommand::StopPlayback),
            DomainEffect::PersistSettingsOnly => None,
        }
    }

    pub fn apply_domain_effects(&mut self, effects: Vec<DomainEffect>) {
        for effect in effects {
            if let Some(command) = self.runtime_command_for_effect(&effect) {
                self.runtime.dispatch(command);
                match &effect {
                    DomainEffect::SynthesizeAndSpeak {
                        report_id,
                        speaker,
                        text,
                        generation,
                        ..
                    } => {
                        self.show_capsule_for_report(report_id, speaker, text, *generation);
                    }
                    DomainEffect::PrepareEditorial(req) if req.speak_audio => {
                        self.show_capsule_for_report(
                            &req.report_id,
                            &req.speaker,
                            &req.raw_text,
                            req.generation,
                        );
                    }
                    DomainEffect::StopPlayback => {
                        // Retire even a generation whose capsule was disabled at enqueue time.
                        self.last_capsule_shown =
                            Some((String::new(), GenerationId(self.core.ephemeral.generation)));
                        self.machine.step(HostTransition::HideCapsule);
                    }
                    _ => {}
                }
            } else if matches!(effect, DomainEffect::PersistSettingsOnly) {
                if let Some(ref persister) = self.settings_persister {
                    persister.schedule(self.core.settings.clone());
                }
            }
        }
    }

    pub fn apply_user_intent(&mut self, intent: UserIntent) {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        match &intent {
            UserIntent::TriggerVoiceProviderAction {
                provider,
                action: ProviderAction::Test | ProviderAction::Retest,
            } => {
                self.runtime
                    .dispatch(RuntimeCommand::AuditionVoice(Box::new(
                        AuditionVoicePayload {
                            speaker: SpeakerIdentity::platform_speaker("codex"),
                            provider: Some(*provider),
                            voice_id: Self::default_voice_for_provider(*provider).to_string(),
                            instructions: None,
                            text: "你好，这是 VibeBuddy 服务商连接测试。".to_string(),
                            rate: 1.0,
                            volume: 1.0,
                        },
                    )));
            }
            UserIntent::TriggerVoiceProviderAction {
                provider,
                action: ProviderAction::RetryRead,
            } => {
                self.runtime
                    .dispatch(RuntimeCommand::RetryProviderCredential {
                        provider: *provider,
                    });
            }
            UserIntent::PreviewAnnouncementSample => {
                let speaker = SpeakerIdentity::platform_speaker("codex");
                let sample_text = sonori_contract::BroadcastStyle::from_persisted_opt(
                    self.core.settings.resolve_persona_id(&speaker).as_deref(),
                )
                .preview_sample()
                .to_string();
                self.audition_speaker(&speaker, sample_text);
            }
            UserIntent::PreviewSpeaker { speaker } => {
                let sample_text = sonori_contract::BroadcastStyle::from_persisted_opt(
                    self.core.settings.resolve_persona_id(speaker).as_deref(),
                )
                .preview_sample()
                .to_string();
                self.audition_speaker(speaker, sample_text);
            }
            UserIntent::PreviewPersona { persona_id } => {
                self.runtime
                    .dispatch(self.preview_persona_command(persona_id));
            }
            UserIntent::ToggleQuiet { enabled } => {
                self.machine
                    .step(HostTransition::SetManualDoNotDisturb { enabled: *enabled });
            }
            UserIntent::SetShowTopCapsule { enabled } => {
                if !*enabled {
                    self.machine.step(HostTransition::HideCapsule);
                }
            }
            UserIntent::SetShowMenuBar { show } => {
                self.machine
                    .step(HostTransition::SetShowMenuBar { show: *show });
            }
            UserIntent::InstallPlatformHook { platform_id } => {
                if let Some(pid) = PlatformId::from_slug(platform_id) {
                    if let Some(safe_home) = self.safe_hook_home_dir() {
                        let installer = HookInstaller::new(safe_home);
                        match installer.install(pid, EMBEDDED_HOOK_SCRIPT) {
                            Ok(()) => self.hook_install_error = None,
                            Err(err) => {
                                self.hook_install_error =
                                    Some(format!("安装 {platform_id} Hook 失败: {err:?}"));
                            }
                        }
                        self.sync_last_error();
                    }
                }
            }
            UserIntent::UninstallPlatformHook { platform_id } => {
                if let Some(pid) = PlatformId::from_slug(platform_id) {
                    if let Some(safe_home) = self.safe_hook_home_dir() {
                        let installer = HookInstaller::new(safe_home);
                        match installer.uninstall(pid) {
                            Ok(()) => self.hook_install_error = None,
                            Err(err) => {
                                self.hook_install_error =
                                    Some(format!("卸载 {platform_id} Hook 失败: {err:?}"));
                            }
                        }
                        self.sync_last_error();
                    }
                }
            }
            UserIntent::SkipPlayback => {
                if let Some(report_id) = self.core.current_skippable_report_id() {
                    // Keep the generation watermark for late Started events, even
                    // when hiding this report. A retry gets a new generation.
                    if self
                        .last_capsule_shown
                        .as_ref()
                        .is_some_and(|(id, _)| id == &report_id)
                    {
                        self.machine.step(HostTransition::HideCapsule);
                    }
                    self.runtime
                        .dispatch(RuntimeCommand::SkipReport { report_id });
                }
            }
            UserIntent::SetDecisionTriageEnabled { enabled } => {
                self.runtime
                    .dispatch(RuntimeCommand::SetDecisionTriageEnabled(*enabled));
            }
            UserIntent::OpenWindow { window } => {
                self.machine
                    .step(HostTransition::OpenWindow { window: *window });
            }
            UserIntent::CloseWindow { window } => {
                self.machine
                    .step(HostTransition::CloseWindow { window: *window });
            }
            UserIntent::SelectSettingsTab { tab } => {
                self.machine
                    .step(HostTransition::SelectSettingsTab { tab: *tab });
            }
            UserIntent::CheckForUpdates => {
                self.runtime.dispatch(RuntimeCommand::CheckForUpdates);
            }
            UserIntent::DownloadUpdate => {
                self.runtime.dispatch(RuntimeCommand::DownloadUpdate);
            }
            UserIntent::InstallUpdateAndRelaunch => {
                self.runtime
                    .dispatch(RuntimeCommand::InstallUpdateAndRelaunch);
            }
            UserIntent::SetAutoCheckUpdates { enabled } => {
                self.update_state.auto_check_enabled = *enabled;
                self.runtime
                    .dispatch(RuntimeCommand::SetAutoCheckUpdates(*enabled));
            }
            UserIntent::DismissUpdateError => {
                if matches!(
                    self.update_state.phase,
                    sonori_contract::UpdatePhase::Failed { .. }
                ) {
                    self.update_state.phase = sonori_contract::UpdatePhase::Idle;
                }
                self.runtime.dispatch(RuntimeCommand::DismissUpdateError);
            }
            UserIntent::SendTestMobileBroadcast => {
                self.mobile_test_counter = self.mobile_test_counter.saturating_add(1);
                let seq = self.mobile_test_counter;
                self.enqueue_mobile_broadcast(MobileBroadcastEvent {
                    schema_version: MOBILE_BROADCAST_SCHEMA_VERSION,
                    id: format!("test-broadcast-{now_secs}-{seq}"),
                    created_at_secs: now_secs,
                    platform: "codex".to_string(),
                    platform_name: "Codex".to_string(),
                    speaker_label: "VibeBuddy".to_string(),
                    headline: "Mac 端测试播报已就绪".to_string(),
                    lead: "这是一条来自 Mac 端 VibeBuddy 的 iCloud 测试播报，用于确认手机端实时接收。".to_string(),
                    highlights: vec![
                        "CloudKit 私有库通道已连通".to_string(),
                        "支持静音简报与云端语音同步".to_string(),
                    ],
                    spoken_script: "VibeBuddy 测试播报：Mac 端到 iPhone 的 iCloud 通道工作正常。".to_string(),
                    style_title: "标准".to_string(),
                    needs_attention: false,
                    audio_raw_base64: None,
                });
            }
            _ => {}
        }
        let toggle = match &intent {
            UserIntent::SetPlatformEnabled {
                platform_id,
                enabled,
            } => Some((platform_id.clone(), *enabled)),
            _ => None,
        };
        let effects = self.core.apply(DomainCommand::Intent(intent), now_secs);
        if let Some((platform_id, enabled)) = toggle {
            let changed = self
                .runtime
                .update_source_preferences(self.core.settings.preferences.clone())
                .contains(&platform_id);
            if !self.runtime.manages_source(&platform_id) {
                self.source_states.remove(&platform_id);
            } else if !enabled {
                self.source_states
                    .insert(platform_id.clone(), SourceRunState::Disabled);
            } else if changed {
                self.source_states
                    .insert(platform_id.clone(), SourceRunState::Starting);
            }
            if !self.runtime.manages_source(&platform_id) || !enabled || changed {
                self.source_errors.remove(&platform_id);
                self.sync_last_error();
            }
        }
        self.apply_domain_effects(effects);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{AsyncResidentRuntime, AsyncResidentRuntimeConfig};
    use sonori_contract::{FailureNoticeReason, PlaybackTransition, SpeakerProfile};
    use sonori_domain::CoreState;

    fn isolated_test_session() -> LiveHostSession {
        let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
            is_isolated: true,
            preview_mode: true,
            ..Default::default()
        });
        LiveHostSession::new(CoreState::default(), runtime, None)
    }

    const NOW: i64 = 1_700_049_600;

    fn enqueue(session: &mut LiveHostSession, id: &str) -> GenerationId {
        use crate::messages::RuntimeEvent;
        use sonori_contract::IngestEvent;

        let report = IngestEvent {
            report_id: id.into(),
            agent: SpeakerIdentity::platform_speaker("codex"),
            is_opening: false,
            body_text: format!("Report {id}"),
            task_context: None,
            locator: None,
            occurred_at_secs: NOW,
            received_at_secs: NOW,
            source_time_unknown: false,
            prepared_status: true,
        };
        session.apply_runtime_event(RuntimeEvent::HookIngest(vec![report]), NOW);
        GenerationId(session.core.ephemeral.generation)
    }

    fn started(id: &str, generation: GenerationId) -> crate::messages::RuntimeEvent {
        crate::messages::RuntimeEvent::PlaybackTransition(PlaybackTransition::Started {
            report_id: id.into(),
            generation,
        })
    }

    fn playback_session() -> LiveHostSession {
        let mut session = isolated_test_session();
        session.apply_user_intent(UserIntent::SetPlatformEnabled {
            platform_id: "codex".into(),
            enabled: true,
        });
        session
    }

    #[test]
    fn skip_preserves_newer_capsule_and_retry_gets_a_fresh_generation() {
        use sonori_contract::ReportPlaybackState;

        for dismiss in [true, false] {
            let mut session = playback_session();
            let a = enqueue(&mut session, "alpha");
            session.apply_runtime_event(started("alpha", a), NOW);
            let b = enqueue(&mut session, "bravo");
            let c = enqueue(&mut session, "charlie");
            assert_eq!(
                session.core.report_state("alpha"),
                Some(ReportPlaybackState::Playing)
            );
            assert_eq!(
                session.core.report_state("bravo"),
                Some(ReportPlaybackState::Queued)
            );
            assert_eq!(
                session.core.report_state("charlie"),
                Some(ReportPlaybackState::Queued)
            );
            let capsule = session.machine.capsule_snapshot();
            assert!(capsule.is_visible && capsule.text.contains("charlie"));
            if dismiss {
                assert!(session.machine.dismiss_capsule(Some(capsule.dismissal_generation)));
            }
            let latest = session.machine.capsule_snapshot();
            session.apply_user_intent(UserIntent::SkipPlayback);
            assert_eq!(
                session.core.report_state("alpha"),
                Some(ReportPlaybackState::Skipped)
            );
            assert_eq!(session.machine.capsule_snapshot(), latest);
            for start in [started("bravo", b), started("charlie", c)] {
                session.apply_runtime_event(start, NOW);
                assert_eq!(session.machine.capsule_snapshot(), latest);
            }
            session.apply_user_intent(UserIntent::RetryReport {
                report_id: "alpha".into(),
            });
            assert!(session.core.ephemeral.generation > c.0);
            assert!(session.machine.capsule_snapshot().is_visible);
            assert!(session.machine.capsule_snapshot().text.contains("alpha"));
        }
    }

    #[test]
    fn delayed_start_stays_hidden_during_and_after_silent_bulletin() {
        for delayed_while_silent in [true, false] {
            let mut session = playback_session();
            let generation = enqueue(&mut session, "alpha");
            assert!(session.machine.capsule_snapshot().is_visible);
            session.apply_user_intent(UserIntent::SetBroadcastMode {
                mode: BroadcastMode::SilentBulletin,
            });
            assert!(!session.machine.capsule_snapshot().is_visible);
            if delayed_while_silent {
                session.apply_runtime_event(started("alpha", generation), NOW);
                assert!(!session.machine.capsule_snapshot().is_visible);
            }
            session.apply_user_intent(UserIntent::SetBroadcastMode {
                mode: BroadcastMode::Voice,
            });
            session.apply_runtime_event(started("alpha", generation), NOW);
            assert!(!session.machine.capsule_snapshot().is_visible);
        }
    }

    #[test]
    fn delayed_start_stays_hidden_during_and_after_quiet_mode() {
        for start_while_quiet in [true, false] {
            let mut session = playback_session();
            let generation = enqueue(&mut session, "alpha");
            assert!(session.machine.capsule_snapshot().is_visible);
            session.apply_user_intent(UserIntent::ToggleQuiet { enabled: true });
            assert!(!session.machine.capsule_snapshot().is_visible);
            if start_while_quiet {
                session.apply_runtime_event(started("alpha", generation), NOW);
                assert!(!session.machine.capsule_snapshot().is_visible);
            }
            session.apply_user_intent(UserIntent::ToggleQuiet { enabled: false });
            assert!(!session.machine.capsule_snapshot().is_visible);
            session.apply_runtime_event(started("alpha", generation), NOW);
            assert!(!session.machine.capsule_snapshot().is_visible);
        }
    }

    #[test]
    fn delayed_start_cannot_reopen_stopped_or_paused_capsule() {
        let mut session = playback_session();
        let generation = enqueue(&mut session, "alpha");
        session.apply_domain_effects(vec![DomainEffect::StopPlayback]);
        session.apply_runtime_event(started("alpha", generation), NOW);
        assert!(!session.machine.capsule_snapshot().is_visible);

        session.apply_user_intent(UserIntent::SetPaused { paused: true });
        let paused = enqueue(&mut session, "bravo");
        session.apply_runtime_event(started("bravo", paused), NOW);
        assert!(!session.machine.capsule_snapshot().is_visible);
        session.apply_user_intent(UserIntent::SetPaused { paused: false });
        assert!(session.machine.capsule_snapshot().is_visible);
    }

    #[test]
    fn delayed_start_requires_current_generation_and_playing_report() {
        let mut session = playback_session();
        session.apply_user_intent(UserIntent::SetShowTopCapsule { enabled: false });
        let old = enqueue(&mut session, "alpha");
        let current = enqueue(&mut session, "bravo");
        session.apply_user_intent(UserIntent::SetShowTopCapsule { enabled: true });
        session.apply_runtime_event(started("alpha", old), NOW);
        assert!(!session.machine.capsule_snapshot().is_visible);
        session.apply_runtime_event(started("bravo", current), NOW);
        assert!(session.machine.capsule_snapshot().is_visible);

        session.apply_user_intent(UserIntent::SetShowTopCapsule { enabled: false });
        let finished = enqueue(&mut session, "charlie");
        session.apply_runtime_event(
            crate::messages::RuntimeEvent::PlaybackTransition(PlaybackTransition::Finished {
                report_id: "charlie".into(),
                generation: finished,
            }),
            NOW,
        );
        session.apply_user_intent(UserIntent::SetShowTopCapsule { enabled: true });
        session.apply_runtime_event(started("charlie", finished), NOW);
        assert!(!session.machine.capsule_snapshot().is_visible);
    }

    #[test]
    fn skip_hides_own_capsule_and_ignores_late_start() {
        let mut session = playback_session();
        let a = enqueue(&mut session, "alpha");
        session.apply_user_intent(UserIntent::SkipPlayback);
        assert!(!session.machine.capsule_snapshot().is_visible);
        session.apply_runtime_event(started("alpha", a), NOW);
        assert!(!session.machine.capsule_snapshot().is_visible);
    }

    #[test]
    fn late_playback_start_cannot_replace_or_reopen_a_newer_capsule() {
        use sonori_contract::ReportPlaybackState;

        let mut session = playback_session();
        let first = enqueue(&mut session, "first");
        enqueue(&mut session, "second");
        let latest = session.machine.capsule_snapshot();
        assert!(latest.is_visible && latest.text.contains("second"));

        let late = started("first", first);
        session.apply_runtime_event(late.clone(), NOW);
        assert_eq!(
            session.core.report_state("first"),
            Some(ReportPlaybackState::Playing)
        );
        assert_eq!(session.machine.capsule_snapshot(), latest);
        assert!(session
            .machine
            .dismiss_capsule(Some(latest.dismissal_generation)));
        session.apply_runtime_event(late, NOW);
        assert!(!session.machine.capsule_snapshot().is_visible);
    }

    #[test]
    fn speak_failure_notice_uses_localized_voice_locale_and_capsule_deduplicates_started() {
        let mut session = isolated_test_session();
        let speaker = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/Users/dev/alpha".to_string(),
        };
        let mut profile = SpeakerProfile::new(speaker.clone());
        profile.custom_voice = Some("edge-tts:en-US-JennyNeural".to_string());
        session.core.settings.speakers.insert(speaker.clone(), profile);

        let cmd = session
            .runtime_command_for_effect(&DomainEffect::SpeakFailureNotice {
                report_id: "rep-fail-1".to_string(),
                speaker: speaker.clone(),
                reason: FailureNoticeReason::SummaryOrTranslation,
            })
            .expect("SpeakFailureNotice produces SynthesizeAndPlay");
        match cmd {
            RuntimeCommand::SynthesizeAndPlay(payload) => {
                assert!(payload.prepared_status);
                assert!(!payload.text.contains("播报失败："), "must use localized notice: {}", payload.text);
                assert!(payload.text.contains("alpha"), "notice should name project: {}", payload.text);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        session.apply_domain_effects(vec![DomainEffect::SynthesizeAndSpeak {
            report_id: "rep-cap-dedup".to_string(),
            speaker: speaker.clone(),
            generation: GenerationId(42),
            text: "Hello capsule".to_string(),
            task_context: None,
            prepared_status: true,
        }]);
        assert!(session.machine.capsule_snapshot().is_visible);
        let gen_after_effect = session.machine.capsule_snapshot().dismissal_generation;

        session.show_capsule_for_report("rep-cap-dedup", &speaker, "Hello capsule", GenerationId(42));
        assert_eq!(session.machine.capsule_snapshot().dismissal_generation, gen_after_effect);

        let _ = PlaybackTransition::Started {
            report_id: "rep-cap-dedup".to_string(),
            generation: GenerationId(42),
        };
    }
}
