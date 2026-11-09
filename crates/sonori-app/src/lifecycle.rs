use crate::bootstrap::StateBootstrap;
use crate::cli::{CliArgs, RuntimeHoldPolicy};
use crate::runtime::{AsyncResidentRuntime, AsyncResidentRuntimeConfig, RuntimeEvent};
use crate::session::LiveHostSession;
use crate::smoke::SmokeRunner;
use sonori_contract::{
    CoreReducer, DomainCommand, ProviderConnectionState, SpeechErrorCode,
};
use sonori_domain::CoreState;
use sonori_macos_sys::{HostShellMachine, NativeEventLoopBridge, VerificationSession};
use sonori_ui::brand::MenuBarState;
use sonori_ui::lineup_wall::{bind_lineup_wall_keys, LineupWindowController};
use sonori_ui::menu_panel::{
    bind_menu_panel_keys, CapsuleWindowController, MenuBarPopupController, TrayMount,
};
use sonori_ui::onboarding_view::{bind_onboarding_view_keys, OnboardingWindowController};
use sonori_ui::settings_view::{
    bind_settings_view_keys, SettingsViewState, SettingsWindowController,
};
use sonori_ui::theme::Theme;
use sonori_ui::{LineupPreviewFixture, OnboardingBannerMode, UiShellProjection};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(crate) static TERMINATE_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_termination_signal(_sig: std::ffi::c_int) {
    TERMINATE_REQUESTED.store(true, Ordering::SeqCst);
}

