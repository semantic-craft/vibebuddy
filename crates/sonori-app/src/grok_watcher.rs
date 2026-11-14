use crate::runtime::RuntimeEvent;
use crate::source_watchers::SourceRunState;
use sonori_contract::IngestEvent;
use sonori_ingest::{classify_grok_bot_blob, has_symlink_component, GrokBotBlobKind, GrokBotFeed, MAX_GROK_BOT_BLOB_BYTES};
use sonori_macos_sys::MacosFsEventWatcher;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COALESCE_QUIET_MS: u64 = 15;
const COALESCE_MAX_MS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
struct BlobStamp {
    modified: Option<SystemTime>,
    len: u64,
}

enum WatchMode {
    None,
    Ancestor(PathBuf, MacosFsEventWatcher),
    Target(MacosFsEventWatcher),
}

impl WatchMode {
    fn clear(&mut self) {
        match std::mem::replace(self, Self::None) {
            Self::None => {}
            Self::Ancestor(_, w) | Self::Target(w) => drop(w),
        }
    }
}

pub(crate) struct GrokBotWatcherHandle {
    pub(crate) epoch: u64,
    stop: Arc<AtomicBool>,
    wake_tx: mpsc::SyncSender<()>,
    join: Option<JoinHandle<()>>,
}

impl GrokBotWatcherHandle {
    pub(crate) fn start(target_dir: PathBuf, home_base: Option<PathBuf>, epoch: u64, global_shutdown: Arc<AtomicBool>, event_tx: mpsc::Sender<RuntimeEvent>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let (thread_stop, thread_wake, enable_ms) = (Arc::clone(&stop), wake_tx.clone(), unix_now_ms());
        let join = thread::Builder::new().name(format!("sonori-grok-watcher-{epoch}")).spawn(move || {
            run_watcher_loop(&target_dir, home_base.as_deref(), epoch, enable_ms, &thread_stop, &global_shutdown, &thread_wake, &wake_rx, &event_tx);
        }).ok();
        Self { epoch, stop, wake_tx, join }
    }

    pub(crate) fn stop_and_join(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.wake_tx.try_send(());
        if let Some(handle) = self.join.take() { let _ = handle.join(); }
    }
}

impl Drop for GrokBotWatcherHandle {
    fn drop(&mut self) { self.stop_and_join(); }
}

fn should_stop(stop: &AtomicBool, global: &AtomicBool) -> bool {
    stop.load(Ordering::SeqCst) || global.load(Ordering::SeqCst)
}

fn unix_now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

fn emit_state(tx: &mpsc::Sender<RuntimeEvent>, epoch: u64, last: &mut Option<SourceRunState>, state: SourceRunState) {
    if last.as_ref() == Some(&state) { return; }
    *last = Some(state.clone());
    let _ = tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: "grok-bot".to_string(), epoch, state });
}

fn check_real_dir(target_dir: &Path, home_base: Option<&Path>) -> Result<(), Option<String>> {
    match fs::symlink_metadata(target_dir) {
        Err(err) if err.kind() == ErrorKind::NotFound => Err(None),
        Err(err) => Err(Some(format!("无法读取缓存目录: {err}"))),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => Err(Some("缓存目录无效（不能为符号链接）".to_string())),
        Ok(_) if home_base.is_some_and(|base| target_dir.starts_with(base) && has_symlink_component(base, target_dir)) => {
            Err(Some("缓存目录路径包含符号链接".to_string()))
        }
        Ok(_) => Ok(()),
    }
}

fn start_fs_watcher(path: &Path, wake_tx: &mpsc::SyncSender<()>) -> Result<MacosFsEventWatcher, String> {
    let tx = wake_tx.clone();
    MacosFsEventWatcher::start(path, move || { let _ = tx.try_send(()); })
}

