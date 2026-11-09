use crate::bootstrap::StateBootstrap;
use crate::runtime::{AsyncResidentRuntime, RuntimeCommand};
use sonori_contract::{
    canonical_platforms, ActivationPolicy, CoreReducer, DomainCommand, DomainEffect,
    GenerationId, HostTransition, OnboardingStep, PlatformLink, PlaybackPhase, ProviderAction,
    QuietMode, ShellWindowId, SpeakerIdentity, UserIntent, VoiceProvider,
};
use sonori_domain::CoreState;
use sonori_ingest::{HookInstaller, PlatformId};
use sonori_macos_sys::{AppKitHostBridge, HostShellMachine};
use sonori_ui::brand::MenuBarState;
use sonori_ui::lineup_wall::{
    LineupActionCallback, LineupWallAction, LineupWallSnapshot, LineupWindowController,
};
use sonori_ui::menu_panel::{
    CapsulePanelModel, CapsuleWindowController, MenuActionCallback, MenuBarPanelSnapshot,
    MenuBarPopupController, MenuPanelAction, NowPlayingDisplay, RecentReportItem, TrayMount,
};
use sonori_ui::onboarding_view::{
    OnboardingActionCallback, OnboardingViewAction, OnboardingViewSnapshot,
    OnboardingWindowController,
};
use sonori_ui::settings_view::{
    SettingsActionCallback, SettingsViewAction, SettingsViewSnapshot, SettingsViewState,
    SettingsWindowController,
};
use sonori_ui::{PanelStatusInput, UiShellProjection};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) struct LiveHostSession {
    pub(crate) core: CoreState,
    pub(crate) shell: UiShellProjection,
    pub(crate) machine: HostShellMachine,
    pub(crate) settings_view_state: SettingsViewState,
    pub(crate) copied_onboarding_prompt: bool,
    pub(crate) lineup_ctrl: LineupWindowController,
    pub(crate) settings_ctrl: SettingsWindowController,
    pub(crate) onboarding_ctrl: OnboardingWindowController,
    pub(crate) popup_ctrl: MenuBarPopupController,
    pub(crate) capsule_ctrl: CapsuleWindowController,
    pub(crate) tray: Option<TrayMount>,
    pub(crate) runtime: AsyncResidentRuntime,
    pub(crate) state_json_path: Option<PathBuf>,
}

