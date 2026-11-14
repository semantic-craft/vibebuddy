use crate::runtime::RuntimeEvent;
use crate::source_watchers::SourceRunState;
use sonori_contract::IngestEvent;
use sonori_ingest::{classify_grok_bot_blob, has_symlink_component, GrokBotBlobKind, GrokBotFeed, MAX_GROK_BOT_BLOB_BYTES};
use sonori_macos_sys::{open_child_regular_file_nofollow, MacosFsEventWatcher};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COALESCE_QUIET_MS: u64 = 15;
const COALESCE_MAX_MS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
struct BlobStamp { modified: Option<SystemTime>, len: u64 }

enum WatchMode { None, Ancestor(PathBuf, MacosFsEventWatcher), Target(MacosFsEventWatcher) }

impl WatchMode {
    fn clear(&mut self) {
        if let Self::Ancestor(_, w) | Self::Target(w) = std::mem::replace(self, Self::None) { drop(w); }
    }
}

pub(crate) struct GrokBotWatcherHandle {
    pub(crate) epoch: u64,
    stop: Arc<AtomicBool>,
    wake_tx: mpsc::SyncSender<()>,
    join: Option<JoinHandle<()>>,
}

impl GrokBotWatcherHandle {
    pub(crate) fn start(target_dir: PathBuf, home_base: Option<PathBuf>, epoch: u64, global_shutdown: Arc<AtomicBool>, event_tx: mpsc::Sender<RuntimeEvent>) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let (t_stop, t_wake, enable_ms, t_tx) = (Arc::clone(&stop), wake_tx.clone(), unix_now_ms(), event_tx.clone());
        match thread::Builder::new().name(format!("sonori-grok-watcher-{epoch}")).spawn(move || {
            run_watcher_loop(&target_dir, home_base.as_deref(), epoch, enable_ms, &t_stop, &global_shutdown, &t_wake, &wake_rx, &t_tx);
        }) {
            Ok(handle) => Some(Self { epoch, stop, wake_tx, join: Some(handle) }),
            Err(err) => {
                let state = SourceRunState::Failed { detail: format!("无法启动监听线程: {err}") };
                let _ = event_tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: "grok-bot".to_string(), epoch, state });
                None
            }
        }
    }

    pub(crate) fn stop_and_join(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.wake_tx.try_send(());
        if self.join.take().is_some_and(|h| h.join().is_err()) { Err("缓存监听线程异常退出".to_string()) } else { Ok(()) }
    }
}

impl Drop for GrokBotWatcherHandle {
    fn drop(&mut self) {
        if self.join.is_some() { let _ = self.stop_and_join(); }
    }
}

fn should_stop(stop: &AtomicBool, global: &AtomicBool) -> bool { stop.load(Ordering::SeqCst) || global.load(Ordering::SeqCst) }
fn unix_now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }

fn emit_state(tx: &mpsc::Sender<RuntimeEvent>, epoch: u64, last: &mut Option<SourceRunState>, state: SourceRunState) {
    if last.as_ref() == Some(&state) { return; }
    *last = Some(state.clone());
    let _ = tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: "grok-bot".to_string(), epoch, state });
}

