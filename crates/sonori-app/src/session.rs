use crate::bootstrap::StateBootstrap;
use crate::editorial::{AuditionVoicePayload, SynthesizeAndPlayPayload, VoiceDispatchTarget};
use crate::persistence::{SettingsPersister, DEFAULT_PERSIST_DEBOUNCE, MAX_PERSIST_DEFER};
use crate::runtime::{AsyncResidentRuntime, RuntimeCommand, RuntimeEvent};
use crate::source_watchers::{SourceRunState, MANAGED_WATCHER_PLATFORMS};
use sonori_audio::{format_news_broadcast, resolve_project_name};
use sonori_contract::{
    BroadcastMode, CoreReducer, DomainCommand, DomainEffect, GenerationId, HostTransition,
    ProviderAction, ProviderConnectionState, ShellWindowId, SpeakerIdentity, UserIntent,
    VoiceProvider,
};
use sonori_domain::{is_platform_id_enabled, CoreState};
use sonori_ingest::{HookInstaller, PlatformId};
use sonori_macos_sys::HostShellMachine;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const EMBEDDED_HOOK_SCRIPT: &[u8] = include_bytes!("../../../scripts/hooks/sonori-hook.sh");

#[derive(Debug, Clone, Default)]
pub struct DrainedEventFlags {
    pub any: bool,
    pub speaker_paths_probed: bool,
    pub report_or_playback: bool,
    pub source_status: bool,
    pub credentials: bool,
    pub bulletin: bool,
    pub update_state: bool,
    pub relaunch_ready: bool,
    pub settings_only: bool,
    pub ingested_speakers: Vec<SpeakerIdentity>,
}

impl DrainedEventFlags {
    pub fn affects_host_state(&self, is_isolated: bool) -> bool {
        self.report_or_playback
            || self.source_status
            || self.credentials
            || self.bulletin
            || self.update_state
            || self.relaunch_ready
            || self.settings_only
            || (!is_isolated && self.speaker_paths_probed)
    }
}

pub struct LiveHostSession {
    pub core: CoreState,
    pub machine: HostShellMachine,
    pub provider_states: BTreeMap<VoiceProvider, ProviderConnectionState>,
    credential_errors: BTreeMap<VoiceProvider, String>,
    pub source_states: BTreeMap<String, SourceRunState>,
    source_errors: BTreeMap<String, String>,
    settings_persister: Option<SettingsPersister>,
    pub runtime: AsyncResidentRuntime,
    pub state_json_path: Option<PathBuf>,
    pub last_error: Option<String>,
    pub update_state: sonori_contract::UpdateSnapshotState,
    pub relaunch_requested: bool,
    persistence_error: Option<String>,
    hook_bind_error: Option<String>,
    hook_install_error: Option<String>,
}

impl LiveHostSession {
    pub fn new(
        mut core: CoreState,
        runtime: AsyncResidentRuntime,
        state_json_path: Option<PathBuf>,
    ) -> Self {
        core.ephemeral.local_utc_offset_secs = sonori_macos_sys::local_utc_offset_secs();
        runtime.set_decision_triage_enabled(core.settings.bulletin.decision_triage_enabled);
        let mut machine = HostShellMachine::default();
        machine.step(HostTransition::SetShowMenuBar {
            show: core.settings.playback.show_menu_bar,
        });
        let mut source_states = BTreeMap::new();
        for platform_id in MANAGED_WATCHER_PLATFORMS {
            if runtime.manages_source(platform_id) {
                let state = if is_platform_id_enabled(platform_id, &core.settings.preferences) { SourceRunState::Starting } else { SourceRunState::Disabled };
                source_states.insert(platform_id.to_string(), state);
            }
        }
        let (channel, eligibility, bundle_path) = crate::updater::detect_bundle_environment(runtime.is_isolated());
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
        let update_state = sonori_contract::UpdateSnapshotState {
            auto_check_enabled: core.settings.playback.auto_check_updates,
            eligibility,
            channel,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            current_build: sonori_contract::SONORI_BUILD_NUMBER.to_string(),
            current_architecture: arch.to_string(),
            bundle_path,
            phase: sonori_contract::UpdatePhase::Idle,
            last_checked_secs: None,
        };
        let settings_persister = state_json_path.as_ref().map(|p| {
            SettingsPersister::spawn(
                p.clone(),
                DEFAULT_PERSIST_DEBOUNCE,
                MAX_PERSIST_DEFER,
                runtime.event_sender(),
            )
        });
        Self {
            core,
            machine,
            provider_states: BTreeMap::new(),
            credential_errors: BTreeMap::new(),
            source_states,
            source_errors: BTreeMap::new(),
            settings_persister,
            runtime,
            state_json_path,
            last_error: None,
            update_state,
            relaunch_requested: false,
            persistence_error: None,
            hook_bind_error: None,
            hook_install_error: None,
        }
    }

