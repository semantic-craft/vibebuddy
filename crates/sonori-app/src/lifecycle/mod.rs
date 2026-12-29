pub mod cli;
pub mod smoke;

use crate::bootstrap::StateBootstrap;
use cli::{CliArgs, RuntimeHoldPolicy};
use crate::runtime::{AsyncResidentRuntime, AsyncResidentRuntimeConfig};
use crate::session::LiveHostSession;
use smoke::SmokeRunner;
use sonori_contract::{CoreReducer, ShellWindowId};
use sonori_domain::CoreState;
use sonori_macos_sys::{NativeEventLoopBridge, VerificationSession};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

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
        Self::run_with_temp_root(args, &std::env::temp_dir())
    }

    pub(crate) fn run_with_temp_root(args: &CliArgs, temp_root: &Path) -> Result<(), String> {
        if args.version_json {
            let state = CoreState::default();
            let snap = state.snapshot();
            let json = serde_json::to_string(&snap).map_err(|e| e.to_string())?;
            println!("{json}");
            return Ok(());
        }

        let pid = std::process::id();

        let mut session = if args.is_isolated() {
            Some(VerificationSession::acquire_and_recover(
                temp_root,
                pid,
                args.data_directory.as_deref(),
            )?)
        } else {
            None
        };

        if args.onboarding_preview {
            let _ = NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
        }

        if args.ui_smoke_test && !args.hook_preview {
            let domain = session.as_ref().map(|s| s.domain.as_str()).unwrap_or("");
            let report = SmokeRunner::execute(pid, domain);
            SmokeRunner::write_report_atomically(temp_root, &report)?;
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
            Self::run_resident_loop(args, hold_policy)?;
        }

        if let Some(mut s) = session.take() {
            s.cleanup()?;
        }
        Ok(())
    }

    fn run_resident_loop(
        args: &CliArgs,
        hold_policy: Option<RuntimeHoldPolicy>,
    ) -> Result<(), String> {
        let mut core = CoreState::default();
        let state_json_path = if let Some(dir) = &args.data_directory {
            Some(dir.join("state.json"))
        } else if !args.is_isolated() {
            StateBootstrap::default_resident_state_path()
        } else {
            None
        };
        let load_error = state_json_path
            .as_ref()
            .and_then(|path| StateBootstrap::load_from_path_if_exists(path, &mut core).err());

        let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
            is_isolated: args.is_isolated(),
            hook_port: args.hook_port,
            hook_token_file: args.hook_token_file.clone(),
            data_directory: args.data_directory.clone(),
            preview_mode: args.hook_preview || args.lineup_preview || args.onboarding_preview,
            source_preferences: core.settings.preferences.clone(),
            auto_check_updates: core.settings.playback.auto_check_updates,
        });

        let mut host = LiveHostSession::new(core, runtime, state_json_path);
        host.set_persistence_error(load_error);
        if args.lineup_preview || args.open_lineup {
            host.open_window(ShellWindowId::Lineup);
        }
        if args.onboarding_preview {
            host.open_window(ShellWindowId::Onboarding);
        }
        if args.open_settings {
            host.open_window(ShellWindowId::Settings);
        }
        if args.open_menu_panel {
            host.open_window(ShellWindowId::MenuPanelPreview);
        }

        let is_main_thread = unsafe { pthread_main_np() == 1 };
        let headless_hold = std::env::var_os("SONORI_HEADLESS_HOLD").is_some();
        let launcher_ppid = unsafe { getppid() };
        let start = Instant::now();
        let mut orphan_since: Option<Instant> = None;
        let mut opened_delayed_lineup = false;
        let open_lineup_after = args
            .open_lineup_after_secs
            .map(|s| Duration::from_secs_f64(s.max(0.0)));

        while !TERMINATE_REQUESTED.load(Ordering::SeqCst) {
            let _ = host.drain_runtime_events();
            if let Some(delay) = open_lineup_after {
                if !opened_delayed_lineup && start.elapsed() >= delay {
                    opened_delayed_lineup = true;
                    host.open_window(ShellWindowId::Lineup);
                }
            }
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
            if is_main_thread && !headless_hold {
                let _ = NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(50));
            } else {
                thread::sleep(Duration::from_millis(50));
            }
        }

        host.shutdown();
        Ok(())
    }
}