fn check_real_dir(target_dir: &Path, home_base: Option<&Path>) -> Result<(), Option<String>> {
    if home_base.is_some_and(|base| target_dir.starts_with(base) && has_symlink_component(base, target_dir)) {
        return Err(Some("缓存目录路径包含符号链接".to_string()));
    }
    match fs::symlink_metadata(target_dir) {
        Err(err) if err.kind() == ErrorKind::NotFound => Err(None),
        Err(err) => Err(Some(format!("无法读取缓存目录: {err}"))),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => Err(Some("缓存目录无效（不能为符号链接）".to_string())),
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

fn read_bounded_blob(target_dir: &Path, name: &str) -> Option<Vec<u8>> {
    let file = open_child_regular_file_nofollow(target_dir, name).ok()?;
    let mut bytes = Vec::new();
    file.take((MAX_GROK_BOT_BLOB_BYTES + 1) as u64).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= MAX_GROK_BOT_BLOB_BYTES).then_some(bytes)
}

fn scan_grok_blobs(target_dir: &Path, feed: &mut GrokBotFeed, stamps: &mut BTreeMap<String, BlobStamp>, is_baseline: bool) -> Vec<IngestEvent> {
    let Ok(entries) = fs::read_dir(target_dir) else { return Vec::new(); };
    let (mut present, mut rosters, mut transcripts) = (BTreeSet::new(), Vec::new(), Vec::new());
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else { continue; };
        let Some(kind) = classify_grok_bot_blob(name) else { continue; };
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue; };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_GROK_BOT_BLOB_BYTES as u64 { continue; }
        let name = name.to_string();
        present.insert(name.clone());
        let stamp = BlobStamp { modified: meta.modified().ok(), len: meta.len() };
        if stamps.get(&name) == Some(&stamp) { continue; }
        match kind {
            GrokBotBlobKind::Roster { account } => rosters.push((name, account, stamp)),
            GrokBotBlobKind::Transcript { account, bot } => transcripts.push((name, account, bot, stamp)),
        }
    }
    stamps.retain(|k, _| present.contains(k));
    rosters.sort_by(|a, b| a.0.cmp(&b.0));
    transcripts.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, account, stamp) in rosters {
        if read_bounded_blob(target_dir, &name).is_some_and(|b| feed.ingest_roster_blob(&account, &b).is_ok()) {
            stamps.insert(name, stamp);
        }
    }
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let mut out_events = Vec::new();
    for (name, account, bot, stamp) in transcripts {
        if let Some(Ok(mut events)) = read_bounded_blob(target_dir, &name).map(|b| feed.ingest_transcript_blob(&account, &bot, &b, now_secs)) {
            if feed.rosters.get(&account).is_some_and(|r| r.contains_key(&bot)) { stamps.insert(name, stamp); }
            if !is_baseline { out_events.append(&mut events); }
        }
    }
    if !is_baseline {
        out_events.sort_by(|a, b| a.occurred_at_secs.cmp(&b.occurred_at_secs).then_with(|| a.report_id.cmp(&b.report_id)));
    }
    out_events
}

fn find_non_symlink_ancestor<'a>(target_dir: &'a Path, home_base: Option<&Path>) -> Option<&'a Path> {
    target_dir.ancestors().skip(1).find(|p| {
        !home_base.is_some_and(|base| p.starts_with(base) && has_symlink_component(base, p))
            && fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir())
    })
}

fn run_watcher_loop(target_dir: &Path, home_base: Option<&Path>, epoch: u64, enable_ms: i64, stop: &AtomicBool, global: &AtomicBool, wake_tx: &mpsc::SyncSender<()>, wake_rx: &mpsc::Receiver<()>, tx: &mpsc::Sender<RuntimeEvent>) {
    let (mut mode, mut feed, mut stamps, mut last) = (WatchMode::None, None::<GrokBotFeed>, BTreeMap::new(), None);
    while !should_stop(stop, global) {
        match check_real_dir(target_dir, home_base) {
            Err(invalid_detail) => {
                (feed, _) = (None, stamps.clear());
                let ancestor = find_non_symlink_ancestor(target_dir, home_base);
                let state = invalid_detail
                    .or_else(|| ancestor.is_none().then(|| "无法定位上级目录进行监听".to_string()))
                    .map_or_else(|| SourceRunState::MissingSource { detail: "缓存目录不存在".to_string() }, |detail| SourceRunState::Failed { detail });
                emit_state(tx, epoch, &mut last, state);
                match ancestor {
                    None => mode.clear(),
                    Some(anc_path) if !matches!(&mode, WatchMode::Ancestor(cur, _) if cur.as_path() == anc_path) => {
                        mode.clear();
                        match start_fs_watcher(anc_path, wake_tx) {
                            Ok(w) => {
                                mode = WatchMode::Ancestor(anc_path.to_path_buf(), w);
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
                    Ok(w) => {
                        if check_real_dir(target_dir, home_base).is_err() { drop(w); continue; }
                        let mut new_feed = GrokBotFeed::new(enable_ms, "local:default");
                        let _ = scan_grok_blobs(target_dir, &mut new_feed, &mut stamps, true);
                        (feed, mode) = (Some(new_feed), WatchMode::Target(w));
                        emit_state(tx, epoch, &mut last, SourceRunState::Ready);
                    }
                    Err(detail) => emit_state(tx, epoch, &mut last, SourceRunState::Failed { detail }),
                }
            }
            Ok(()) => if let Some(active_feed) = feed.as_mut() {
                let events = scan_grok_blobs(target_dir, active_feed, &mut stamps, false);
                if !events.is_empty() { let _ = tx.send(RuntimeEvent::SourceIngest { platform_id: "grok-bot".to_string(), epoch, events }); }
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
