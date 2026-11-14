use crate::runtime::RuntimeEvent;
use crate::source_watchers::{
    check_real_dir, coalesce_wakeups, emit_state, should_stop, start_fs_watcher, unix_now_secs,
    watch_missing_or_invalid_dir, SourceRunState, WatchMode,
};
use sonori_contract::IngestEvent;
use sonori_ingest::{has_symlink_component, DshNodeZstdHelper, DshSessionFeed, IngestError};
use sonori_macos_sys::open_child_regular_file_nofollow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

const DSH_LABEL: &str = "会话目录";
const DSH_MAX_DIR_DEPTH: usize = 3;
const DSH_SUFFIX: &str = ".v4.jsonl.zstd";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DshFileStamp { dev: u64, ino: u64, len: u64 }

struct DiscoveredDshFile { key: String, parent_dir: PathBuf, file_name: String, stat_stamp: DshFileStamp }

fn file_stamp_from_meta(meta: &fs::Metadata) -> DshFileStamp {
    #[cfg(unix)]
    { use std::os::unix::fs::MetadataExt; DshFileStamp { dev: meta.dev(), ino: meta.ino(), len: meta.len() } }
    #[cfg(not(unix))]
    { DshFileStamp { dev: 0, ino: 0, len: meta.len() } }
}

fn collect_dsh_files_inner(root: &Path, dir: &Path, home_base: Option<&Path>, depth: usize, out: &mut Vec<DiscoveredDshFile>) {
    let Ok(entries) = fs::read_dir(dir) else { return; };
    for entry in entries.flatten() {
        let file_name_os = entry.file_name();
        let Some(name) = file_name_os.to_str() else { continue; };
        let path = dir.join(name);
        let Ok(meta) = fs::symlink_metadata(&path) else { continue; };
        if meta.file_type().is_symlink() { continue; }
        if meta.is_dir() {
            if depth < DSH_MAX_DIR_DEPTH && !home_base.is_some_and(|base| path.starts_with(base) && has_symlink_component(base, &path)) {
                collect_dsh_files_inner(root, &path, home_base, depth + 1, out);
            }
        } else if meta.is_file() && name.ends_with(DSH_SUFFIX) {
            let key = path.strip_prefix(root).ok().and_then(|p| p.to_str()).map(str::to_string).unwrap_or_else(|| path.to_string_lossy().into_owned());
            out.push(DiscoveredDshFile { key, parent_dir: dir.to_path_buf(), file_name: name.to_string(), stat_stamp: file_stamp_from_meta(&meta) });
        }
    }
}

