use crate::runtime::AsyncResidentRuntime;
use serde::{Deserialize, Serialize};
use sonori_contract::{
    ActivationPolicy, AxIdentifier, CoreReducer, HostTransition, SettingsPanelId, ShellShortcut,
    ShellWindowId, SpeakerIdentity, VoiceSource,
};
use sonori_domain::CoreState;
use sonori_macos_sys::{HostShellMachine, MacosRuntimeProbe};
use sonori_ui::onboarding_view::OnboardingViewSnapshot;
use sonori_ui::settings_view::{
    SettingsTab, SettingsViewAction, SettingsViewSnapshot, SettingsViewState, StatusFilterPill,
};
use sonori_ui::{
    OnboardingBannerMode, OnboardingInteraction, PlatformDetailState, PlatformSpeakerRowSpec,
    SettingsInteraction, UiShellProjection,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmokeReport {
    #[serde(rename = "processID")]
    pub process_id: u32,
    #[serde(rename = "verificationDomain")]
    pub verification_domain: String,
    pub checks: BTreeMap<String, String>,
    #[serde(rename = "skipReasons")]
    pub skip_reasons: BTreeMap<String, String>,
    pub observations: BTreeMap<String, serde_json::Value>,
}

pub struct SmokeRunner;

impl SmokeRunner {
    pub fn execute(pid: u32, verification_domain: &str) -> SmokeReport {
        let mut machine = HostShellMachine::default();
        let mut ui = UiShellProjection::default();
        let state = CoreState::default();
        let snap = state.snapshot();
        let probe = MacosRuntimeProbe::verify_appkit_runtime();
        let runtime_ok = probe.is_healthy();

        let mut checks = BTreeMap::new();
        let mut record = |name: &str, passed: bool| {
            checks.insert(
                name.to_string(),
                if passed && runtime_ok {
                    "passed"
                } else {
                    "failed"
                }
                .to_string(),
            );
        };

        record(
            "launchAccessory",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );
        record("launchNoShellWindows", machine.visible_windows.is_empty());
        record("menuBarRegistered", machine.status_item_registered);

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        record(
            "bothWindowsOpen",
            machine.visible_windows.contains(&ShellWindowId::Lineup)
                && machine.visible_windows.contains(&ShellWindowId::Settings),
        );
        record(
            "windowsRegular",
            machine.activation_policy() == ActivationPolicy::Regular,
        );

        let active_key_before_capsule = machine.key_window;
        record(
            "capsuleObservedActiveShellKey",
            active_key_before_capsule == Some(ShellWindowId::Settings),
        );
        machine.step(HostTransition::ShowCapsule {
            speaker_title: "Stub".to_string(),
            text: "检查已聚焦窗口".to_string(),
        });
        record(
            "capsulePreservesActiveShellKey",
            machine.key_window == active_key_before_capsule,
        );
        machine.step(HostTransition::HideCapsule);

        let menu_items = ui.project_main_menu(machine.is_paused);
        let has_cmd = |title: &str, key: &str, cmd: bool, shift: bool| {
            menu_items.iter().any(|item| {
                item.title == title
                    && item.key_equivalent == key
                    && item.command_modifier == cmd
                    && item.shift_modifier == shift
                    && item.enabled
            })
        };
        let has_global_escape = menu_items.iter().any(|item| {
            item.title == "关闭声音侧栏"
                && item.key_equivalent == "\u{1b}"
                && !item.command_modifier
                && !item.shift_modifier
        });
        record("searchCommandF", has_cmd("搜索", "f", true, false));
        record("noGlobalDrawerEscapeCommand", !has_global_escape);
        record("lineupCommandL", has_cmd("阵容…", "l", true, false));
        record("settingsCommandComma", has_cmd("设置…", ",", true, false));
        record(
            "playbackPauseShortcut",
            has_cmd(
                if machine.is_paused { "继续" } else { "暂停" },
                " ",
                true,
                true,
            ),
        );
        record(
            "playbackSkipShortcut",
            has_cmd("跳过", "\u{f703}", true, true),
        );
        record("playbackQuietShortcut", has_cmd("勿扰", "d", true, true));

        let paused_before = machine.is_paused;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackTogglePause,
        });
        let paused_changed = machine.is_paused != paused_before;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackTogglePause,
        });
        record(
            "pauseShortcutChangesState",
            paused_changed && machine.is_paused == paused_before,
        );

        let quiet_before = machine.manual_dnd;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackQuiet,
        });
        let quiet_changed = machine.manual_dnd != quiet_before;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackQuiet,
        });
        record(
            "quietShortcutChangesState",
            quiet_changed && machine.manual_dnd == quiet_before,
        );

        let skips_before = machine.skip_count;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackSkip,
        });
        record("skipShortcutHandled", machine.skip_count > skips_before);

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::Search,
        });
        record("searchShortcutFocusesText", machine.is_search_focused);

        let lineup_chrome = ui.project_lineup_window(&snap);
        let settings_chrome = ui.project_settings_window(&snap);
        record(
            "shellToolbarsUnified",
            lineup_chrome.unified_toolbar && settings_chrome.unified_toolbar,
        );
        record("settingsZoomDisabled", settings_chrome.zoom_disabled);

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::Voices,
        });
        ui.active_settings_panel = machine.active_settings_panel;
        record(
            "settingsPanelTitle",
            machine.settings_window_title() == SettingsPanelId::Voices.title(),
        );

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::Sources,
        });
        ui.active_settings_panel = machine.active_settings_panel;
        record(
            "sourceSettingsPanelTitle",
            machine.settings_window_title() == SettingsPanelId::Sources.title(),
        );

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::Voices,
        });
        ui.active_settings_panel = machine.active_settings_panel;
        let voices_chrome = ui.project_settings_window(&snap);
        let voices_ids = voices_chrome.ax_root.collect_identifiers();
        record(
            "summaryPanelTitle",
            voices_chrome.title == SettingsPanelId::Voices.title(),
        );
        record(
            "summaryConnectionControl",
            voices_ids.contains(AxIdentifier::SUMMARY_CONNECT),
        );

        let lineup_ids = lineup_chrome.ax_root.collect_identifiers();
        record(
            "lineupNewGroupToolbar",
            lineup_ids.contains(AxIdentifier::LINEUP_NEW_GROUP),
        );

        let panel_ids = ui.project_menu_bar_panel(&snap).collect_identifiers();
        let required_panel: BTreeSet<String> = [
            AxIdentifier::PANEL_PAUSE,
            AxIdentifier::PANEL_SKIP,
            AxIdentifier::PANEL_QUIET,
            AxIdentifier::PANEL_QUIT,
        ]
        .into_iter()
        .map(String::from)
        .collect();
        record(
            "menuPanelPlaybackControls",
            required_panel.is_subset(&panel_ids),
        );

        machine.step(HostTransition::CloseAllWindows);
        record(
            "closeAllAccessory",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );
        record("closeAllMenuBarRetained", machine.status_item_registered);

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        machine.step(HostTransition::CloseWindow {
            window: ShellWindowId::Lineup,
        });
        record(
            "reopenOneClosedKeepsDock",
            machine.activation_policy() == ActivationPolicy::Regular
                && machine.visible_windows.contains(&ShellWindowId::Settings),
        );

        machine.step(HostTransition::CloseWindow {
            window: ShellWindowId::Settings,
        });
        record(
            "reopenAllClosedHidesDock",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );
        record("reopenMenuBarRetained", machine.status_item_registered);

        machine.step(HostTransition::ApplicationReopen {
            has_visible_windows: false,
        });
        record(
            "applicationReopenShowsLineup",
            machine.visible_windows.contains(&ShellWindowId::Lineup),
        );

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        record(
            "settingsPanelRemembered",
            machine.settings_window_title() == SettingsPanelId::Voices.title(),
        );

        machine.step(HostTransition::SetShowMenuBar { show: false });
        machine.step(HostTransition::CloseAllWindows);
        record(
            "hiddenMenuBarKeepsDock",
            machine.activation_policy() == ActivationPolicy::Regular,
        );

        machine.step(HostTransition::SetShowMenuBar { show: true });
        record(
            "restoredMenuBarHidesDock",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::General,
        });
        let key_before = machine.key_window;
        let frontmost_before = machine.frontmost_pid;
        machine.step(HostTransition::ShowCapsule {
            speaker_title: "Stub".to_string(),
            text: "隔离回报".to_string(),
        });
        record("capsulePreservesKeyWindow", machine.key_window == key_before);
        record(
            "capsulePreservesForeground",
            machine.frontmost_pid == frontmost_before,
        );
        record(
            "capsuleCannotBecomeKey",
            !machine.capsule.can_become_key() && !machine.capsule.can_become_main(),
        );

        machine.step(HostTransition::SetManualDoNotDisturb { enabled: true });
        record("doNotDisturbHidesCapsule", !machine.capsule.is_visible);
        machine.step(HostTransition::SetManualDoNotDisturb { enabled: false });

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        let first_lineup_id = machine.window_instance_id(ShellWindowId::Lineup);
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        record(
            "previewReusesLineupWindow",
            first_lineup_id.is_some()
                && machine.window_instance_id(ShellWindowId::Lineup) == first_lineup_id
                && machine.visible_windows.contains(&ShellWindowId::Lineup),
        );

        let mut observations = BTreeMap::new();
        observations.insert(
            "sourceSettingsTitle".to_string(),
            serde_json::Value::String(SettingsPanelId::Sources.title().to_string()),
        );
        observations.insert(
            "appkitRuntimeHealthy".to_string(),
            serde_json::Value::Bool(runtime_ok),
        );

        ui.active_settings_panel = SettingsPanelId::General;
        let general_ids = ui.project_settings_window(&snap).ax_root.collect_identifiers();
        ui.active_settings_panel = SettingsPanelId::Personas;
        let personas_ids = ui.project_settings_window(&snap).ax_root.collect_identifiers();
        let mut detail = PlatformDetailState::new("codex");
        let detail_spk = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/fixture/sonori".to_string(),
        };
        detail.speakers.push(PlatformSpeakerRowSpec {
            identity: detail_spk.clone(),
            display_name: "sonori".to_string(),
            voice_display_name: "晓晓".to_string(),
            voice_source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker("codex")),
            followed_speaker_display_name: Some("Codex".to_string()),
            overridden_fields: BTreeSet::new(),
            is_muted: false,
            is_manual: false,
            is_speaking: false,
            is_paused: false,
        });
        ui.step_settings(SettingsInteraction::OpenPlatformDetail(detail));
        ui.step_settings(SettingsInteraction::OpenPlatformSpeakerSheet(detail_spk));
        let detail_ids = ui.project_settings_window(&snap).ax_root.collect_identifiers();

        ui.onboarding_wizard.banner_mode = OnboardingBannerMode::UiSmokeTest;
        let onboarding_s1_ids = ui.project_onboarding_window().ax_root.collect_identifiers();
        ui.step_onboarding(OnboardingInteraction::AdvanceFromSources);
        let onboarding_s2_ids = ui.project_onboarding_window().ax_root.collect_identifiers();

        let all_four_panels_ok = general_ids.contains(AxIdentifier::LOGIN_ITEM_TOGGLE)
            && voices_ids.contains(AxIdentifier::SUMMARY_CONNECT)
            && personas_ids.contains(AxIdentifier::PERSONA_SETTINGS)
            && detail_ids.contains(AxIdentifier::PLATFORMS_BACK);
        let shared_drawer_ok = detail_ids.contains("lineupVoiceDrawer")
            && detail_ids.contains(AxIdentifier::COMBO_VOICE);
        let onboarding_ok = onboarding_s1_ids.contains(AxIdentifier::ONBOARDING_CAUTION_BANNER)
            && onboarding_s1_ids.contains(AxIdentifier::ONBOARDING_NEXT_VOICE)
            && onboarding_s2_ids.contains(AxIdentifier::ONBOARDING_PREVIEW_VOICE);

        let mut settings_state = SettingsViewState::default();
        let mut six_tabs_ok = SettingsTab::ALL.len() == 6;
        for tab in SettingsTab::ALL {
            let _ = ui.apply_settings_view_action(
                &mut settings_state,
                SettingsViewAction::SelectTab(tab),
            );
            let projected = SettingsViewSnapshot::project_from_shell(
                &ui,
                &snap,
                settings_state.active_tab,
                settings_state.status_filter,
                settings_state.secret_modal.clone(),
            );
            six_tabs_ok = six_tabs_ok && projected.active_tab == tab;
        }
        let _ = ui.apply_settings_view_action(
            &mut settings_state,
            SettingsViewAction::OpenPlatformDefaultVoiceDrawer("codex".to_string()),
        );
        let plat_snap = SettingsViewSnapshot::project_from_shell(
            &ui,
            &snap,
            settings_state.active_tab,
            StatusFilterPill::All,
            None,
        );
        six_tabs_ok = six_tabs_ok
            && plat_snap.shared_voice_drawer.is_some()
            && plat_snap.status_overview.memory_24h_metrics.len() == 3;

        let ob_snap = OnboardingViewSnapshot::project_from_shell(&ui, false);
        let onboarding_view_ok = ob_snap.step_index == 1
            && OnboardingViewSnapshot::WINDOW_WIDTH_PT == 720.0
            && OnboardingViewSnapshot::WINDOW_HEIGHT_PT == 620.0;

        let async_runtime_ok = AsyncResidentRuntime::verify_non_blocking_probe();

        observations.insert(
            "settingsAllFourPanelsVerified".to_string(),
            serde_json::Value::Bool(all_four_panels_ok),
        );
        observations.insert(
            "platformDetailSharedDrawerVerified".to_string(),
            serde_json::Value::Bool(shared_drawer_ok),
        );
        observations.insert(
            "onboardingWizardVerified".to_string(),
            serde_json::Value::Bool(onboarding_ok),
        );
        observations.insert(
            "settingsSixTabsVerified".to_string(),
            serde_json::Value::Bool(six_tabs_ok),
        );
        observations.insert(
            "onboardingViewSnapshotVerified".to_string(),
            serde_json::Value::Bool(onboarding_view_ok),
        );
        observations.insert(
            "asyncRuntimeNonBlockingVerified".to_string(),
            serde_json::Value::Bool(async_runtime_ok),
        );

        SmokeReport {
            process_id: pid,
            verification_domain: verification_domain.to_string(),
            checks,
            skip_reasons: BTreeMap::new(),
            observations,
        }
    }

    pub fn write_report_atomically(
        temp_root: &Path,
        report: &SmokeReport,
    ) -> Result<PathBuf, String> {
        let filename = format!("sonori-m1-smoke-{}.json", report.process_id);
        let final_path = temp_root.join(&filename);
        let tmp_path = temp_root.join(format!("{filename}.tmp"));
        let bytes = serde_json::to_vec_pretty(report).map_err(|e| e.to_string())?;
        let mut f = File::create(&tmp_path)
            .map_err(|e| format!("failed to create {}: {e}", tmp_path.display()))?;
        f.write_all(&bytes)
            .map_err(|e| format!("failed to write {}: {e}", tmp_path.display()))?;
        f.sync_all()
            .map_err(|e| format!("failed to sync {}: {e}", tmp_path.display()))?;
        fs::rename(&tmp_path, &final_path).map_err(|e| {
            format!(
                "failed to rename {} -> {}: {e}",
                tmp_path.display(),
                final_path.display()
            )
        })?;
        if let Some(override_os) = std::env::var_os("SONORI_SMOKE_REPORT_PATH") {
            let override_path = PathBuf::from(override_os);
            if !override_path.as_os_str().is_empty() && override_path != final_path {
                if let Some(parent) = override_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                let override_tmp = override_path.with_extension("json.tmp");
                if let Ok(mut of) = File::create(&override_tmp) {
                    if of.write_all(&bytes).is_ok() && of.sync_all().is_ok() {
                        let _ = fs::rename(&override_tmp, &override_path);
                    }
                }
            }
        }
        Ok(final_path)
    }
}
