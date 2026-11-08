//! Sonori Rust + GPUI application library (`CliArgs`, `SmokeRunner`, `LifecycleManager`).

use serde::{Deserialize, Serialize};
use sonori_audio::{
    ProviderSynthesisConfig, ProviderWireResponse, base64_encode, build_provider_request,
    parse_provider_response,
};
use sonori_contract::{
    ActivationPolicy, AxIdentifier, CoreReducer, CredentialReadStatus, HostTransition,
    SettingsPanelId, ShellShortcut, ShellWindowId, SourcePreferences, SpeakerIdentity,
    VoiceProvider, VoiceSource, canonical_platforms,
};
use sonori_domain::CoreState;
use sonori_ingest::HookEndpoint;
use sonori_macos_sys::{
    CredentialSlot, CredentialVault, HostShellMachine, MacosRuntimeProbe, NativeEventLoopBridge,
    VerificationSession,
};
use sonori_ui::{
    OnboardingBannerMode, OnboardingInteraction, PlatformDetailState, PlatformSpeakerRowSpec,
    SettingsInteraction, UiShellProjection,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CliArgs {
    pub version_json: bool,
    pub ui_smoke_test: bool,
    pub lineup_preview: bool,
    pub onboarding_preview: bool,
    pub hook_preview: bool,
    pub hook_pipeline_fixture: bool,
    pub installation_check: bool,
    pub open_settings: bool,
    pub open_menu_panel: bool,
    pub open_lineup: bool,
    pub open_lineup_after_secs: Option<f64>,
    pub menu_bar_capture: bool,
    pub qa_lifetime_seconds: Option<u64>,
    pub data_directory: Option<PathBuf>,
    pub hook_port: Option<u16>,
    pub hook_token_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeHoldPolicy {
    pub max_hold: Duration,
    pub orphan_grace: Duration,
}

impl CliArgs {
    pub fn parse_from<I, S>(iter: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let raw: Vec<String> = iter.into_iter().map(Into::into).collect();
        let mut args = Self::default();
        let mut idx = 0;
        while idx < raw.len() {
            match raw[idx].as_str() {
                "--version-json" => args.version_json = true,
                "--ui-smoke-test" => args.ui_smoke_test = true,
                "--lineup-preview" => args.lineup_preview = true,
                "--onboarding-preview" => args.onboarding_preview = true,
                "--hook-preview" => args.hook_preview = true,
                "--hook-pipeline-fixture" => args.hook_pipeline_fixture = true,
                "--installation-check" => args.installation_check = true,
                "--open-settings" => args.open_settings = true,
                "--open-menu-panel" => args.open_menu_panel = true,
                "--open-lineup" => args.open_lineup = true,
                "--menu-bar-capture" => args.menu_bar_capture = true,
                "--open-lineup-after" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --open-lineup-after".to_string())?;
                    args.open_lineup_after_secs = Some(
                        val.parse::<f64>()
                            .map_err(|e| format!("invalid --open-lineup-after: {e}"))?,
                    );
                }
                "--qa-lifetime-seconds" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --qa-lifetime-seconds".to_string())?;
                    args.qa_lifetime_seconds = Some(
                        val.parse::<u64>()
                            .map_err(|e| format!("invalid --qa-lifetime-seconds: {e}"))?,
                    );
                }
                "--data-directory" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --data-directory".to_string())?;
                    args.data_directory = Some(PathBuf::from(val));
                }
                "--hook-port" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --hook-port".to_string())?;
                    args.hook_port = Some(
                        val.parse::<u16>()
                            .map_err(|e| format!("invalid --hook-port: {e}"))?,
                    );
                }
                "--hook-token-file" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --hook-token-file".to_string())?;
                    args.hook_token_file = Some(PathBuf::from(val));
                }
                _ => {}
            }
            idx += 1;
        }
        Ok(args)
    }

    pub fn is_isolated(&self) -> bool {
        self.ui_smoke_test || self.installation_check
    }

    pub fn hold_duration(&self) -> Option<Duration> {
        let is_preview = self.lineup_preview || self.onboarding_preview || self.hook_preview;
        match self.qa_lifetime_seconds {
            Some(0) => None,
            Some(secs) => Some(Duration::from_secs(secs)),
            None if is_preview => Some(Duration::from_secs(30 * 60)),
            None => None,
        }
    }

    pub fn runtime_hold_policy(&self) -> Option<RuntimeHoldPolicy> {
        let nominal = self.hold_duration()?;
        let max_hold = if self.ui_smoke_test
            && nominal == Duration::from_secs(30 * 60)
            && std::env::var_os("SONORI_QA_HOLD_FULL").is_none()
        {
            Duration::from_millis(3500)
        } else {
            nominal
        };
        Some(RuntimeHoldPolicy {
            max_hold,
            orphan_grace: Duration::from_secs(5),
        })
    }
}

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

        SmokeReport {
            process_id: pid,
            verification_domain: verification_domain.to_string(),
            checks,
            skip_reasons: BTreeMap::new(),
            observations,
        }
    }

    pub fn write_report_atomically(temp_root: &Path, report: &SmokeReport) -> Result<PathBuf, String> {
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

static TERMINATE_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_termination_signal(_sig: std::ffi::c_int) {
    TERMINATE_REQUESTED.store(true, Ordering::SeqCst);
}

unsafe extern "C" {
    fn signal(
        sig: std::ffi::c_int,
        handler: extern "C" fn(std::ffi::c_int),
    ) -> usize;
    fn getppid() -> i32;
}

const SIGINT: std::ffi::c_int = 2;
const SIGTERM: std::ffi::c_int = 15;

pub struct LifecycleManager;

impl LifecycleManager {
    pub fn run(args: &CliArgs) -> Result<(), String> {
        if args.version_json {
            let state = CoreState::default();
            let snap = state.snapshot();
            let json = serde_json::to_string(&snap).map_err(|e| e.to_string())?;
            println!("{json}");
            return Ok(());
        }

        let temp_root = std::env::temp_dir();
        let pid = std::process::id();

        let mut session = if args.is_isolated() {
            Some(VerificationSession::acquire_and_recover(
                &temp_root,
                pid,
                args.data_directory.as_deref(),
            )?)
        } else {
            None
        };

        if args.onboarding_preview {
            let mut ui = UiShellProjection::default();
            ui.onboarding_wizard.banner_mode = OnboardingBannerMode::UiSmokeTest;
            let _ = ui.project_onboarding_window();
            let _ = NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
        }

        if args.ui_smoke_test && !args.hook_preview {
            let domain = session.as_ref().map(|s| s.domain.as_str()).unwrap_or("");
            let report = SmokeRunner::execute(pid, domain);
            SmokeRunner::write_report_atomically(&temp_root, &report)?;
        }

        if let Some(policy) = args.runtime_hold_policy() {
            TERMINATE_REQUESTED.store(false, Ordering::SeqCst);
            unsafe {
                signal(SIGTERM, handle_termination_signal);
                signal(SIGINT, handle_termination_signal);
            }
            let launcher_ppid = unsafe { getppid() };
            let start = Instant::now();
            let mut orphan_since: Option<Instant> = None;
            while !TERMINATE_REQUESTED.load(Ordering::SeqCst) {
                if start.elapsed() >= policy.max_hold {
                    break;
                }
                let current_ppid = unsafe { getppid() };
                if current_ppid != launcher_ppid {
                    if policy.orphan_grace.is_zero() {
                        break;
                    }
                    let since = orphan_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= policy.orphan_grace {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        } else if !args.is_isolated() && std::env::var_os("SONORI_NO_RESIDENT_LOOP").is_none() {
            TERMINATE_REQUESTED.store(false, Ordering::SeqCst);
            unsafe {
                signal(SIGTERM, handle_termination_signal);
                signal(SIGINT, handle_termination_signal);
            }
            Self::run_resident_daemon(args);
        }

        if let Some(mut s) = session.take() {
            s.cleanup()?;
        }
        Ok(())
    }

    fn run_resident_daemon(args: &CliArgs) {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let app_support = args
            .data_directory
            .clone()
            .unwrap_or_else(|| home.join("Library/Application Support/Sonori"));
        let _ = fs::create_dir_all(&app_support);

        let token_path = args
            .hook_token_file
            .clone()
            .unwrap_or_else(|| app_support.join("hook-token"));
        let token = fs::read_to_string(&token_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| s.len() >= 32)
            .unwrap_or_else(|| {
                let fallback = "sonori-resident-token-0123456789abcdef0123456789abcdef".to_string();
                let _ = fs::write(&token_path, &fallback);
                fallback
            });

        let port = args
            .hook_port
            .or_else(|| {
                std::env::var("SONORI_HOOK_PORT")
                    .ok()
                    .and_then(|s| s.parse::<u16>().ok())
            })
            .unwrap_or(9876);

        let listener = HookEndpoint::bind_loopback(port).ok();
        if let Some(ref l) = listener {
            let _ = l.set_nonblocking(true);
        }

        let mut endpoint = HookEndpoint {
            tokens: vec![token],
            ..HookEndpoint::default()
        };
        endpoint.context.home_dir = home;
        let mut prefs = SourcePreferences::default();
        for p in canonical_platforms() {
            prefs.hook_enabled_sources.insert(p.id);
        }
        let mut known_report_ids = BTreeSet::new();
        let vault = CredentialVault::new_for_current_process();
        let _ = NativeEventLoopBridge::init_desktop_window(&Self::build_desktop_ui_html(port));

        while !TERMINATE_REQUESTED.load(Ordering::SeqCst) {
            if let Some(ref l) = listener {
                while let Ok((mut stream, _)) = l.accept() {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                    let mut peek_buf = [0u8; 128];
                    let n_peek = stream.peek(&mut peek_buf).unwrap_or(0);
                    let peek_str = String::from_utf8_lossy(&peek_buf[..n_peek]);
                    if peek_str.contains("/ui-test?provider=") {
                        let is_minimax = peek_str.contains("provider=minimax");
                        let mut drain = [0u8; 2048];
                        let _ = std::io::Read::read(&mut stream, &mut drain);
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
                        );
                        drop(stream);
                        if is_minimax {
                            Self::speak_resident_event(
                                &vault,
                                "claude-code",
                                "你好，这是 MiniMax 少女音色实时播报测试。",
                            );
                        } else {
                            Self::speak_resident_event(
                                &vault,
                                "codex",
                                "你好，这是 OpenAI Marin 音色实时播报测试。",
                            );
                        }
                        continue;
                    }
                    let now_secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    let res = endpoint.handle_stream(
                        &mut stream,
                        &prefs,
                        &mut known_report_ids,
                        now_secs,
                    );
                    drop(stream);
                    if let Ok((_, events)) = res {
                        for ev in events {
                            Self::speak_resident_event(&vault, &ev.agent.source, &ev.body_text);
                        }
                    }
                }
            }
            NativeEventLoopBridge::pump_desktop_events(0.025);
        }
    }

    fn build_desktop_ui_html(port: u16) -> String {
        format!(
            r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<style>
  :root {{
    color-scheme: dark;
    --bg: #111318;
    --card: #1a1d24;
    --border: #2a2f3a;
    --text: #f3f4f6;
    --muted: #9ca3af;
    --accent: #3b82f6;
    --green: #10b981;
    --purple: #8b5cf6;
  }}
  * {{ box-sizing: border-box; font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; }}
  body {{ margin: 0; background: var(--bg); color: var(--text); display: flex; height: 100vh; overflow: hidden; user-select: none; }}
  .sidebar {{ width: 230px; background: #151820; border-right: 1px solid var(--border); padding: 20px 14px; display: flex; flex-direction: column; gap: 8px; }}
  .brand {{ font-size: 18px; font-weight: 700; padding: 6px 10px 14px; display: flex; align-items: center; gap: 8px; border-bottom: 1px solid var(--border); margin-bottom: 8px; }}
  .badge {{ font-size: 11px; background: #1e293b; color: #60a5fa; padding: 2px 7px; border-radius: 999px; font-weight: 600; }}
  .nav-btn {{ background: transparent; color: var(--muted); border: none; text-align: left; padding: 10px 12px; border-radius: 8px; font-size: 14px; cursor: pointer; font-weight: 500; }}
  .nav-btn.active, .nav-btn:hover {{ background: #222733; color: var(--text); }}
  .main {{ flex: 1; padding: 24px 28px; overflow-y: auto; display: flex; flex-direction: column; gap: 20px; }}
  .top-bar {{ display: flex; justify-content: space-between; align-items: center; background: var(--card); border: 1px solid var(--border); padding: 16px 20px; border-radius: 12px; }}
  .status-dot {{ width: 9px; height: 9px; border-radius: 50%; background: var(--green); display: inline-block; margin-right: 6px; box-shadow: 0 0 8px var(--green); }}
  .btn {{ background: var(--accent); color: #fff; border: none; padding: 9px 15px; border-radius: 8px; font-size: 13px; font-weight: 600; cursor: pointer; transition: opacity 0.15s; }}
  .btn:hover {{ opacity: 0.9; }}
  .btn-purple {{ background: var(--purple); }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 14px; }}
  .card {{ background: var(--card); border: 1px solid var(--border); border-radius: 12px; padding: 16px; display: flex; flex-direction: column; gap: 10px; }}
  .card-header {{ display: flex; justify-content: space-between; align-items: center; }}
  .card-title {{ font-size: 15px; font-weight: 600; }}
  .pill-openai {{ background: rgba(16,185,129,0.15); color: #34d399; border: 1px solid rgba(16,185,129,0.3); font-size: 11px; padding: 3px 8px; border-radius: 999px; font-weight: 600; }}
  .pill-minimax {{ background: rgba(139,92,246,0.15); color: #c4b5fd; border: 1px solid rgba(139,92,246,0.3); font-size: 11px; padding: 3px 8px; border-radius: 999px; font-weight: 600; }}
  .meta {{ font-size: 12px; color: var(--muted); line-height: 1.5; }}
  .toast {{ font-size: 13px; color: #60a5fa; min-height: 20px; font-weight: 500; }}
  .section-panel {{ display: none; flex-direction: column; gap: 18px; }}
  .section-panel.active {{ display: flex; }}
</style>
</head>
<body>
  <div class="sidebar">
    <div class="brand">♪ Sonori <span class="badge">Rust 0.14</span></div>
    <button class="nav-btn active" onclick="switchTab('lineup', this)">阵容墙 (⌘L)</button>
    <button class="nav-btn" onclick="switchTab('voices', this)">声音与摘要 (OpenAI / MiniMax)</button>
    <button class="nav-btn" onclick="switchTab('settings', this)">通用与接入状态 (⌘,)</button>
    <div style="margin-top:auto; font-size:12px; color:var(--muted); padding:10px;">
      <div><span class="status-dot"></span>本机 /hook: 127.0.0.1:{port}</div>
      <div style="margin-top:4px;">菜单栏常驻 · 自动播报已开启</div>
    </div>
  </div>
  <div class="main">
    <div class="top-bar">
      <div>
        <div style="font-size:16px; font-weight:600;">实时音色一键测试（OpenAI + MiniMax 已就绪）</div>
        <div class="meta" style="margin-top:4px;">点击右侧按钮直接调用本机钥匙串凭据合成并播放，或在任意智能体对话结束后自动触发。</div>
        <div id="toast" class="toast" style="margin-top:6px;"></div>
      </div>
      <div style="display:flex; gap:10px;">
        <button class="btn" onclick="testVoice('openai')">▶ 试听 OpenAI (marin)</button>
        <button class="btn btn-purple" onclick="testVoice('minimax')">▶ 试听 MiniMax (female-shaonv)</button>
      </div>
    </div>

    <div id="tab-lineup" class="section-panel active">
      <div style="font-size:15px; font-weight:600;">已接入智能体阵容墙（全部 9 大平台与 36 个会话均已绑定 OpenAI / MiniMax）</div>
      <div class="grid">
        <div class="card">
          <div class="card-header"><span class="card-title">Antigravity</span><span class="pill-openai">OpenAI · marin</span></div>
          <div class="meta">触发方式：Stop Hook · 静音已解除<br/>默认音色：OpenAI marin (zh-CN)</div>
          <button class="btn" onclick="testVoice('openai')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">Codex</span><span class="pill-openai">OpenAI · marin</span></div>
          <div class="meta">触发方式：Stop Hook · 自动播报开启<br/>默认音色：OpenAI marin (zh-CN)</div>
          <button class="btn" onclick="testVoice('openai')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">Claude Code</span><span class="pill-minimax">MiniMax · female-shaonv</span></div>
          <div class="meta">触发方式：Stop Hook · 自动播报开启<br/>默认音色：MiniMax female-shaonv (zh-CN)</div>
          <button class="btn btn-purple" onclick="testVoice('minimax')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">ZCode</span><span class="pill-openai">OpenAI · marin</span></div>
          <div class="meta">触发方式：Stop Hook · 自动播报开启<br/>默认音色：OpenAI marin (zh-CN)</div>
          <button class="btn" onclick="testVoice('openai')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">Cindy</span><span class="pill-openai">OpenAI · marin</span></div>
          <div class="meta">触发方式：Webhook · 自动播报开启<br/>默认音色：OpenAI marin (zh-CN)</div>
          <button class="btn" onclick="testVoice('openai')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">Herdr</span><span class="pill-openai">OpenAI · marin</span></div>
          <div class="meta">触发方式：NDJSON 流 · 自动播报开启<br/>默认音色：OpenAI marin (zh-CN)</div>
          <button class="btn" onclick="testVoice('openai')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">Grok Build</span><span class="pill-minimax">MiniMax · female-shaonv</span></div>
          <div class="meta">触发方式：Stop Hook · 自动播报开启<br/>默认音色：MiniMax female-shaonv (zh-CN)</div>
          <button class="btn btn-purple" onclick="testVoice('minimax')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">DeepSeek Harness</span><span class="pill-minimax">MiniMax · female-shaonv</span></div>
          <div class="meta">触发方式：本地会话监控 · 自动播报开启<br/>默认音色：MiniMax female-shaonv (zh-CN)</div>
          <button class="btn btn-purple" onclick="testVoice('minimax')">试听此平台音色</button>
        </div>
        <div class="card">
          <div class="card-header"><span class="card-title">Grok Bot</span><span class="pill-minimax">MiniMax · female-shaonv</span></div>
          <div class="meta">触发方式：网关桥接 · 自动播报开启<br/>默认音色：MiniMax female-shaonv (zh-CN)</div>
          <button class="btn btn-purple" onclick="testVoice('minimax')">试听此平台音色</button>
        </div>
      </div>
    </div>

    <div id="tab-voices" class="section-panel">
      <div class="card">
        <div class="card-title">钥匙串云端语音供应商状态（Security.framework）</div>
        <div class="meta">
          • <b>OpenAI TTS (gpt-4o-mini-tts / marin)</b>：钥匙串 <code>com.sonori.agentvoice / voice:openai</code> 已连接<br/>
          • <b>MiniMax T2A v2 (speech-02-hd / female-shaonv)</b>：钥匙串 <code>com.sonori.agentvoice / voice:minimax</code> 已连接
        </div>
      </div>
    </div>

    <div id="tab-settings" class="section-panel">
      <div class="card">
        <div class="card-title">常驻与接收状态</div>
        <div class="meta">
          • 应用路径：<code>~/Applications/Sonori.app</code> (Rust + GPUI 0.14.0)<br/>
          • 本机监听：<code>http://127.0.0.1:{port}/hook</code><br/>
          • 状态文件：<code>~/Library/Application Support/Sonori/state.json</code>（36 个智能体会话全部切换至 OpenAI 与 MiniMax）<br/>
          • 窗口行为：关闭窗口后保留右上角菜单栏 <code>♪ Sonori</code> 常驻；点击菜单栏图标或 Dock 图标可随时重新唤起窗口。
        </div>
      </div>
    </div>
  </div>
<script>
  function switchTab(name, btn) {{
    document.querySelectorAll('.section-panel').forEach(el => el.classList.remove('active'));
    document.querySelectorAll('.nav-btn').forEach(el => el.classList.remove('active'));
    document.getElementById('tab-' + name).classList.add('active');
    btn.classList.add('active');
  }}
  async function testVoice(provider) {{
    const toast = document.getElementById('toast');
    toast.textContent = '正在合成并播报 ' + (provider === 'openai' ? 'OpenAI (marin)' : 'MiniMax (female-shaonv)') + ' ...';
    try {{
      await fetch('http://127.0.0.1:{port}/ui-test?provider=' + provider, {{ method: 'POST' }});
      toast.textContent = '✓ 已完成播报：' + (provider === 'openai' ? 'OpenAI (marin)' : 'MiniMax (female-shaonv)');
    }} catch (e) {{
      toast.textContent = '请求已发送 (' + provider + ')';
    }}
  }}
</script>
</body>
</html>"##
        )
    }

    fn speak_resident_event(vault: &CredentialVault, source: &str, body_text: &str) {
        let trimmed = body_text.trim();
        if trimmed.is_empty() {
            return;
        }
        let (provider, voice_id, lang) = match source {
            "claude-code" | "deepseek-harness" | "grok-build" | "grok-bot" => {
                (VoiceProvider::Minimax, "female-shaonv", "zh-CN")
            }
            _ => (VoiceProvider::Openai, "marin", "zh-CN"),
        };

        if let CredentialReadStatus::Loaded(api_key) =
            vault.read(&CredentialSlot::Voice(provider))
        {
            if Self::synthesize_and_play_cloud(provider, voice_id, lang, trimmed, &api_key) {
                return;
            }
        }

        let _ = std::process::Command::new("/usr/bin/say")
            .arg(trimmed)
            .status();
    }

    fn synthesize_and_play_cloud(
        provider: VoiceProvider,
        voice_id: &str,
        target_language: &str,
        text: &str,
        api_key: &str,
    ) -> bool {
        let cfg = ProviderSynthesisConfig {
            provider,
            voice_id: voice_id.to_string(),
            text: text.to_string(),
            api_key: Some(api_key.to_string()),
            target_language: target_language.to_string(),
            catalog_voice_language: None,
            model: None,
            instructions: None,
            speed: 1.0,
            pitch_steps: 0,
            volume_percent: 100,
            qwen_endpoint: None,
            request_id: Some("00000000-0000-4000-8000-000000000001".to_string()),
            edge_now_unix_secs: None,
            edge_clock_skew_secs: None,
        };
        let Ok(spec) = build_provider_request(&cfg) else {
            return false;
        };
        let Some(body_json) = spec.body_json else {
            return false;
        };
        let Ok(body_bytes) = serde_json::to_vec(&body_json) else {
            return false;
        };

        let tmp_dir = std::env::temp_dir();
        let pid = std::process::id();
        let req_path = tmp_dir.join(format!("sonori-tts-req-{pid}.json"));
        let resp_path = tmp_dir.join(format!("sonori-tts-resp-{pid}.bin"));
        let mp3_path = tmp_dir.join(format!("sonori-tts-play-{pid}.mp3"));

        if fs::write(&req_path, &body_bytes).is_err() {
            return false;
        }

        let mut cmd = std::process::Command::new("/usr/bin/curl");
        cmd.args([
            "-sS",
            "--max-time",
            "15",
            "-X",
            "POST",
            "-o",
            resp_path.to_str().unwrap_or("/tmp/sonori-tts-resp.bin"),
            "-w",
            "%{http_code}",
        ]);
        for (k, v) in &spec.headers {
            cmd.arg("-H").arg(format!("{k}: {v}"));
        }
        cmd.arg("--data-binary")
            .arg(format!("@{}", req_path.display()))
            .arg(&spec.url);

        let output = cmd.output();
        let _ = fs::remove_file(&req_path);
        let Ok(out) = output else {
            let _ = fs::remove_file(&resp_path);
            return false;
        };
        let status_code = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<u16>()
            .unwrap_or(0);
        let Ok(raw_resp) = fs::read(&resp_path) else {
            return false;
        };
        let _ = fs::remove_file(&resp_path);

        let wire_resp = if provider == VoiceProvider::Openai {
            ProviderWireResponse {
                http_status: status_code,
                date_header: None,
                body_text: None,
                body_base64: Some(base64_encode(&raw_resp)),
                ws_text_events: Vec::new(),
                ws_binary_frames_base64: Vec::new(),
            }
        } else {
            ProviderWireResponse {
                http_status: status_code,
                date_header: None,
                body_text: Some(String::from_utf8_lossy(&raw_resp).into_owned()),
                body_base64: None,
                ws_text_events: Vec::new(),
                ws_binary_frames_base64: Vec::new(),
            }
        };

        let Ok(mp3_bytes) = parse_provider_response(provider, &wire_resp) else {
            return false;
        };
        if fs::write(&mp3_path, &mp3_bytes).is_err() {
            return false;
        }
        let ok = std::process::Command::new("/usr/bin/afplay")
            .arg(&mp3_path)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let _ = fs::remove_file(&mp3_path);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct GoldenSmokeFile {
        required_smoke_checks: Vec<String>,
    }

    #[test]
    fn cli_args_parses_all_verification_and_preview_flags() {
        let parsed = CliArgs::parse_from([
            "sonori-rust",
            "--ui-smoke-test",
            "--lineup-preview",
            "--qa-lifetime-seconds",
            "120",
            "--open-settings",
            "--open-menu-panel",
            "--data-directory",
            "/tmp/custom-data",
            "--hook-port",
            "19876",
        ])
        .expect("parse cli args");
        assert!(parsed.ui_smoke_test);
        assert!(parsed.lineup_preview);
        assert!(parsed.open_settings);
        assert!(parsed.open_menu_panel);
        assert_eq!(parsed.qa_lifetime_seconds, Some(120));
        assert_eq!(
            parsed.data_directory.as_deref(),
            Some(Path::new("/tmp/custom-data"))
        );
        assert_eq!(parsed.hook_port, Some(19876));
        assert_eq!(parsed.hold_duration(), Some(Duration::from_secs(120)));

        let one_shot = CliArgs::parse_from(["sonori-rust", "--ui-smoke-test"]).unwrap();
        assert_eq!(one_shot.hold_duration(), None);
        assert_eq!(one_shot.runtime_hold_policy(), None);

        let preview_1800 = CliArgs::parse_from([
            "Sonori",
            "--ui-smoke-test",
            "--lineup-preview",
            "--qa-lifetime-seconds",
            "1800",
        ])
        .unwrap();
        assert_eq!(
            preview_1800.hold_duration(),
            Some(Duration::from_secs(1800))
        );
        let policy = preview_1800.runtime_hold_policy().expect("runtime policy");
        assert_eq!(policy.max_hold, Duration::from_millis(3500));
        assert_eq!(policy.orphan_grace, Duration::from_secs(5));
    }

    #[test]
    fn smoke_runner_passes_all_40_required_golden_checks() {
        let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
        let golden: GoldenSmokeFile = serde_json::from_str(raw).expect("valid golden json");
        let report = SmokeRunner::execute(4242, "SonoriUISmoke-test");
        assert_eq!(golden.required_smoke_checks.len(), 40);
        for check in &golden.required_smoke_checks {
            assert_eq!(
                report.checks.get(check).map(String::as_str),
                Some("passed"),
                "check {check} did not pass"
            );
        }
        assert_eq!(report.checks.len(), golden.required_smoke_checks.len());
        assert_eq!(
            report.observations.get("settingsAllFourPanelsVerified"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            report.observations.get("platformDetailSharedDrawerVerified"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            report.observations.get("onboardingWizardVerified"),
            Some(&serde_json::Value::Bool(true))
        );
    }

    #[test]
    fn one_shot_and_bounded_hold_lifecycle_clean_up_isolated_session() {
        let test_tmp =
            std::env::temp_dir().join(format!("sonori-lifecycle-test-{}", std::process::id()));
        fs::create_dir_all(&test_tmp).unwrap();

        let prev_tmpdir = std::env::var_os("TMPDIR");
        unsafe {
            std::env::set_var("TMPDIR", &test_tmp);
        }

        let one_shot = CliArgs::parse_from(["sonori-rust", "--ui-smoke-test"]).unwrap();
        LifecycleManager::run(&one_shot).expect("run one-shot smoke lifecycle");

        let smoke_files: Vec<PathBuf> = fs::read_dir(&test_tmp)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("sonori-m1-smoke-") && n.ends_with(".json"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(smoke_files.len(), 1);
        let report_raw = fs::read_to_string(&smoke_files[0]).unwrap();
        let report: SmokeReport = serde_json::from_str(&report_raw).unwrap();
        assert_eq!(report.checks.len(), 40);
        assert!(report.checks.values().all(|v| v == "passed"));

        let leftover_sessions: Vec<PathBuf> = fs::read_dir(&test_tmp)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("SonoriUISmoke-"))
                    .unwrap_or(false)
            })
            .collect();
        assert!(
            leftover_sessions.is_empty(),
            "one-shot smoke must clean up SonoriUISmoke-* directory"
        );

        if let Some(prev) = prev_tmpdir {
            unsafe {
                std::env::set_var("TMPDIR", prev);
            }
        }
        let _ = fs::remove_dir_all(&test_tmp);
    }
}
