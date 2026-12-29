use crate::messages::{EventSender, RuntimeEvent, SourceRunState};
use sonori_ingest::has_symlink_component;
use sonori_macos_sys::MacosFsEventWatcher;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COALESCE_QUIET_MS: u64 = 15;
const COALESCE_MAX_MS: u64 = 60;

pub(crate) enum WatchMode {
    None,
    Ancestor(PathBuf, MacosFsEventWatcher),
    Target(MacosFsEventWatcher),
}
impl WatchMode {
    pub(crate) fn clear(&mut self) {
        if let Self::Ancestor(_, w) | Self::Target(w) = std::mem::replace(self, Self::None) {
            drop(w);
        }
    }
}

pub(crate) fn should_stop(stop: &AtomicBool, global: &AtomicBool) -> bool {
    stop.load(Ordering::SeqCst) || global.load(Ordering::SeqCst)
}
pub(crate) fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
pub(crate) fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub(crate) fn send_status(tx: &EventSender, platform_id: &str, epoch: u64, state: SourceRunState) {
    let _ = tx.send(RuntimeEvent::SourceStatusUpdated {
        platform_id: platform_id.to_string(),
        epoch,
        state,
    });
}
pub(crate) fn emit_state(
    tx: &EventSender,
    platform_id: &str,
    epoch: u64,
    last: &mut Option<SourceRunState>,
    state: SourceRunState,
) {
    if last.as_ref() == Some(&state) {
        return;
    }
    *last = Some(state.clone());
    send_status(tx, platform_id, epoch, state);
}
pub(crate) fn check_real_dir(
    target_dir: &Path,
    home_base: Option<&Path>,
    label: &str,
) -> Result<(), Option<String>> {
    if home_base
        .is_some_and(|base| target_dir.starts_with(base) && has_symlink_component(base, target_dir))
    {
        return Err(Some(format!("{label}路径包含符号链接")));
    }
    match fs::symlink_metadata(target_dir) {
        Err(err) if err.kind() == ErrorKind::NotFound => Err(None),
        Err(err) => Err(Some(format!("无法读取{label}: {err}"))),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            Err(Some(format!("{label}无效（不能为符号链接）")))
        }
        Ok(_) => Ok(()),
    }
}
pub(crate) fn find_non_symlink_ancestor<'a>(
    target_dir: &'a Path,
    home_base: Option<&Path>,
) -> Option<&'a Path> {
    target_dir.ancestors().skip(1).find(|p| {
        !home_base.is_some_and(|base| p.starts_with(base) && has_symlink_component(base, p))
            && fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir())
    })
}
pub(crate) fn start_fs_watcher(
    path: &Path,
    wake_tx: &mpsc::SyncSender<()>,
) -> Result<MacosFsEventWatcher, String> {
    let tx = wake_tx.clone();
    MacosFsEventWatcher::start(path, move || {
        let _ = tx.try_send(());
    })
}
pub(crate) fn coalesce_wakeups(
    rx: &mpsc::Receiver<()>,
    stop: &AtomicBool,
    global: &AtomicBool,
) -> bool {
    let deadline = Instant::now() + Duration::from_millis(COALESCE_MAX_MS);
    loop {
        if should_stop(stop, global) {
            return false;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            while rx.try_recv().is_ok() {}
            return !should_stop(stop, global);
        }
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
        .or_else(|| {
            ancestor
                .is_none()
                .then(|| "无法定位上级目录进行监听".to_string())
        })
        .map_or_else(
            || SourceRunState::MissingSource {
                detail: format!("{}不存在", target.label),
            },
            |detail| SourceRunState::Failed { detail },
        );
    emit_state(tx, target.platform_id, target.epoch, last, state);
    match ancestor {
        None => {
            mode.clear();
            false
        }
        Some(anc) if !matches!(&*mode, WatchMode::Ancestor(cur, _) if cur.as_path() == anc) => {
            mode.clear();
            match start_fs_watcher(anc, wake_tx) {
                Ok(w) => {
                    *mode = WatchMode::Ancestor(anc.to_path_buf(), w);
                    check_real_dir(target.target_dir, target.home_base, target.label).is_ok()
                }
                Err(detail) => {
                    emit_state(
                        tx,
                        target.platform_id,
                        target.epoch,
                        last,
                        SourceRunState::Failed { detail },
                    );
                    false
                }
            }
        }
        Some(_) => false,
    }
}
