mod dsh_watcher;
mod herdr_watcher;
mod watcher;

use crate::messages::EventSender;
pub use crate::messages::SourceRunState;
use watcher::{send_status, unix_now_ms, WatcherRuntime};
use sonori_contract::SourcePreferences;
use sonori_domain::is_platform_id_enabled;
use sonori_macos_sys::WakeSender;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

pub(crate) const MANAGED_WATCHER_PLATFORMS: [&str; 2] = ["deepseek-harness", "herdr"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceRootsOverride { pub dsh_sessions_dir: Option<PathBuf>, pub herdr_socket_path: Option<PathBuf> }
pub(super) enum SourceCoordinatorCommand { Reconcile, Shutdown }
pub(super) struct SourceCoordinatorState {
    prefs: SourcePreferences,
    epochs: BTreeMap<String, u64>,
}

impl SourceCoordinatorState {
    pub(super) fn new(prefs: SourcePreferences) -> Self {
        let epochs = MANAGED_WATCHER_PLATFORMS.into_iter().map(|id| (id.to_string(), 1)).collect();
        Self { prefs, epochs }
    }

    pub(super) fn preferences_snapshot(&self) -> SourcePreferences {
        self.prefs.clone()
    }

    fn subscription(&self, platform_id: &str) -> (bool, u64) {
        (is_platform_id_enabled(platform_id, &self.prefs), self.epoch(platform_id))
    }

    pub(super) fn epoch(&self, platform_id: &str) -> u64 {
        self.epochs.get(platform_id).copied().unwrap_or(0)
    }

    pub(super) fn update(&mut self, prefs: SourcePreferences) -> BTreeSet<String> {
        let mut transitioned = BTreeSet::new();
        for platform_id in MANAGED_WATCHER_PLATFORMS {
            if is_platform_id_enabled(platform_id, &self.prefs) != is_platform_id_enabled(platform_id, &prefs) {
                let epoch = self.epochs.entry(platform_id.to_string()).or_insert(0);
                *epoch = epoch.saturating_add(1);
                transitioned.insert(platform_id.to_string());
            }
        }
        self.prefs = prefs;
        transitioned
    }
}

enum TargetResolution { Unmanaged, Managed { dir: PathBuf, home_base: Option<PathBuf> }, Unavailable(String) }

struct SourceWatcherHandle { epoch: u64, stop: Arc<AtomicBool>, wake_tx: mpsc::SyncSender<()>, stop_waker: Arc<Mutex<Option<WakeSender>>>, join: Option<JoinHandle<()>> }
impl SourceWatcherHandle {
    fn start(
        platform_id: &'static str, thread_name: String, epoch: u64, event_tx: EventSender,
        runner: impl FnOnce(Arc<AtomicBool>, mpsc::SyncSender<()>, mpsc::Receiver<()>, Arc<Mutex<Option<WakeSender>>>) + Send + 'static,
    ) -> Option<Self> {
        let (stop, (wake_tx, wake_rx)) = (Arc::new(AtomicBool::new(false)), mpsc::sync_channel(1));
        let stop_waker = Arc::new(Mutex::new(None));
        let (t_stop, t_wake, t_waker) = (Arc::clone(&stop), wake_tx.clone(), Arc::clone(&stop_waker));
        match thread::Builder::new().name(thread_name).spawn(move || runner(t_stop, t_wake, wake_rx, t_waker)) {
            Ok(handle) => Some(Self { epoch, stop, wake_tx, stop_waker, join: Some(handle) }),
            Err(err) => { send_status(&event_tx, platform_id, epoch, SourceRunState::Failed { detail: format!("无法启动监听线程: {err}") }); None }
        }
    }
    fn stop_and_join(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.wake_tx.try_send(());
        if let Ok(guard) = self.stop_waker.lock() {
            if let Some(waker) = guard.as_ref() {
                waker.wake();
            }
        }
        if self.join.take().is_some_and(|h| h.join().is_err()) { Err("监听线程异常退出".to_string()) } else { Ok(()) }
    }
}
impl Drop for SourceWatcherHandle { fn drop(&mut self) { if self.join.is_some() { let _ = self.stop_and_join(); } } }

pub fn is_platform_watcher_managed(platform_id: &str, is_isolated: bool, roots: &SourceRootsOverride) -> bool {
    match platform_id {
        "deepseek-harness" => !is_isolated || roots.dsh_sessions_dir.is_some(),
        "herdr" => !is_isolated || roots.herdr_socket_path.is_some(),
        _ => false,
    }
}
fn resolve_home_target(is_isolated: bool, override_dir: Option<&PathBuf>, rel: &[&str]) -> TargetResolution {
    if let Some(dir) = override_dir { return TargetResolution::Managed { dir: dir.clone(), home_base: None }; }
    if is_isolated { return TargetResolution::Unmanaged; }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return TargetResolution::Unavailable("无法定位主目录".to_string()); };
    TargetResolution::Managed { dir: rel.iter().fold(home.clone(), |p, s| p.join(s)), home_base: Some(home) }
}
fn resolve_target(platform_id: &str, is_isolated: bool, roots: &SourceRootsOverride) -> TargetResolution {
    match platform_id {
        "deepseek-harness" => resolve_home_target(is_isolated, roots.dsh_sessions_dir.as_ref(), &[".dsh", "sessions"]),
        "herdr" => resolve_home_target(is_isolated, roots.herdr_socket_path.as_ref(), &[".config", "herdr", "herdr.sock"]),
        _ => TargetResolution::Unmanaged,
    }
}
pub(super) fn spawn_source_watch_coordinator(
    shutdown: Arc<AtomicBool>, is_isolated: bool, roots: SourceRootsOverride,
    state: Arc<Mutex<SourceCoordinatorState>>, coord_rx: mpsc::Receiver<SourceCoordinatorCommand>, tx: impl Into<EventSender>,
) -> std::io::Result<JoinHandle<()>> {
    let tx: EventSender = tx.into();
    thread::Builder::new().name("sonori-source-coordinator".to_string()).spawn(move || {
        let mut active: BTreeMap<&'static str, SourceWatcherHandle> = BTreeMap::new();
        loop {
            for pid in MANAGED_WATCHER_PLATFORMS { reconcile_platform(pid, &shutdown, is_isolated, &roots, &state, &tx, &mut active); }
            if shutdown.load(Ordering::SeqCst) || !matches!(coord_rx.recv(), Ok(SourceCoordinatorCommand::Reconcile)) { break; }
        }
        for pid in MANAGED_WATCHER_PLATFORMS { stop_platform(pid, &mut active, &tx); }
    })
}
fn stop_platform(platform_id: &str, active: &mut BTreeMap<&'static str, SourceWatcherHandle>, tx: &EventSender) {
    if let Some(mut handle) = active.remove(platform_id) {
        if let Err(detail) = handle.stop_and_join() { send_status(tx, platform_id, handle.epoch, SourceRunState::Failed { detail }); }
    }
}
fn reconcile_platform(
    platform_id: &'static str, shutdown: &Arc<AtomicBool>, is_isolated: bool, roots: &SourceRootsOverride,
    state: &Arc<Mutex<SourceCoordinatorState>>, tx: &EventSender, active: &mut BTreeMap<&'static str, SourceWatcherHandle>,
) {
    let (enabled, epoch) = state.lock().map(|s| s.subscription(platform_id)).unwrap_or((false, 0));
    if shutdown.load(Ordering::SeqCst) || !enabled {
        stop_platform(platform_id, active, tx);
        if !enabled && is_platform_watcher_managed(platform_id, is_isolated, roots) { send_status(tx, platform_id, epoch, SourceRunState::Disabled); }
        return;
    }
    match resolve_target(platform_id, is_isolated, roots) {
        TargetResolution::Unmanaged => stop_platform(platform_id, active, tx),
        TargetResolution::Unavailable(detail) => { stop_platform(platform_id, active, tx); send_status(tx, platform_id, epoch, SourceRunState::MissingSource { detail }); }
        TargetResolution::Managed { dir, home_base } => {
            if active.get(platform_id).is_some_and(|h| h.epoch == epoch) { return; }
            stop_platform(platform_id, active, tx);
            send_status(tx, platform_id, epoch, SourceRunState::Starting);
            let (enable_ms, g_shutdown, event_tx) = (unix_now_ms(), Arc::clone(shutdown), tx.clone());
            let name = match platform_id {
                "deepseek-harness" => format!("sonori-dsh-watcher-{epoch}"),
                "herdr" => format!("sonori-herdr-watcher-{epoch}"),
                _ => format!("sonori-source-watcher-{epoch}"),
            };
            if let Some(h) = SourceWatcherHandle::start(platform_id, name, epoch, tx.clone(), move |stop, wake_tx, wake_rx, stop_waker| {
                let rt = WatcherRuntime {
                    stop: &stop,
                    global: &g_shutdown,
                    wake_tx: &wake_tx,
                    wake_rx: &wake_rx,
                    tx: &event_tx,
                };
                match platform_id {
                    "deepseek-harness" => {
                        dsh_watcher::run_watcher_loop(&dir, home_base.as_deref(), epoch, enable_ms, &rt);
                    }
                    "herdr" => herdr_watcher::run_watcher_loop(&dir, home_base.as_deref(), epoch, &stop, &g_shutdown, &stop_waker, &event_tx),
                    _ => {}
                }
            }) { active.insert(platform_id, h); }
        }
    }
}
