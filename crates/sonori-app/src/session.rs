use crate::bootstrap::StateBootstrap;
use crate::editorial::VoiceDispatchTarget;
use crate::runtime::{AsyncResidentRuntime, RuntimeCommand, RuntimeEvent};
use sonori_audio::{format_news_broadcast, resolve_project_name};
use sonori_contract::{
    BroadcastMode, CoreReducer, DomainCommand, DomainEffect, GenerationId, HostTransition,
    ProviderAction, ProviderConnectionState, ShellWindowId, SpeakerIdentity, SpeechErrorCode,
    SummaryForm, SummaryProvider, UserIntent, VoiceProvider,
};
use sonori_domain::CoreState;
use sonori_ingest::{HookInstaller, PlatformId};
use sonori_macos_sys::HostShellMachine;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const EMBEDDED_HOOK_SCRIPT: &[u8] = include_bytes!("../../../scripts/hooks/sonori-hook.sh");

pub struct LiveHostSession {
    pub core: CoreState,
    pub machine: HostShellMachine,
    pub provider_states: BTreeMap<VoiceProvider, ProviderConnectionState>,
    pub runtime: AsyncResidentRuntime,
    pub state_json_path: Option<PathBuf>,
    pub summary_provider: SummaryProvider,
    pub summary_form: SummaryForm,
}