unsafe extern "C" {
    fn signal(
        sig: std::ffi::c_int,
        handler: extern "C" fn(std::ffi::c_int),
    ) -> usize;
    fn getppid() -> i32;
    fn pthread_main_np() -> std::ffi::c_int;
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

        let hold_policy = args.runtime_hold_policy();
        let wants_resident =
            !args.is_isolated() && std::env::var_os("SONORI_NO_RESIDENT_LOOP").is_none();

        if hold_policy.is_some() || wants_resident {
            TERMINATE_REQUESTED.store(false, Ordering::SeqCst);
            unsafe {
                signal(SIGTERM, handle_termination_signal);
                signal(SIGINT, handle_termination_signal);
            }
            let is_main_thread = unsafe { pthread_main_np() == 1 };
            let headless_hold = std::env::var_os("SONORI_HEADLESS_HOLD").is_some();

            if is_main_thread && !headless_hold {
                Self::run_gpui_event_loop(args, hold_policy, &mut session)?;
            } else {
                Self::run_headless_hold_loop(args, hold_policy)?;
            }
        }

        if let Some(mut s) = session.take() {
            s.cleanup()?;
        }
        Ok(())
    }

    fn run_headless_hold_loop(
        args: &CliArgs,
        hold_policy: Option<RuntimeHoldPolicy>,
    ) -> Result<(), String> {
        let mut runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
            is_isolated: args.is_isolated(),
            hook_port: args.hook_port,
            hook_token_file: args.hook_token_file.clone(),
            data_directory: args.data_directory.clone(),
            preview_mode: args.hook_preview || args.lineup_preview || args.onboarding_preview,
            source_preferences: sonori_contract::SourcePreferences::default(),
        });

        let launcher_ppid = unsafe { getppid() };
        let start = Instant::now();
        let mut orphan_since: Option<Instant> = None;

        while !TERMINATE_REQUESTED.load(Ordering::SeqCst) {
            let _ = runtime.drain_events();
            if let Some(policy) = hold_policy {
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
            }
            thread::sleep(Duration::from_millis(50));
        }
        runtime.shutdown();
        Ok(())
    }

    fn run_gpui_event_loop(
        args: &CliArgs,
        hold_policy: Option<RuntimeHoldPolicy>,
        session: &mut Option<VerificationSession>,
    ) -> Result<(), String> {
        let args_cloned = args.clone();
        let shared_session = Arc::new(Mutex::new(session.take()));
        let shared_session_for_loop = Arc::clone(&shared_session);
        let launcher_ppid = unsafe { getppid() };

        gpui_kit::application()
            .with_quit_mode(gpui_kit::QuitMode::Explicit)
            .run(move |cx: &mut gpui_kit::App| {
                unsafe {
                    signal(SIGTERM, handle_termination_signal);
                    signal(SIGINT, handle_termination_signal);
                }
                gpui_kit::init(cx);
                Theme::sync_system_appearance(None, cx);
                bind_menu_panel_keys(cx);
                bind_lineup_wall_keys(cx);
                bind_settings_view_keys(cx);
                bind_onboarding_view_keys(cx);

                let mut core = CoreState::default();
                let mut shell = UiShellProjection::default();
                if args_cloned.lineup_preview {
                    shell.lineup_preview = Some(LineupPreviewFixture::seed());
                }
                if args_cloned.onboarding_preview {
                    shell.onboarding_wizard.banner_mode = OnboardingBannerMode::UiSmokeTest;
                }

                let state_json_path = if let Some(dir) = &args_cloned.data_directory {
                    Some(dir.join("state.json"))
                } else if !args_cloned.is_isolated() {
                    StateBootstrap::default_resident_state_path()
                } else {
                    None
                };
                if let Some(path) = &state_json_path {
                    let _ =
                        StateBootstrap::load_from_path_if_exists(path, &mut core, &mut shell);
                }
                if shell.lineup_preview.is_none() {
                    StateBootstrap::ensure_lineup_populated(&core, &mut shell);
                }

                let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
                    is_isolated: args_cloned.is_isolated(),
                    hook_port: args_cloned.hook_port,
                    hook_token_file: args_cloned.hook_token_file.clone(),
                    data_directory: args_cloned.data_directory.clone(),
                    preview_mode: args_cloned.hook_preview
                        || args_cloned.lineup_preview
                        || args_cloned.onboarding_preview,
                    source_preferences: core.settings.preferences.clone(),
                });

                let host_rc = Rc::new(RefCell::new(LiveHostSession {
                    core,
                    shell,
                    machine: HostShellMachine::default(),
                    settings_view_state: SettingsViewState::default(),
                    copied_onboarding_prompt: false,
                    lineup_ctrl: LineupWindowController::new(),
                    settings_ctrl: SettingsWindowController::new(),
                    onboarding_ctrl: OnboardingWindowController::new(),
                    popup_ctrl: MenuBarPopupController::new(),
                    capsule_ctrl: CapsuleWindowController::new(),
                    tray: None,
                    runtime,
                    state_json_path,
                }));

                let host_for_tray = Rc::clone(&host_rc);
                if let Ok(tray) = TrayMount::install(
                    MenuBarState::Quiet,
                    0,
                    true,
                    move |cx| {
                        let h = Rc::clone(&host_for_tray);
                        host_for_tray.borrow_mut().toggle_menu_popup(&h, cx);
                    },
                    cx,
                ) {
                    host_rc.borrow_mut().tray = Some(tray);
                }

                {
                    let h = Rc::clone(&host_rc);
                    let mut guard = host_rc.borrow_mut();
                    if args_cloned.lineup_preview || args_cloned.open_lineup {
                        guard.open_lineup(&h, cx);
                    }
                    if args_cloned.onboarding_preview {
                        guard.open_onboarding(&h, cx);
                    }
                    if args_cloned.open_settings {
                        guard.open_settings(&h, cx);
                    }
                    if args_cloned.open_menu_panel {
                        guard.toggle_menu_popup(&h, cx);
                    }
                }

                let host_for_timer = Rc::clone(&host_rc);
                let session_for_timer = Arc::clone(&shared_session_for_loop);
                let start = Instant::now();
                let open_lineup_after = args_cloned
                    .open_lineup_after_secs
                    .map(|s| Duration::from_secs_f64(s.max(0.0)));

                cx.spawn(async move |cx| {
                    let mut orphan_since: Option<Instant> = None;
                    let mut opened_delayed_lineup = false;

                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(50))
                            .await;

                        let mut should_exit = TERMINATE_REQUESTED.load(Ordering::SeqCst);
                        if let Some(policy) = hold_policy {
                            if start.elapsed() >= policy.max_hold {
                                should_exit = true;
                            }
                            let current_ppid = unsafe { getppid() };
                            if current_ppid != launcher_ppid {
                                if policy.orphan_grace.is_zero() {
                                    should_exit = true;
                                } else {
                                    let since = orphan_since.get_or_insert_with(Instant::now);
                                    if since.elapsed() >= policy.orphan_grace {
                                        should_exit = true;
                                    }
                                }
                            }
                        }

                        let open_delayed_now = if let Some(delay) = open_lineup_after {
                            if !opened_delayed_lineup && start.elapsed() >= delay {
                                opened_delayed_lineup = true;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };

                        cx.update(|cx| {
                            if should_exit {
                                host_for_timer.borrow_mut().close_all(cx);
                                if let Some(mut s) = session_for_timer.lock().unwrap().take() {
                                    let _ = s.cleanup();
                                }
                                std::process::exit(0);
                            }

                            if open_delayed_now {
                                let h = Rc::clone(&host_for_timer);
                                host_for_timer.borrow_mut().open_lineup(&h, cx);
                            }

                            let events = host_for_timer.borrow().runtime.drain_events();
                            if !events.is_empty() {
                                let mut guard = host_for_timer.borrow_mut();
                                let now_secs = SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_secs() as i64;
                                for ev in events {
                                    match ev {
                                        RuntimeEvent::HookIngest(ingest_events) => {
                                            for ingest in ingest_events {
                                                let effects = guard.core.apply(
                                                    DomainCommand::Ingest(ingest),
                                                    now_secs,
                                                );
                                                guard.apply_domain_effects(effects, cx);
                                            }
                                        }
                                        RuntimeEvent::CredentialStatusUpdated {
                                            provider,
                                            connected,
                                            error,
                                        } => {
                                            let st = if connected {
                                                ProviderConnectionState::Verified {
                                                    env_managed: false,
                                                }
                                            } else if error.is_some() {
                                                ProviderConnectionState::TestFailed {
                                                    reason: SpeechErrorCode::Credentials,
                                                    env_managed: false,
                                                }
                                            } else {
                                                ProviderConnectionState::NotConnected
                                            };
                                            guard
                                                .shell
                                                .settings_state
                                                .voices
                                                .provider_states
                                                .insert(provider, st);
                                        }
                                        RuntimeEvent::PlaybackTransition(tr) => {
                                            let effects = guard
                                                .core
                                                .apply(DomainCommand::Playback(tr), now_secs);
                                            guard.apply_domain_effects(effects, cx);
                                        }
                                    }
                                }
                                guard.sync_all_views(cx);
                            }
                        });
                    }
                })
                .detach();
            });

        if let Some(leftover) = shared_session.lock().unwrap().take() {
            *session = Some(leftover);
        }
        Ok(())
    }
}