    pub fn set_persistence_error(&mut self, error: Option<String>) {
        self.persistence_error = error;
        self.sync_last_error();
    }

    pub fn flush_settings(&mut self) {
        if let Some(ref persister) = self.settings_persister {
            if let Some(res) = persister.flush() {
                self.set_persistence_error(res.err());
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn override_persister_for_test(
        &mut self,
        path: PathBuf,
        debounce: std::time::Duration,
        max_defer: std::time::Duration,
    ) {
        if let Some(mut old) = self.settings_persister.take() {
            let _ = old.shutdown();
        }
        self.state_json_path = Some(path.clone());
        self.settings_persister = Some(SettingsPersister::spawn(
            path,
            debounce,
            max_defer,
            self.runtime.event_sender(),
        ));
    }

    pub fn credential_error(&self, provider: VoiceProvider) -> Option<&str> {
        self.credential_errors.get(&provider).map(String::as_str)
    }

    pub fn clear_credential_error(&mut self, provider: VoiceProvider) {
        self.credential_errors.remove(&provider);
        self.sync_last_error();
    }

    fn sync_last_error(&mut self) {
        self.last_error = self
            .hook_bind_error
            .clone()
            .or_else(|| self.hook_install_error.clone())
            .or_else(|| self.source_errors.values().next().cloned())
            .or_else(|| self.persistence_error.clone())
            .or_else(|| self.credential_errors.values().next().cloned());
    }

    pub fn source_state(&self, platform_id: &str) -> Option<&SourceRunState> {
        self.source_states.get(platform_id)
    }

    fn apply_ingest_batch(&mut self, events: Vec<sonori_contract::IngestEvent>, now_secs: i64) {
        for ingest in events {
            if ingest.is_opening {
                continue;
            }
            let effects = self.core.apply(DomainCommand::ingest(ingest), now_secs);
            self.apply_domain_effects(effects);
        }
    }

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

    pub fn default_voice_for_provider(provider: VoiceProvider) -> &'static str {
        match provider {
            VoiceProvider::EdgeTTS => "zh-CN-XiaoxiaoNeural",
            VoiceProvider::Openai => "marin",
            VoiceProvider::Minimax => "female-shaonv",
            VoiceProvider::Qwen => "Cherry",
            VoiceProvider::Doubao => "zh_female_vv_uranus_bigtts",
            VoiceProvider::Gemini => "Kore",
            VoiceProvider::Grok => "Eve",
            VoiceProvider::Mimo => "mimo_default",
            VoiceProvider::Deepseek => "stella",
        }
    }

    pub fn resolve_speaker_voice(
        &self,
        speaker: &SpeakerIdentity,
    ) -> (Option<VoiceProvider>, String) {
        let resolution = self
            .core
            .settings
            .resolve_voice(speaker, "zh-CN-XiaoxiaoNeural");
        StateBootstrap::split_voice_token(&resolution.voice_id)
    }

    fn safe_hook_home_dir(&self) -> Option<PathBuf> {
        if self.runtime.is_isolated() {
            self.runtime.data_directory().map(Path::to_path_buf)
        } else {
            self.runtime
                .data_directory()
                .map(Path::to_path_buf)
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        }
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

    pub(crate) fn runtime_command_for_effect(&self, effect: &DomainEffect) -> Option<RuntimeCommand> {
        match effect {
            DomainEffect::SynthesizeAndSpeak { report_id, speaker, text, task_context, generation, prepared_status } => {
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
                Some(RuntimeCommand::SynthesizeAndPlay(Box::new(SynthesizeAndPlayPayload {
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
                })))
            }
            DomainEffect::SpeakFailureNotice { report_id, speaker, reason } => {
                let target = self.voice_dispatch_target(speaker)?;
                Some(RuntimeCommand::SynthesizeAndPlay(Box::new(SynthesizeAndPlayPayload {
                    report_id: report_id.clone(),
                    speaker: speaker.clone(),
                    provider: target.provider,
                    voice_id: target.voice_id,
                    instructions: None,
                    text: format!("播报失败：{:?}", reason),
                    task_context: None,
                    persona_id: None,
                    style_prompt: String::new(),
                    custom_delivery_cue: String::new(),
                    rate: target.rate,
                    volume: target.volume,
                    generation: GenerationId(self.core.ephemeral.generation),
                    summary_provider: self.core.settings.summary_provider(),
                    summary_form: self.core.settings.reading_shape(speaker),
                    prepared_status: true,
                })))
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
            DomainEffect::FocusSession { conversation_key, locator } => Some(RuntimeCommand::FocusSession {
                conversation_key: conversation_key.clone(),
                locator: locator.clone(),
            }),
            DomainEffect::PersistSettingsOnly => None,
        }
    }

    pub fn apply_domain_effects(&mut self, effects: Vec<DomainEffect>) {
        for effect in effects {
            if let Some(command) = self.runtime_command_for_effect(&effect) {
                self.runtime.dispatch(command);
                if let DomainEffect::SynthesizeAndSpeak { speaker, text, .. } = &effect {
                    if self.core.settings.playback.show_top_capsule && !self.machine.manual_dnd {
                        let project_name = resolve_project_name(speaker);
                        self.machine.step(HostTransition::ShowCapsule {
                            text: format_news_broadcast(&project_name, text),
                            speaker_title: project_name,
                        });
                    }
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
                self.runtime.dispatch(RuntimeCommand::AuditionVoice(Box::new(AuditionVoicePayload {
                    speaker: SpeakerIdentity::platform_speaker("codex"),
                    provider: Some(*provider),
                    voice_id: Self::default_voice_for_provider(*provider).to_string(),
                    instructions: None,
                    text: "你好，这是 Sonori 服务商连接测试。".to_string(),
                    rate: 1.0,
                    volume: 1.0,
                })));
            }
            UserIntent::TriggerVoiceProviderAction {
                provider,
                action: ProviderAction::RetryRead,
            } => {
                self.runtime.dispatch(RuntimeCommand::RetryProviderCredential {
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
            UserIntent::PreviewPersona { persona_id } => {
                self.runtime
                    .dispatch(self.preview_persona_command(persona_id));
            }
            UserIntent::ToggleQuiet { enabled } => {
                self.machine
                    .step(HostTransition::SetManualDoNotDisturb { enabled: *enabled });
                if *enabled {
                    self.runtime.dispatch(RuntimeCommand::StopPlayback);
                    self.machine.step(HostTransition::HideCapsule);
                }
            }
            UserIntent::SetShowTopCapsule { enabled } => {
                if !*enabled {
                    self.machine.step(HostTransition::HideCapsule);
                }
            }
            UserIntent::SetShowMenuBar { show } => {
                self.machine.step(HostTransition::SetShowMenuBar { show: *show });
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
                    self.runtime.dispatch(RuntimeCommand::SkipReport { report_id });
                    self.machine.step(HostTransition::HideCapsule);
                }
            }
            UserIntent::SetBroadcastMode {
                mode: BroadcastMode::SilentBulletin,
            } => {
                self.runtime.dispatch(RuntimeCommand::StopPlayback);
                self.machine.step(HostTransition::HideCapsule);
            }
            UserIntent::SetDecisionTriageEnabled { enabled } => {
                self.runtime
                    .dispatch(RuntimeCommand::SetDecisionTriageEnabled(*enabled));
            }
            UserIntent::OpenWindow { window } => {
                self.machine.step(HostTransition::OpenWindow {
                    window: *window,
                });
            }
            UserIntent::CloseWindow { window } => {
                self.machine.step(HostTransition::CloseWindow {
                    window: *window,
                });
            }
            UserIntent::CheckForUpdates => {
                self.runtime.dispatch(RuntimeCommand::CheckForUpdates);
            }
            UserIntent::DownloadUpdate => {
                self.runtime.dispatch(RuntimeCommand::DownloadUpdate);
            }
            UserIntent::InstallUpdateAndRelaunch => {
                self.runtime.dispatch(RuntimeCommand::InstallUpdateAndRelaunch);
            }
            UserIntent::SetAutoCheckUpdates { enabled } => {
                self.update_state.auto_check_enabled = *enabled;
                self.runtime.dispatch(RuntimeCommand::SetAutoCheckUpdates(*enabled));
            }
            UserIntent::DismissUpdateError => {
                if matches!(self.update_state.phase, sonori_contract::UpdatePhase::Failed { .. }) {
                    self.update_state.phase = sonori_contract::UpdatePhase::Idle;
                }
                self.runtime.dispatch(RuntimeCommand::DismissUpdateError);
            }
            _ => {}
        }
        let toggle = match &intent {
            UserIntent::SetPlatformEnabled { platform_id, enabled } => Some((platform_id.clone(), *enabled)),
            _ => None,
        };
        let effects = self.core.apply(DomainCommand::Intent(intent), now_secs);
        self.machine.is_paused = self.core.ephemeral.is_paused;
        if let Some((platform_id, enabled)) = toggle {
            let changed = self.runtime.update_source_preferences(self.core.settings.preferences.clone()).contains(&platform_id);
            if !self.runtime.manages_source(&platform_id) {
                self.source_states.remove(&platform_id);
            } else if !enabled {
                self.source_states.insert(platform_id.clone(), SourceRunState::Disabled);
            } else if changed {
                self.source_states.insert(platform_id.clone(), SourceRunState::Starting);
            }
            if !self.runtime.manages_source(&platform_id) || !enabled || changed {
                self.source_errors.remove(&platform_id);
                self.sync_last_error();
            }
        }
        self.apply_domain_effects(effects);
    }

    pub fn open_window(&mut self, window: ShellWindowId) {
        self.machine.step(HostTransition::OpenWindow { window });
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
                RuntimeEvent::SourceStatusUpdated { platform_id, epoch, state } => {
                    if epoch != self.runtime.source_epoch(&platform_id) { return; }
                    flags.source_status = true;
                    let state = if is_platform_id_enabled(&platform_id, &self.core.settings.preferences) { state } else { SourceRunState::Disabled };
                    match &state {
                        SourceRunState::MissingSource { detail }
                        | SourceRunState::Disconnected { detail }
                        | SourceRunState::Failed { detail } => {
                            self.source_errors.insert(platform_id.clone(), detail.clone());
                        }
                        _ => { self.source_errors.remove(&platform_id); }
                    }
                    self.source_states.insert(platform_id, state);
                    self.sync_last_error();
                }
                RuntimeEvent::SourceIngest { platform_id, epoch, events } => {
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
                    let env_managed = self.provider_states
                        .get(&provider)
                        .is_some_and(ProviderConnectionState::is_environment_managed);
                    let state = if let Some(reason) = error {
                        ProviderConnectionState::TestFailed { reason, env_managed }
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
                    let effects = self.core.apply(DomainCommand::Playback(tr), now_secs);
                    self.apply_domain_effects(effects);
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

    pub fn shutdown(&mut self) {
        self.machine.step(HostTransition::CloseAllWindows);
        if let Some(mut p) = self.settings_persister.take() {
            if let Some(res) = p.shutdown() {
                self.set_persistence_error(res.err());
            }
        }
        self.runtime.shutdown();
    }
}

impl Drop for LiveHostSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}