impl LiveHostSession {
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
            VoiceProvider::Deepseek => "zh-CN-XiaoxiaoNeural",
        }
    }

    fn resolve_speaker_voice(&self, speaker: &SpeakerIdentity) -> (Option<VoiceProvider>, String) {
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

    fn speaker_display_name(&self, speaker: &SpeakerIdentity) -> String {
        if let Some(fixture) = &self.shell.lineup_preview {
            if let Some(cand) = fixture.candidates.iter().find(|c| &c.identity == speaker) {
                return cand.display_name.clone();
            }
        }
        if speaker.is_platform_speaker() {
            return canonical_platforms()
                .into_iter()
                .find(|p| p.id == speaker.source)
                .map(|p| p.name)
                .unwrap_or_else(|| speaker.source.clone());
        }
        speaker
            .session_id
            .strip_prefix("project:")
            .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
            .unwrap_or(&speaker.session_id)
            .to_string()
    }

    fn build_menu_now_playing_and_recent(&self) -> (Option<NowPlayingDisplay>, Vec<RecentReportItem>) {
        let snap = self.core.snapshot();
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let platforms = canonical_platforms();

        let now_playing = match &snap.playback_phase {
            PlaybackPhase::Speaking { report_id, .. } => {
                let matched_report = self
                    .core
                    .ephemeral
                    .reports
                    .iter()
                    .find(|r| r.report_id == *report_id);
                let speaker = matched_report
                    .map(|r| r.agent.clone())
                    .unwrap_or_else(|| SpeakerIdentity::platform_speaker("codex"));
                let text = matched_report
                    .map(|r| r.body_text.clone())
                    .unwrap_or_else(|| "正在播报最新回报…".to_string());
                let res = self
                    .core
                    .settings
                    .resolve_voice(&speaker, "zh-CN-XiaoxiaoNeural");
                let voice_name = StateBootstrap::voice_display_name_for_token(&res.voice_id);
                let persona_name = self
                    .shell
                    .settings_state
                    .personas
                    .global_persona_id
                    .as_deref()
                    .and_then(|pid| {
                        self.shell
                            .settings_state
                            .personas
                            .personas
                            .iter()
                            .find(|p| p.id == pid)
                            .map(|p| p.name.clone())
                    });
                Some(NowPlayingDisplay {
                    report_id: report_id.clone(),
                    speaker_display_name: self.speaker_display_name(&speaker),
                    speaker,
                    persona_name,
                    voice_name,
                    text,
                })
            }
            _ => None,
        };

        let recent_reports: Vec<RecentReportItem> = self
            .core
            .ephemeral
            .reports
            .iter()
            .rev()
            .take(3)
            .map(|ev| {
                let speaker_display_name = self.speaker_display_name(&ev.agent);
                let platform_display_name = platforms
                    .iter()
                    .find(|p| p.id == ev.agent.source)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| ev.agent.source.clone());
                let first_line = ev
                    .body_text
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or(&ev.body_text)
                    .trim();
                let title: String = first_line.chars().take(48).collect();
                let elapsed = (now_secs - ev.received_at_secs).max(0);
                let relative_time_label = if elapsed < 60 {
                    "刚刚".to_string()
                } else if elapsed < 3600 {
                    format!("{} 分钟前", elapsed / 60)
                } else {
                    format!("{} 小时前", elapsed / 3600)
                };
                RecentReportItem {
                    report_id: ev.report_id.clone(),
                    speaker: ev.agent.clone(),
                    speaker_display_name,
                    platform_display_name,
                    title,
                    full_text: ev.body_text.clone(),
                    relative_time_label,
                }
            })
            .collect();

        (now_playing, recent_reports)
    }

    fn sync_activation_policy(&mut self, _cx: &mut gpui_kit::App) {
        let any_regular_window_open = self.lineup_ctrl.is_open()
            || self.settings_ctrl.is_open()
            || self.onboarding_ctrl.is_open();
        let target = if any_regular_window_open {
            ActivationPolicy::Regular
        } else {
            ActivationPolicy::Accessory
        };
        let _ = AppKitHostBridge::apply_activation_policy(target);
    }

    fn build_panel_status_input(&self) -> PanelStatusInput {
        let snap = self.core.snapshot();
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        PanelStatusInput {
            reading: matches!(snap.playback_phase, PlaybackPhase::Speaking { .. }),
            phase: snap.playback_phase,
            playing_voice_label: None,
            failure_message: None,
            failure_report_id: None,
            is_paused: self.core.ephemeral.is_paused,
            pending: snap.pending_queue_count,
            quiet: if self.machine.manual_dnd {
                QuietMode::Manual
            } else {
                QuietMode::Off
            },
            quiet_until_hour: None,
            now_secs,
        }
    }

    pub(crate) fn apply_domain_effects(
        &mut self,
        effects: Vec<DomainEffect>,
        cx: &mut gpui_kit::App,
    ) {
        for effect in effects {
            match effect {
                DomainEffect::SynthesizeAndSpeak {
                    report_id,
                    speaker,
                    text,
                    generation,
                } => {
                    let (provider, voice_id) = self.resolve_speaker_voice(&speaker);
                    self.runtime.dispatch(RuntimeCommand::SynthesizeAndPlay {
                        report_id,
                        speaker: speaker.clone(),
                        provider,
                        voice_id,
                        text: text.clone(),
                        rate: 1.0,
                        volume: 1.0,
                        generation,
                    });
                    if self.shell.settings_state.general.show_top_capsule {
                        let model = CapsulePanelModel::from_state(
                            true,
                            speaker.session_id.clone(),
                            &text,
                            speaker.source.clone(),
                            None,
                            generation,
                        );
                        let _ = self.capsule_ctrl.show_for_4_seconds(
                            model,
                            self.machine.manual_dnd,
                            cx,
                        );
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
                        rate: 1.0,
                        volume: 1.0,
                        generation: GenerationId(self.core.ephemeral.generation),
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

    fn apply_user_intents(
        &mut self,
        intents: Vec<UserIntent>,
        host_transitions: Vec<HostTransition>,
        handle: &Rc<RefCell<Self>>,
        cx: &mut gpui_kit::App,
    ) {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        for intent in intents {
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
                    let (speaker, token) = if self.onboarding_ctrl.is_open()
                        || self.shell.onboarding_wizard.step == OnboardingStep::Voice
                    {
                        (
                            self.shell.onboarding_wizard.effective_preview_speaker(),
                            self.shell.onboarding_wizard.selected_voice_id.clone(),
                        )
                    } else if let Some((drawer_state, _)) = &self.shell.voice_drawer {
                        (
                            drawer_state.speaker.clone(),
                            self.shell.voice_drawer_extras.selected_voice_id.clone(),
                        )
                    } else if let Some(spk) = &self.shell.lineup_extras.previewing_speaker {
                        let res = self
                            .core
                            .settings
                            .resolve_voice(spk, "zh-CN-XiaoxiaoNeural");
                        (spk.clone(), res.voice_id)
                    } else {
                        let spk = SpeakerIdentity::platform_speaker("codex");
                        let res = self
                            .core
                            .settings
                            .resolve_voice(&spk, "zh-CN-XiaoxiaoNeural");
                        (spk, res.voice_id)
                    };
                    let (provider, voice_id) = StateBootstrap::split_voice_token(&token);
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
                    self.shell
                        .settings_state
                        .sources
                        .platform_links
                        .insert(platform_id.clone(), PlatformLink::HookInstalled);
                    if let Some(pid) = PlatformId::from_slug(platform_id) {
                        if let Some(safe_home) = self.safe_hook_home_dir() {
                            let installer = HookInstaller::new(safe_home, None);
                            let _ = installer.install(pid, b"#!/bin/sh\nexit 0\n");
                        }
                    }
                }
                UserIntent::UninstallPlatformHook { platform_id } => {
                    self.shell
                        .settings_state
                        .sources
                        .platform_links
                        .insert(platform_id.clone(), PlatformLink::Unlinked);
                    if let Some(pid) = PlatformId::from_slug(platform_id) {
                        if let Some(safe_home) = self.safe_hook_home_dir() {
                            let installer = HookInstaller::new(safe_home, None);
                            let _ = installer.uninstall(pid);
                        }
                    }
                }
                UserIntent::SetPlatformEnabled {
                    platform_id,
                    enabled,
                } => {
                    let link = if *enabled {
                        if matches!(
                            platform_id.as_str(),
                            "codex" | "deepseek-harness" | "grok-bot" | "herdr"
                        ) {
                            PlatformLink::Watching
                        } else if platform_id == "cindy" {
                            PlatformLink::AwaitingPlugin
                        } else {
                            PlatformLink::HookInstalled
                        }
                    } else {
                        PlatformLink::TurnedOff
                    };
                    self.shell
                        .settings_state
                        .sources
                        .platform_links
                        .insert(platform_id.clone(), link);
                }
                UserIntent::SkipPlayback => {
                    self.runtime.dispatch(RuntimeCommand::StopPlayback);
                }
                UserIntent::OpenWindow {
                    window: ShellWindowId::Onboarding,
                } => {
                    self.open_onboarding(handle, cx);
                }
                _ => {}
            }
            let effects = self.core.apply(DomainCommand::Intent(intent), now_secs);
            self.apply_domain_effects(effects, cx);
        }

        for ht in host_transitions {
            match &ht {
                HostTransition::OpenWindow {
                    window: ShellWindowId::Lineup,
                } => {
                    self.open_lineup(handle, cx);
                }
                HostTransition::OpenWindow {
                    window: ShellWindowId::Settings,
                } => {
                    self.open_settings(handle, cx);
                }
                HostTransition::OpenWindow {
                    window: ShellWindowId::Onboarding,
                } => {
                    self.open_onboarding(handle, cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::Lineup,
                } => {
                    self.lineup_ctrl.close(cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::Settings,
                } => {
                    self.settings_ctrl.close(cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::Onboarding,
                } => {
                    self.onboarding_ctrl.close(cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::MenuPanelPreview,
                } => {
                    self.popup_ctrl.dismiss(cx);
                }
                _ => {}
            }
            self.machine.step(ht);
        }
        self.sync_all_views(cx);
    }

    pub(crate) fn open_lineup(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let status_input = self.build_panel_status_input();
        let wall_snap = LineupWallSnapshot::project_from_shell(&self.shell, &status_input);
        let h = Rc::clone(handle);
        let cb: LineupActionCallback = Rc::new(move |action: LineupWallAction, _window, cx| {
            let mut this = h.borrow_mut();
            let outcome = this.shell.apply_lineup_wall_action(action);
            this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
        });
        let _ = self.lineup_ctrl.open_or_focus(wall_snap, Some(cb), cx);
        self.machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        self.sync_activation_policy(cx);
        cx.activate(true);
    }

    pub(crate) fn open_settings(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let snap = self.core.snapshot();
        let settings_snap = SettingsViewSnapshot::project_from_shell(
            &self.shell,
            &snap,
            self.settings_view_state.active_tab,
            self.settings_view_state.status_filter,
            self.settings_view_state.secret_modal.clone(),
        );
        let h = Rc::clone(handle);
        let cb: SettingsActionCallback = Rc::new(move |action: SettingsViewAction, _window, cx| {
            let mut this = h.borrow_mut();
            match &action {
                SettingsViewAction::SubmitProviderSecret { provider, secret } => {
                    this.runtime.dispatch(RuntimeCommand::SaveProviderSecret {
                        provider: *provider,
                        secret: secret.clone(),
                    });
                }
                SettingsViewAction::DeleteProviderSecret(provider) => {
                    this.runtime
                        .dispatch(RuntimeCommand::DeleteProviderSecret { provider: *provider });
                }
                _ => {}
            }
            let mut state = this.settings_view_state.clone();
            let outcome = this.shell.apply_settings_view_action(&mut state, action);
            this.settings_view_state = state;
            this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
        });
        let _ = self.settings_ctrl.open_or_focus(settings_snap, Some(cb), cx);
        self.machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        self.sync_activation_policy(cx);
        cx.activate(true);
    }

    pub(crate) fn open_onboarding(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let ob_snap =
            OnboardingViewSnapshot::project_from_shell(&self.shell, self.copied_onboarding_prompt);
        let h = Rc::clone(handle);
        let cb: OnboardingActionCallback =
            Rc::new(move |action: OnboardingViewAction, _window, cx| {
                let mut this = h.borrow_mut();
                if matches!(action, OnboardingViewAction::CopyVerificationPrompt) {
                    this.copied_onboarding_prompt = true;
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                        sonori_ui::OnboardingWizard::TEST_PROMPT_SNIPPET.to_string(),
                    ));
                }
                let outcome = this.shell.apply_onboarding_view_action(action);
                this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
            });
        let _ = self.onboarding_ctrl.open_or_focus(ob_snap, Some(cb), cx);
        self.machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Onboarding,
        });
        self.sync_activation_policy(cx);
        cx.activate(true);
    }

    pub(crate) fn toggle_menu_popup(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let status_input = self.build_panel_status_input();
        let (now_playing, recent_reports) = self.build_menu_now_playing_and_recent();
        let panel_snap = MenuBarPanelSnapshot::from_shell(
            &self.shell,
            &status_input,
            now_playing,
            recent_reports,
            false,
            None,
        );
        let h = Rc::clone(handle);
        let cb: MenuActionCallback = Rc::new(move |action: MenuPanelAction, _window, cx| {
            let mut this = h.borrow_mut();
            let toggled_dnd = matches!(action, MenuPanelAction::ToggleManualDoNotDisturb);
            let (_, recent_for_action) = this.build_menu_now_playing_and_recent();
            let outcome = this.shell.apply_menu_panel_action(action, &recent_for_action);
            if let Some(text) = &outcome.clipboard_text {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.clone()));
            }
            if toggled_dnd {
                let next_dnd = !this.machine.manual_dnd;
                this.machine
                    .step(HostTransition::SetManualDoNotDisturb { enabled: next_dnd });
            }
            if outcome.request_app_quit {
                crate::lifecycle::TERMINATE_REQUESTED.store(true, Ordering::SeqCst);
            }
            this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
        });
        let _ = self.popup_ctrl.toggle(panel_snap, None, Some(cb), cx);
    }

    pub(crate) fn sync_all_views(&mut self, cx: &mut gpui_kit::App) {
        self.sync_activation_policy(cx);
        let snap = self.core.snapshot();
        let status_input = self.build_panel_status_input();
        if self.lineup_ctrl.is_open() {
            let wall_snap = LineupWallSnapshot::project_from_shell(&self.shell, &status_input);
            self.lineup_ctrl.sync_snapshot(wall_snap, cx);
        }
        if self.settings_ctrl.is_open() {
            let settings_snap = SettingsViewSnapshot::project_from_shell(
                &self.shell,
                &snap,
                self.settings_view_state.active_tab,
                self.settings_view_state.status_filter,
                self.settings_view_state.secret_modal.clone(),
            );
            self.settings_ctrl.sync_snapshot(settings_snap, cx);
        }
        if self.onboarding_ctrl.is_open() {
            let ob_snap = OnboardingViewSnapshot::project_from_shell(
                &self.shell,
                self.copied_onboarding_prompt,
            );
            self.onboarding_ctrl.sync_snapshot(ob_snap, cx);
        }
        if self.popup_ctrl.is_open() {
            let (now_playing, recent_reports) = self.build_menu_now_playing_and_recent();
            let panel_snap = MenuBarPanelSnapshot::from_shell(
                &self.shell,
                &status_input,
                now_playing,
                recent_reports,
                false,
                None,
            );
            self.popup_ctrl.sync_snapshot(panel_snap, cx);
        }
        if let Some(tray) = &mut self.tray {
            let is_speaking = matches!(snap.playback_phase, PlaybackPhase::Speaking { .. });
            let has_pending = snap.pending_queue_count > 0;
            let menu_state = MenuBarState::resolve(
                self.machine.manual_dnd,
                is_speaking,
                has_pending,
                self.core.ephemeral.is_paused,
            );
            let _ = tray.sync(
                menu_state,
                snap.pending_queue_count,
                !self.shell.settings_state.general.hide_menu_bar,
                cx,
            );
        }
    }

    pub(crate) fn close_all(&mut self, cx: &mut gpui_kit::App) {
        self.lineup_ctrl.close(cx);
        self.settings_ctrl.close(cx);
        self.onboarding_ctrl.close(cx);
        self.popup_ctrl.dismiss(cx);
        self.capsule_ctrl.hide(cx);
        self.tray = None;
        self.runtime.shutdown();
    }
}
