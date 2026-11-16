use crate::{dsh_watcher, grok_watcher, herdr_watcher};
use crate::runtime::{EventSender, RuntimeEvent};
use sonori_contract::SourcePreferences;
use sonori_domain::is_platform_id_enabled;
use sonori_ingest::{has_symlink_component, DEFAULT_DSH_NODE_BIN};
use sonori_macos_sys::{MacosFsEventWatcher, WakeSender};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COALESCE_QUIET_MS: u64 = 15;
const COALESCE_MAX_MS: u64 = 60;
pub(crate) const MANAGED_WATCHER_PLATFORMS: [&str; 3] = ["grok-bot", "deepseek-harness", "herdr"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceRootsOverride { pub grok_bot_dir: Option<PathBuf>, pub dsh_sessions_dir: Option<PathBuf>, pub dsh_node_bin: Option<PathBuf>, pub herdr_socket_path: Option<PathBuf> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceRunState { Disabled, Starting, Ready, MissingSource { detail: String }, Disconnected { detail: String }, Failed { detail: String } }
pub(crate) enum SourceCoordinatorCommand { Reconcile, Shutdown }
pub(crate) struct SourceCoordinatorState { pub(crate) prefs: SourcePreferences, pub(crate) epochs: BTreeMap<String, u64> }
enum TargetResolution { Unmanaged, Managed { dir: PathBuf, home_base: Option<PathBuf>, node_bin: Option<PathBuf> }, Unavailable(String) }

pub(crate) enum WatchMode { None, Ancestor(PathBuf, MacosFsEventWatcher), Target(MacosFsEventWatcher) }
impl WatchMode {
    pub(crate) fn clear(&mut self) { if let Self::Ancestor(_, w) | Self::Target(w) = std::mem::replace(self, Self::None) { drop(w); } }
}

pub(crate) struct SourceWatcherHandle { pub(crate) epoch: u64, stop: Arc<AtomicBool>, wake_tx: mpsc::SyncSender<()>, stop_waker: Arc<Mutex<Option<WakeSender>>>, join: Option<JoinHandle<()>> }
impl SourceWatcherHandle {
    pub(crate) fn start(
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
    pub(crate) fn stop_and_join(&mut self) -> Result<(), String> {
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
        "grok-bot" => !is_isolated || roots.grok_bot_dir.is_some(),
        "deepseek-harness" => !is_isolated || roots.dsh_sessions_dir.is_some(),
        "herdr" => !is_isolated || roots.herdr_socket_path.is_some(),
        _ => false,
    }
}
pub(crate) fn should_stop(stop: &AtomicBool, global: &AtomicBool) -> bool { stop.load(Ordering::SeqCst) || global.load(Ordering::SeqCst) }
pub(crate) fn unix_now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }
pub(crate) fn unix_now_secs() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64 }
fn send_status(tx: &EventSender, platform_id: &str, epoch: u64, state: SourceRunState) {
    let _ = tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: platform_id.to_string(), epoch, state });
}
pub(crate) fn emit_state(tx: &EventSender, platform_id: &str, epoch: u64, last: &mut Option<SourceRunState>, state: SourceRunState) {
    if last.as_ref() == Some(&state) { return; }
    *last = Some(state.clone());
    send_status(tx, platform_id, epoch, state);
}
pub(crate) fn check_real_dir(target_dir: &Path, home_base: Option<&Path>, label: &str) -> Result<(), Option<String>> {
    if home_base.is_some_and(|base| target_dir.starts_with(base) && has_symlink_component(base, target_dir)) {
        return Err(Some(format!("{label}路径包含符号链接")));
    }
    match fs::symlink_metadata(target_dir) {
        Err(err) if err.kind() == ErrorKind::NotFound => Err(None),
        Err(err) => Err(Some(format!("无法读取{label}: {err}"))),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => Err(Some(format!("{label}无效（不能为符号链接）"))),
        Ok(_) => Ok(()),
    }
}
pub(crate) fn find_non_symlink_ancestor<'a>(target_dir: &'a Path, home_base: Option<&Path>) -> Option<&'a Path> {
    target_dir.ancestors().skip(1).find(|p| {
        !home_base.is_some_and(|base| p.starts_with(base) && has_symlink_component(base, p))
            && fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir())
    })
}
pub(crate) fn start_fs_watcher(path: &Path, wake_tx: &mpsc::SyncSender<()>) -> Result<MacosFsEventWatcher, String> {
    let tx = wake_tx.clone();
    MacosFsEventWatcher::start(path, move || { let _ = tx.try_send(()); })
}
pub(crate) fn coalesce_wakeups(rx: &mpsc::Receiver<()>, stop: &AtomicBool, global: &AtomicBool) -> bool {
    let deadline = Instant::now() + Duration::from_millis(COALESCE_MAX_MS);
    loop {
        if should_stop(stop, global) { return false; }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() { while rx.try_recv().is_ok() {} return !should_stop(stop, global); }
        match rx.recv_timeout(rem.min(Duration::from_millis(COALESCE_QUIET_MS))) {
            Ok(()) => continue,
            Err(mpsc::RecvTimeoutError::Timeout) => return !should_stop(stop, global),
            Err(mpsc::RecvTimeoutError::Disconnected) => return false,
        }
    }
}

