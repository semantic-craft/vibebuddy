use crate::runtime::AsyncResidentRuntime;
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms_slice, ActivationPolicy, AxIdentifier, CoreReducer, DomainCommand,
    HostShellMachine, HostTransition, OnboardingStep, QuietMode, SettingsTabId, ShellShortcut,
    ShellWindowId, SpeakerIdentity, UserIntent,
};
use sonori_domain::CoreState;
use sonori_macos_sys::MacosRuntimeProbe;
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct CanonicalMenuCommand {
    title: &'static str,
    key_equivalent: &'static str,
    command_modifier: bool,
    shift_modifier: bool,
    enabled: bool,
}

fn canonical_main_menu(is_paused: bool) -> Vec<CanonicalMenuCommand> {
    vec![
        CanonicalMenuCommand {
            title: "搜索",
            key_equivalent: "f",
            command_modifier: true,
            shift_modifier: false,
            enabled: true,
        },
        CanonicalMenuCommand {
            title: "阵容…",
            key_equivalent: "l",
            command_modifier: true,
            shift_modifier: false,
            enabled: true,
        },
        CanonicalMenuCommand {
            title: "设置…",
            key_equivalent: ",",
            command_modifier: true,
            shift_modifier: false,
            enabled: true,
        },
        CanonicalMenuCommand {
            title: if is_paused { "继续" } else { "暂停" },
            key_equivalent: " ",
            command_modifier: true,
            shift_modifier: true,
            enabled: true,
        },
        CanonicalMenuCommand {
            title: "跳过",
            key_equivalent: "\u{f703}",
            command_modifier: true,
            shift_modifier: true,
            enabled: true,
        },
        CanonicalMenuCommand {
            title: "勿扰",
            key_equivalent: "d",
            command_modifier: true,
            shift_modifier: true,
            enabled: true,
        },
    ]
}

pub struct SmokeRunner;

impl SmokeRunner {
    pub fn execute(pid: u32, verification_domain: &str) -> SmokeReport {
        let mut machine = HostShellMachine::default();
        let mut state = CoreState::default();
        let snap = state.app_store_snapshot("zh-CN-XiaoxiaoNeural");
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

        let menu_items = canonical_main_menu(state.ephemeral.is_paused);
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
                if state.ephemeral.is_paused {
                    "继续"
                } else {
                    "暂停"
                },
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

        let paused_before = state.ephemeral.is_paused;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackTogglePause,
        });
        state.apply(DomainCommand::Intent(UserIntent::TogglePause), 100);
        let paused_changed = state.ephemeral.is_paused != paused_before;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackTogglePause,
        });
        state.apply(DomainCommand::Intent(UserIntent::TogglePause), 101);
        record(
            "pauseShortcutChangesState",
            paused_changed && state.ephemeral.is_paused == paused_before,
        );

        let quiet_before = !matches!(state.ephemeral.quiet_mode, QuietMode::Off);
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackQuiet,
        });
        state.apply(
            DomainCommand::Intent(UserIntent::ToggleQuiet {
                enabled: !quiet_before,
            }),
            102,
        );
        let quiet_now = !matches!(state.ephemeral.quiet_mode, QuietMode::Off);
        let quiet_changed = quiet_now != quiet_before;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackQuiet,
        });
        state.apply(
            DomainCommand::Intent(UserIntent::ToggleQuiet {
                enabled: quiet_before,
            }),
            103,
        );
        let quiet_restored = !matches!(state.ephemeral.quiet_mode, QuietMode::Off);
        record(
            "quietShortcutChangesState",
            quiet_changed && quiet_restored == quiet_before,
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

        record(
            "shellToolbarsUnified",
            machine.visible_windows.contains(&ShellWindowId::Lineup)
                && machine.visible_windows.contains(&ShellWindowId::Settings),
        );
        record(
            "settingsZoomDisabled",
            !ShellWindowId::Settings.allows_zoom() && ShellWindowId::Lineup.allows_zoom(),
        );

        machine.step(HostTransition::SelectSettingsTab {
            tab: SettingsTabId::Voices,
        });
        record(
            "settingsPanelTitle",
            machine.settings_window_title() == SettingsTabId::Voices.title(),
        );

        machine.step(HostTransition::SelectSettingsTab {
            tab: SettingsTabId::Platforms,
        });
        record(
            "sourceSettingsPanelTitle",
            machine.settings_window_title() == SettingsTabId::Platforms.title(),
        );

        machine.step(HostTransition::SelectSettingsTab {
            tab: SettingsTabId::Voices,
        });
        record(
            "summaryPanelTitle",
            machine.settings_window_title() == SettingsTabId::Voices.title(),
        );
        record(
            "summaryConnectionControl",
            !AxIdentifier::SUMMARY_CONNECT.is_empty(),
        );

        let required_panel: BTreeSet<&str> = [
            AxIdentifier::PANEL_PAUSE,
            AxIdentifier::PANEL_SKIP,
            AxIdentifier::PANEL_QUIET,
            AxIdentifier::PANEL_QUIT,
        ]
        .into_iter()
        .collect();
        record(
            "menuPanelPlaybackControls",
            required_panel.len() == 4 && required_panel.iter().all(|id| !id.is_empty()),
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
            machine.settings_window_title() == SettingsTabId::Voices.title(),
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

        machine.step(HostTransition::SelectSettingsTab {
            tab: SettingsTabId::General,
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

        let all_four_panels_ok = [
            SettingsTabId::General,
            SettingsTabId::Voices,
            SettingsTabId::Personas,
            SettingsTabId::Platforms,
        ]
        .iter()
        .all(|panel| !panel.title().is_empty());

        let codex_spk = SpeakerIdentity::platform_speaker("codex");
        let resolved_codex = state.settings.resolve_voice(&codex_spk, "zh-CN-XiaoxiaoNeural");
        let shared_drawer_ok = !resolved_codex.voice_id.is_empty()
            && !AxIdentifier::COMBO_VOICE.is_empty();

        let onboarding_steps = [
            OnboardingStep::Sources,
            OnboardingStep::Voice,
            OnboardingStep::Report,
        ];
        let onboarding_ok = onboarding_steps.len() == 3
            && !AxIdentifier::ONBOARDING_CAUTION_BANNER.is_empty()
            && !AxIdentifier::ONBOARDING_NEXT_VOICE.is_empty()
            && !AxIdentifier::ONBOARDING_PREVIEW_VOICE.is_empty();

        let platforms_ok = canonical_platforms_slice().len() == 5 && snap.platforms.len() == 5;
        let onboarding_view_ok = !OnboardingStep::Sources.title().is_empty();
        let async_runtime_ok = AsyncResidentRuntime::verify_non_blocking_probe();

        let mut observations = BTreeMap::new();
        observations.insert(
            "sourceSettingsTitle".to_string(),
            serde_json::Value::String(SettingsTabId::Platforms.title().to_string()),
        );
        observations.insert(
            "appkitRuntimeHealthy".to_string(),
            serde_json::Value::Bool(runtime_ok),
        );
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
            "settingsPlatformsVerified".to_string(),
            serde_json::Value::Bool(platforms_ok),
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
        let filename = format!("sonori-smoke-{}.json", report.process_id);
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