fn coalesce_wakeups(rx: &mpsc::Receiver<()>, stop: &AtomicBool, global: &AtomicBool) -> bool {
    let deadline = Instant::now() + Duration::from_millis(COALESCE_MAX_MS);
    loop {
        if should_stop(stop, global) { return false; }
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

fn read_bounded_blob(path: &Path) -> Option<Vec<u8>> {
    let bytes = fs::read(path).ok()?;
    (bytes.len() <= MAX_GROK_BOT_BLOB_BYTES).then_some(bytes)
}

fn scan_grok_blobs(target_dir: &Path, feed: &mut GrokBotFeed, stamps: &mut BTreeMap<String, BlobStamp>, is_baseline: bool) -> Vec<IngestEvent> {
    let Ok(entries) = fs::read_dir(target_dir) else { return Vec::new(); };
    let (mut present, mut rosters, mut transcripts) = (BTreeSet::new(), Vec::new(), Vec::new());
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else { continue; };
        let Some(kind) = classify_grok_bot_blob(name) else { continue; };
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue; };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_GROK_BOT_BLOB_BYTES as u64 { continue; }
        let name = name.to_string();
        present.insert(name.clone());
        let stamp = BlobStamp { modified: meta.modified().ok(), len: meta.len() };
        if stamps.get(&name) == Some(&stamp) { continue; }
        match kind {
            GrokBotBlobKind::Roster { account } => rosters.push((name, path, account, stamp)),
            GrokBotBlobKind::Transcript { account, bot } => transcripts.push((name, path, account, bot, stamp)),
        }
    }
    stamps.retain(|k, _| present.contains(k));
    rosters.sort_by(|a, b| a.0.cmp(&b.0));
    transcripts.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path, account, stamp) in rosters {
        if read_bounded_blob(&path).is_some_and(|b| feed.ingest_roster_blob(&account, &b).is_ok()) {
            stamps.insert(name, stamp);
        }
    }
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let mut out_events = Vec::new();
    for (name, path, account, bot, stamp) in transcripts {
        if let Some(Ok(mut events)) = read_bounded_blob(&path).map(|b| feed.ingest_transcript_blob(&account, &bot, &b, now_secs)) {
            stamps.insert(name, stamp);
            if !is_baseline { out_events.append(&mut events); }
        }
    }
    if !is_baseline {
        out_events.sort_by(|a, b| a.occurred_at_secs.cmp(&b.occurred_at_secs).then_with(|| a.report_id.cmp(&b.report_id)));
    }
    out_events
}

fn run_watcher_loop(target_dir: &Path, home_base: Option<&Path>, epoch: u64, enable_ms: i64, stop: &AtomicBool, global: &AtomicBool, wake_tx: &mpsc::SyncSender<()>, wake_rx: &mpsc::Receiver<()>, tx: &mpsc::Sender<RuntimeEvent>) {
    let (mut mode, mut feed, mut stamps, mut last) = (WatchMode::None, None::<GrokBotFeed>, BTreeMap::new(), None);
    while !should_stop(stop, global) {
        match check_real_dir(target_dir, home_base) {
            Err(invalid_detail) => {
                feed = None;
                stamps.clear();
                let (state, anc) = match invalid_detail {
                    None => (SourceRunState::MissingSource { detail: "缓存目录不存在".to_string() }, target_dir.ancestors().find(|p| p.is_dir())),
                    Some(detail) => (SourceRunState::Failed { detail }, target_dir.parent().filter(|p| p.is_dir())),
                };
                emit_state(tx, epoch, &mut last, state);
                match anc {
                    None => {
                        mode.clear();
                        emit_state(tx, epoch, &mut last, SourceRunState::Failed { detail: "无法定位上级目录进行监听".to_string() });
                    }
                    Some(anc_path) if !matches!(&mode, WatchMode::Ancestor(cur, _) if cur.as_path() == anc_path) => {
                        mode.clear();
                        match start_fs_watcher(anc_path, wake_tx) {
                            Ok(watcher) => {
                                mode = WatchMode::Ancestor(anc_path.to_path_buf(), watcher);
                                if check_real_dir(target_dir, home_base).is_ok() { continue; }
                            }
                            Err(detail) => emit_state(tx, epoch, &mut last, SourceRunState::Failed { detail }),
                        }
                    }
                    Some(_) => {}
                }
            }
            Ok(()) if !matches!(mode, WatchMode::Target(_)) => {
                mode.clear();
                match start_fs_watcher(target_dir, wake_tx) {
                    Ok(watcher) => {
                        let mut new_feed = GrokBotFeed::new(enable_ms, "local:default");
                        let _ = scan_grok_blobs(target_dir, &mut new_feed, &mut stamps, true);
                        feed = Some(new_feed);
                        mode = WatchMode::Target(watcher);
                        emit_state(tx, epoch, &mut last, SourceRunState::Ready);
                    }
                    Err(detail) => emit_state(tx, epoch, &mut last, SourceRunState::Failed { detail }),
                }
            }
            Ok(()) => if let Some(active_feed) = feed.as_mut() {
                let events = scan_grok_blobs(target_dir, active_feed, &mut stamps, false);
                if !events.is_empty() {
                    let _ = tx.send(RuntimeEvent::SourceIngest { platform_id: "grok-bot".to_string(), epoch, events });
                }
            }
        }
        if should_stop(stop, global) { break; }
        match wake_rx.recv() {
            Ok(()) if coalesce_wakeups(wake_rx, stop, global) => {}
            _ => break,
        }
    }
    mode.clear();
}