pub(crate) struct WatchTarget<'a> {
    pub(crate) platform_id: &'a str,
    pub(crate) target_dir: &'a Path,
    pub(crate) home_base: Option<&'a Path>,
    pub(crate) label: &'a str,
    pub(crate) epoch: u64,
}

pub(crate) struct WatcherRuntime<'a> {
    pub(crate) stop: &'a AtomicBool,
    pub(crate) global: &'a AtomicBool,
    pub(crate) wake_tx: &'a mpsc::SyncSender<()>,
    pub(crate) wake_rx: &'a mpsc::Receiver<()>,
    pub(crate) tx: &'a EventSender,
}

pub(crate) fn watch_missing_or_invalid_dir(
    target: &WatchTarget<'_>,
    invalid_detail: Option<String>,
    mode: &mut WatchMode,
    last: &mut Option<SourceRunState>,
    wake_tx: &mpsc::SyncSender<()>,
    tx: &EventSender,
) -> bool {
    let ancestor = find_non_symlink_ancestor(target.target_dir, target.home_base);
    let state = invalid_detail
        .or_else(|| ancestor.is_none().then(|| "无法定位上级目录进行监听".to_string()))
        .map_or_else(|| SourceRunState::MissingSource { detail: format!("{}不存在", target.label) }, |detail| SourceRunState::Failed { detail });
    emit_state(tx, target.platform_id, target.epoch, last, state);
    match ancestor {
        None => { mode.clear(); false }
        Some(anc) if !matches!(&*mode, WatchMode::Ancestor(cur, _) if cur.as_path() == anc) => {
            mode.clear();
            match start_fs_watcher(anc, wake_tx) {
                Ok(w) => { *mode = WatchMode::Ancestor(anc.to_path_buf(), w); check_real_dir(target.target_dir, target.home_base, target.label).is_ok() }
                Err(detail) => { emit_state(tx, target.platform_id, target.epoch, last, SourceRunState::Failed { detail }); false }
            }
        }
        Some(_) => false,
    }
}
fn resolve_home_target(is_isolated: bool, override_dir: Option<&PathBuf>, rel: &[&str], node_bin: Option<PathBuf>) -> TargetResolution {
    if let Some(dir) = override_dir { return TargetResolution::Managed { dir: dir.clone(), home_base: None, node_bin }; }
    if is_isolated { return TargetResolution::Unmanaged; }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return TargetResolution::Unavailable("无法定位主目录".to_string()); };
    TargetResolution::Managed { dir: rel.iter().fold(home.clone(), |p, s| p.join(s)), home_base: Some(home), node_bin }
}
fn resolve_target(platform_id: &str, is_isolated: bool, roots: &SourceRootsOverride) -> TargetResolution {
    match platform_id {
        "grok-bot" => resolve_home_target(is_isolated, roots.grok_bot_dir.as_ref(), &["Library", "Application Support", "Grok Bot", "sand-client-persistence"], None),
        "deepseek-harness" => resolve_home_target(is_isolated, roots.dsh_sessions_dir.as_ref(), &[".dsh", "sessions"], Some(roots.dsh_node_bin.clone().unwrap_or_else(|| PathBuf::from(DEFAULT_DSH_NODE_BIN)))),
        "herdr" => resolve_home_target(is_isolated, roots.herdr_socket_path.as_ref(), &[".config", "herdr", "herdr.sock"], None),
        _ => TargetResolution::Unmanaged,
    }
}
pub(crate) fn spawn_source_watch_coordinator(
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
    let (enabled, epoch) = state.lock().map(|s| (is_platform_id_enabled(platform_id, &s.prefs), s.epochs.get(platform_id).copied().unwrap_or(0))).unwrap_or((false, 0));
    if shutdown.load(Ordering::SeqCst) || !enabled {
        stop_platform(platform_id, active, tx);
        if !enabled && is_platform_watcher_managed(platform_id, is_isolated, roots) { send_status(tx, platform_id, epoch, SourceRunState::Disabled); }
        return;
    }
    match resolve_target(platform_id, is_isolated, roots) {
        TargetResolution::Unmanaged => stop_platform(platform_id, active, tx),
        TargetResolution::Unavailable(detail) => { stop_platform(platform_id, active, tx); send_status(tx, platform_id, epoch, SourceRunState::MissingSource { detail }); }
        TargetResolution::Managed { dir, home_base, node_bin } => {
            if active.get(platform_id).is_some_and(|h| h.epoch == epoch) { return; }
            stop_platform(platform_id, active, tx);
            send_status(tx, platform_id, epoch, SourceRunState::Starting);
            let (enable_ms, g_shutdown, event_tx) = (unix_now_ms(), Arc::clone(shutdown), tx.clone());
            let name = match platform_id {
                "grok-bot" => format!("sonori-grok-watcher-{epoch}"),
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
                    "grok-bot" => grok_watcher::run_watcher_loop(&dir, home_base.as_deref(), epoch, enable_ms, &rt),
                    "deepseek-harness" => {
                        let nb = node_bin.unwrap_or_else(|| PathBuf::from(DEFAULT_DSH_NODE_BIN));
                        dsh_watcher::run_watcher_loop(&dir, home_base.as_deref(), &nb, epoch, enable_ms, &rt);
                    }
                    "herdr" => herdr_watcher::run_watcher_loop(&dir, home_base.as_deref(), epoch, &stop, &g_shutdown, &stop_waker, &event_tx),
                    _ => {}
                }
            }) { active.insert(platform_id, h); }
        }
    }
}