fn collect_dsh_files(root: &Path, home_base: Option<&Path>) -> Vec<DiscoveredDshFile> {
    let mut out = Vec::new();
    collect_dsh_files_inner(root, root, home_base, 0, &mut out);
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

fn open_verified_file(parent_dir: &Path, file_name: &str) -> Option<(fs::File, DshFileStamp)> {
    let file = open_child_regular_file_nofollow(parent_dir, file_name).ok()?;
    let meta = file.metadata().ok()?;
    meta.is_file().then(|| (file, file_stamp_from_meta(&meta)))
}

fn baseline_dsh_files(target_dir: &Path, home_base: Option<&Path>, feed: &mut DshSessionFeed, stamps: &mut BTreeMap<String, DshFileStamp>) {
    stamps.clear();
    for item in collect_dsh_files(target_dir, home_base) {
        let Some((_, stamp)) = open_verified_file(&item.parent_dir, &item.file_name) else { continue; };
        let baseline_offset = usize::try_from(stamp.len).unwrap_or(usize::MAX);
        if feed.record_baseline_with_id(&item.key, baseline_offset, Some((stamp.dev, stamp.ino))).is_ok() {
            stamps.insert(item.key, stamp);
        }
    }
}

fn ingest_with_helper_respawn(
    node_bin: &Path, file_key: &str, file: &mut fs::File, now_secs: i64,
    feed: &mut DshSessionFeed, helper: &mut Option<DshNodeZstdHelper>, respawned: &mut bool,
) -> Result<Result<Vec<IngestEvent>, IngestError>, String> {
    let first = {
        let h = helper.as_mut().ok_or_else(|| "解压运行时未就绪".to_string())?;
        feed.ingest_zstd_reader(file_key, file, now_secs, |frame| h.decompress_frame(frame))
    };
    if first.is_ok() || !helper.as_mut().is_some_and(DshNodeZstdHelper::is_dead) { return Ok(first); }
    *helper = None;
    if *respawned { return Err("解压运行时意外退出".to_string()); }
    *respawned = true;
    *helper = Some(DshNodeZstdHelper::spawn(node_bin)?);
    let h = helper.as_mut().ok_or_else(|| "解压运行时未就绪".to_string())?;
    let second = feed.ingest_zstd_reader(file_key, file, now_secs, |frame| h.decompress_frame(frame));
    if second.is_err() && helper.as_mut().is_some_and(DshNodeZstdHelper::is_dead) {
        *helper = None;
        return Err("解压运行时意外退出".to_string());
    }
    Ok(second)
}

fn scan_dsh_files(
    target_dir: &Path, home_base: Option<&Path>, node_bin: &Path,
    feed: &mut DshSessionFeed, helper: &mut Option<DshNodeZstdHelper>, stamps: &mut BTreeMap<String, DshFileStamp>,
) -> Result<Vec<IngestEvent>, String> {
    let files = collect_dsh_files(target_dir, home_base);
    let present: BTreeSet<String> = files.iter().map(|f| f.key.clone()).collect();
    let removed: Vec<String> = stamps.keys().filter(|k| !present.contains(*k)).cloned().collect();
    for key in removed { stamps.remove(&key); feed.remove_file_state(&key); }
    let (now_secs, mut out_events, mut respawned) = (unix_now_secs(), Vec::new(), false);
    for item in files {
        let prev_stamp = stamps.get(&item.key).copied();
        if prev_stamp == Some(item.stat_stamp) { continue; }
        let Some((mut file, actual_stamp)) = open_verified_file(&item.parent_dir, &item.file_name) else { continue; };
        if prev_stamp == Some(actual_stamp) { stamps.insert(item.key, actual_stamp); continue; }
        let inode_changed = feed.sync_file_id(&item.key, (actual_stamp.dev, actual_stamp.ino));
        if !inode_changed && prev_stamp.is_some_and(|p| actual_stamp.len < p.len) && feed.file_offset(&item.key) == Some(0) {
            feed.reset_file_state(&item.key, usize::try_from(actual_stamp.len).unwrap_or(usize::MAX), Some((actual_stamp.dev, actual_stamp.ino)));
        }
        match ingest_with_helper_respawn(node_bin, &item.key, &mut file, now_secs, feed, helper, &mut respawned)? {
            Ok(mut events) => { stamps.insert(item.key, actual_stamp); out_events.append(&mut events); }
            Err(IngestError::DshTooManySessions) => {}
            Err(_) => { stamps.insert(item.key, actual_stamp); }
        }
    }
    out_events.sort_by(|a, b| a.occurred_at_secs.cmp(&b.occurred_at_secs).then_with(|| a.report_id.cmp(&b.report_id)));
    Ok(out_events)
}

pub(crate) fn run_watcher_loop(
    target_dir: &Path, home_base: Option<&Path>, node_bin: &Path, epoch: u64, enable_ms: i64,
    stop: &AtomicBool, global: &AtomicBool, wake_tx: &mpsc::SyncSender<()>,
    wake_rx: &mpsc::Receiver<()>, tx: &mpsc::Sender<RuntimeEvent>,
) {
    let (mut mode, mut feed, mut helper, mut stamps, mut last) = (WatchMode::None, None::<DshSessionFeed>, None::<DshNodeZstdHelper>, BTreeMap::new(), None);
    while !should_stop(stop, global) {
        match check_real_dir(target_dir, home_base, DSH_LABEL) {
            Err(invalid_detail) => {
                (feed, helper) = (None, None); stamps.clear();
                if watch_missing_or_invalid_dir("deepseek-harness", target_dir, home_base, DSH_LABEL, epoch, invalid_detail, &mut mode, &mut last, wake_tx, tx) { continue; }
            }
            Ok(()) if !matches!(mode, WatchMode::Target(_)) => {
                mode.clear(); (feed, helper) = (None, None); stamps.clear();
                match start_fs_watcher(target_dir, wake_tx).and_then(|w| {
                    if check_real_dir(target_dir, home_base, DSH_LABEL).is_err() { drop(w); return Ok(None); }
                    mode = WatchMode::Target(w);
                    DshNodeZstdHelper::spawn(node_bin).map(Some)
                }) {
                    Ok(None) => continue,
                    Ok(Some(h)) => {
                        let mut new_feed = DshSessionFeed::new(enable_ms, "local:default");
                        baseline_dsh_files(target_dir, home_base, &mut new_feed, &mut stamps);
                        (feed, helper) = (Some(new_feed), Some(h));
                        emit_state(tx, "deepseek-harness", epoch, &mut last, SourceRunState::Ready);
                    }
                    Err(detail) => emit_state(tx, "deepseek-harness", epoch, &mut last, SourceRunState::Failed { detail }),
                }
            }
            Ok(()) => if let Some(active_feed) = feed.as_mut() {
                match scan_dsh_files(target_dir, home_base, node_bin, active_feed, &mut helper, &mut stamps) {
                    Ok(events) if !events.is_empty() => { let _ = tx.send(RuntimeEvent::SourceIngest { platform_id: "deepseek-harness".to_string(), epoch, events }); }
                    Ok(_) => {}
                    Err(detail) => { (feed, helper) = (None, None); stamps.clear(); emit_state(tx, "deepseek-harness", epoch, &mut last, SourceRunState::Failed { detail }); }
                }
            },
        }
        if should_stop(stop, global) { break; }
        match wake_rx.recv() {
            Ok(()) if coalesce_wakeups(wake_rx, stop, global) => {}
            _ => break,
        }
    }
    drop(helper);
    mode.clear();
}