impl LiveHostSession {
    pub fn new(
        core: CoreState,
        runtime: AsyncResidentRuntime,
        state_json_path: Option<PathBuf>,
    ) -> Self {
        let summary_provider = core
            .settings
            .summary_provider
            .unwrap_or(SummaryProvider::Openai);
        let summary_form = core.settings.summary_form.unwrap_or(SummaryForm::Short);
        Self {
            core,
            machine: HostShellMachine::default(),
            provider_states: BTreeMap::new(),
            runtime,
            state_json_path,
            summary_provider,
            summary_form,
        }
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

    pub fn sync_activation_policy(&self) {
        let _ = self.machine.activation_policy();
    }

    pub fn apply_domain_effects(&mut self, effects: Vec<DomainEffect>) {
        for effect in effects {
            match effect {
                DomainEffect::SynthesizeAndSpeak {
                    report_id,
                    speaker,
                    text,
                    task_context,
                    generation,
                } => {
                    let (provider, voice_id) = self.resolve_speaker_voice(&speaker);
                    let project_name = resolve_project_name(&speaker);
                    let news_text = format_news_broadcast(&project_name, &text);
                    self.runtime.dispatch(RuntimeCommand::SynthesizeAndPlay {
                        report_id,
                        speaker: speaker.clone(),
                        provider,
                        voice_id,
                        text: text.clone(),
                        task_context,
                        rate: 1.0,
                        volume: 1.0,
                        generation,
                        summary_provider: self.summary_provider,
                        summary_form: self.summary_form,
                    });
                    if !self.machine.manual_dnd {
                        self.machine.step(HostTransition::ShowCapsule {
                            speaker_title: project_name,
                            text: news_text,
                        });
                    }
                }
                DomainEffect::SpeakFailureNotice {
                    report_id,
                    speaker,
                    reason,
                } => {
                    self.runtime.dispatch(RuntimeCommand::SynthesizeAndPlay {
                        report_id,
                        speaker,
                        provider: None,
                        voice_id: "Ting-Ting".to_string(),
                        text: format!("播报失败：{:?}", reason),
                        task_context: None,
                        rate: 1.0,
                        volume: 1.0,
                        generation: GenerationId(self.core.ephemeral.generation),
                        summary_provider: self.summary_provider,
                        summary_form: self.summary_form,
                    });
                }
                DomainEffect::PrepareEditorial(request) => {
                    let voice_target = if request.speak_audio {
                        let (provider, voice_id) = self.resolve_speaker_voice(&request.speaker);
                        Some(VoiceDispatchTarget {
                            provider,
                            voice_id,
                            rate: 1.0,
                            volume: 1.0,
                        })
                    } else {
                        None
                    };
                    self.runtime.dispatch(RuntimeCommand::RunEditorial {
                        request,
                        summary_provider: self.summary_provider,
                        summary_form: self.summary_form,
                        voice_target,
                    });
                }
                DomainEffect::FocusSession {
                    conversation_key,
                    locator,
                } => {
                    self.runtime.dispatch(RuntimeCommand::FocusSession {
                        conversation_key,
                        locator,
                    });
                }
                DomainEffect::PersistSettingsOnly => {
                    if let Some(path) = &self.state_json_path {
                        let _ = StateBootstrap::save_domain_settings_atomically(
                            path,
                            &self.core.settings,
                        );
                    }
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
                self.runtime.dispatch(RuntimeCommand::AuditionVoice {
                    speaker: SpeakerIdentity::platform_speaker("codex"),
                    provider: Some(*provider),
                    voice_id: Self::default_voice_for_provider(*provider).to_string(),
                    text: "你好，这是 Sonori 服务商连接测试。".to_string(),
                });
            }
            UserIntent::PreviewAnnouncementSample => {
                let speaker = SpeakerIdentity::platform_speaker("codex");
                let (provider, voice_id) = self.resolve_speaker_voice(&speaker);
                self.runtime.dispatch(RuntimeCommand::AuditionVoice {
                    speaker,
                    provider,
                    voice_id,
                    text: "Codex 已完成当前任务，测试全部通过。".to_string(),
                });
            }
            UserIntent::PreviewPersona { persona_id } => {
                let speaker = SpeakerIdentity::platform_speaker("codex");
                let (provider, voice_id) = self.resolve_speaker_voice(&speaker);
                let sample_text = match persona_id.as_str() {
                    "sajiao" => "主人，人家已经乖乖把所有测试都跑完啦，快夸夸我嘛！",
                    "serious" => "报告：当前代码改动已完成并通过全部自动化检查。",
                    "coquettish" => "任务搞定啦，全部测试都顺顺利利通过啰！",
                    "sultry" => "慢慢把你的任务都处理好了，来听听结果吧。",
                    "huola" => "三下五除二给你整明白了，干脆利落，直接验收吧！",
                    _ => "已完成当前任务，测试全部通过。",
                };
                self.runtime.dispatch(RuntimeCommand::AuditionVoice {
                    speaker,
                    provider,
                    voice_id,
                    text: sample_text.to_string(),
                });
            }
            UserIntent::InstallPlatformHook { platform_id } => {
                if let Some(pid) = PlatformId::from_slug(platform_id) {
                    if let Some(safe_home) = self.safe_hook_home_dir() {
                        let installer = HookInstaller::new(safe_home);
                        let _ = installer.install(pid, EMBEDDED_HOOK_SCRIPT);
                    }
                }
            }
            UserIntent::UninstallPlatformHook { platform_id } => {
                if let Some(pid) = PlatformId::from_slug(platform_id) {
                    if let Some(safe_home) = self.safe_hook_home_dir() {
                        let installer = HookInstaller::new(safe_home);
                        let _ = installer.uninstall(pid);
                    }
                }
            }
            UserIntent::SelectSummaryProvider { provider } => {
                self.summary_provider = *provider;
            }
            UserIntent::SelectSummaryForm { form } => {
                self.summary_form = *form;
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
            UserIntent::OpenWindow { window } => {
                self.machine.step(HostTransition::OpenWindow {
                    window: *window,
                });
                self.sync_activation_policy();
            }
            UserIntent::CloseWindow { window } => {
                self.machine.step(HostTransition::CloseWindow {
                    window: *window,
                });
                self.sync_activation_policy();
            }
            _ => {}
        }
        let sync_prefs = matches!(intent, UserIntent::SetPlatformEnabled { .. });
        let effects = self.core.apply(DomainCommand::Intent(intent), now_secs);
        if sync_prefs {
            self.runtime
                .update_source_preferences(self.core.settings.preferences.clone());
        }
        self.apply_domain_effects(effects);
    }

    pub fn open_window(&mut self, window: ShellWindowId) {
        self.machine.step(HostTransition::OpenWindow { window });
        self.sync_activation_policy();
    }

    pub fn drain_runtime_events(&mut self) -> bool {
        let events = self.runtime.drain_events();
        if events.is_empty() {
            return false;
        }
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        for ev in events {
            match ev {
                RuntimeEvent::HookIngest(ingest_events) => {
                    for ingest in ingest_events {
                        if ingest.is_opening {
                            continue;
                        }
                        let effects = self.core.apply(DomainCommand::Ingest(ingest), now_secs);
                        self.apply_domain_effects(effects);
                    }
                }
                RuntimeEvent::CredentialStatusUpdated {
                    provider,
                    connected,
                    env_managed,
                    error,
                } => {
                    let st = if connected {
                        ProviderConnectionState::Verified { env_managed }
                    } else if error.is_some() {
                        ProviderConnectionState::TestFailed {
                            reason: SpeechErrorCode::Credentials,
                            env_managed,
                        }
                    } else {
                        ProviderConnectionState::NotConnected
                    };
                    self.provider_states.insert(provider, st);
                }
                RuntimeEvent::ProviderAuditionFinished { provider, error } => {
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
                    let effects = self.core.apply(DomainCommand::Playback(tr), now_secs);
                    self.apply_domain_effects(effects);
                }
            }
        }
        true
    }

    pub fn shutdown(&mut self) {
        self.machine.step(HostTransition::CloseAllWindows);
        self.sync_activation_policy();
        self.runtime.shutdown();
    }
}
