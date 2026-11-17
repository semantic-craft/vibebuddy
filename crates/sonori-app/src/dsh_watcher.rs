use crate::runtime::RuntimeEvent;
use crate::source_watchers::{
    check_real_dir, coalesce_wakeups, emit_state, should_stop, start_fs_watcher, unix_now_secs,
    watch_missing_or_invalid_dir, SourceRunState, WatchMode,
};
use sonori_contract::IngestEvent;
use sonori_ingest::{has_symlink_component, DshNodeZstdHelper, DshSessionFeed, IngestError};
use sonori_macos_sys::open_relpath_regular_file_nofollow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const DSH_LABEL: &str = "会话目录";
const DSH_MAX_DIR_DEPTH: usize = 3;
const DSH_SUFFIX: &str = ".v4.jsonl.zstd";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DshFileStamp { dev: u64, ino: u64, len: u64, mtime_sec: i64, mtime_nsec: i64 }
struct DiscoveredDshFile { key: String, rel_from_anchor: PathBuf, stat_stamp: DshFileStamp }

fn file_stamp_from_meta(meta: &fs::Metadata) -> DshFileStamp {
    #[cfg(unix)]
    { use std::os::unix::fs::MetadataExt; DshFileStamp { dev: meta.dev(), ino: meta.ino(), len: meta.len(), mtime_sec: meta.mtime(), mtime_nsec: meta.mtime_nsec() } }
    #[cfg(not(unix))]
    { DshFileStamp { dev: 0, ino: 0, len: meta.len(), mtime_sec: 0, mtime_nsec: 0 } }
}
fn collect_dsh_files_inner(anchor: &Path, root: &Path, dir: &Path, home_base: Option<&Path>, depth: usize, out: &mut Vec<DiscoveredDshFile>) {
    let Ok(entries) = fs::read_dir(dir) else { return; };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue; };
        let path = dir.join(&name);
        let Ok(meta) = fs::symlink_metadata(&path) else { continue; };
        if meta.file_type().is_symlink() { continue; }
        if meta.is_dir() && depth < DSH_MAX_DIR_DEPTH && !home_base.is_some_and(|b| path.starts_with(b) && has_symlink_component(b, &path)) {
            collect_dsh_files_inner(anchor, root, &path, home_base, depth + 1, out);
        } else if meta.is_file() && name.ends_with(DSH_SUFFIX) {
            if let Ok(rel) = path.strip_prefix(anchor) {
                let key = path.strip_prefix(root).ok().and_then(|p| p.to_str()).map(str::to_string).unwrap_or_else(|| path.to_string_lossy().into_owned());
                out.push(DiscoveredDshFile { key, rel_from_anchor: rel.to_path_buf(), stat_stamp: file_stamp_from_meta(&meta) });
            }
        }
    }
}
fn collect_dsh_files(anchor: &Path, root: &Path, home_base: Option<&Path>) -> Vec<DiscoveredDshFile> {
    let mut out = Vec::new(); collect_dsh_files_inner(anchor, root, root, home_base, 0, &mut out); out.sort_by(|a, b| a.key.cmp(&b.key)); out
}
fn open_verified_file(anchor: &Path, rel: &Path) -> Option<(fs::File, DshFileStamp)> {
    let file = open_relpath_regular_file_nofollow(anchor, rel).ok()?; let meta = file.metadata().ok()?; meta.is_file().then(|| (file, file_stamp_from_meta(&meta)))
}
fn baseline_dsh_files(target_dir: &Path, home_base: Option<&Path>, feed: &mut DshSessionFeed, stamps: &mut BTreeMap<String, DshFileStamp>) {
    stamps.clear();
    let anchor = home_base.unwrap_or(target_dir);
    for item in collect_dsh_files(anchor, target_dir, home_base) {
        let Some((_, stamp)) = open_verified_file(anchor, &item.rel_from_anchor) else { continue; };
        if feed.record_baseline_with_id(&item.key, usize::try_from(stamp.len).unwrap_or(usize::MAX), Some((stamp.dev, stamp.ino))).is_ok() { stamps.insert(item.key, stamp); }
    }
}
struct DshIngestSession<'a> {
    feed: &'a mut DshSessionFeed,
    helper: &'a mut Option<DshNodeZstdHelper>,
    respawned: &'a mut bool,
    out_events: &'a mut Vec<IngestEvent>,
    fatal_err: &'a mut Option<String>,
}

fn ingest_file_with_respawn(
    node_bin: &Path, file_key: &str, stamp: DshFileStamp, file: &mut fs::File, now_secs: i64,
    sess: &mut DshIngestSession<'_>,
) -> Result<(), IngestError> {
    sess.feed.ingest_zstd_reader_into(file_key, Some((stamp.dev, stamp.ino)), file, now_secs, sess.out_events, |frame| {
        let mut res = match sess.helper.as_mut() {
            Some(h) => h.decompress_frame(frame),
            None => { *sess.fatal_err = Some("解压运行时未就绪".into()); return Err(IngestError::ZstdInvalidFrame("node_helper_died")); }
        };
        if res.is_err() && sess.helper.as_mut().is_some_and(DshNodeZstdHelper::is_dead) {
            *sess.helper = None;
            if *sess.respawned { *sess.fatal_err = Some("解压运行时意外退出".into()); return res; }
            *sess.respawned = true;
            match DshNodeZstdHelper::spawn(node_bin) {
                Ok(mut new_h) => {
                    res = new_h.decompress_frame(frame);
                    let dead = res.is_err() && new_h.is_dead();
                    *sess.helper = if dead {
                        *sess.fatal_err = Some("解压运行时意外退出".into());
                        None
                    } else {
                        Some(new_h)
                    };
                }
                Err(detail) => *sess.fatal_err = Some(detail),
            }
        }
        res
    })
}
fn scan_dsh_files(
    target_dir: &Path, home_base: Option<&Path>, node_bin: &Path,
    feed: &mut DshSessionFeed, helper: &mut Option<DshNodeZstdHelper>, stamps: &mut BTreeMap<String, DshFileStamp>,
) -> (Vec<IngestEvent>, Option<String>) {
    let anchor = home_base.unwrap_or(target_dir);
    let files = collect_dsh_files(anchor, target_dir, home_base);
    let present: BTreeSet<String> = files.iter().map(|f| f.key.clone()).collect();
    let removed: Vec<String> = stamps.keys().filter(|k| !present.contains(*k)).cloned().collect();
    for key in removed { stamps.remove(&key); feed.remove_file_state(&key); }
    let (now_secs, mut out_events, mut respawned) = (unix_now_secs(), Vec::new(), false);
    for item in files {
        let prev = stamps.get(&item.key).copied();
        if prev == Some(item.stat_stamp) { continue; }
        let Some((mut file, actual)) = open_verified_file(anchor, &item.rel_from_anchor) else { continue; };
        if prev == Some(actual) { stamps.insert(item.key, actual); continue; }
        let inode_changed = feed.sync_file_id(&item.key, (actual.dev, actual.ino));
        if !inode_changed && prev.is_some_and(|p| actual.len < p.len) && feed.file_offset(&item.key) == Some(0) {
            feed.reset_file_state(&item.key, usize::try_from(actual.len).unwrap_or(usize::MAX), Some((actual.dev, actual.ino)));
        }
        let mut fatal_err = None;
        let mut sess = DshIngestSession {
            feed,
            helper,
            respawned: &mut respawned,
            out_events: &mut out_events,
            fatal_err: &mut fatal_err,
        };
        let res = ingest_file_with_respawn(node_bin, &item.key, actual, &mut file, now_secs, &mut sess);
        if fatal_err.is_some() { return (out_events, fatal_err); }
        if !matches!(res, Err(IngestError::DshTooManySessions)) { stamps.insert(item.key, actual); }
    }
    (out_events, None)
}
pub(crate) fn run_watcher_loop(
    target_dir: &Path, home_base: Option<&Path>, node_bin: &Path, epoch: u64, enable_ms: i64,
    rt: &crate::source_watchers::WatcherRuntime<'_>,
) {
    let (mut mode, mut feed, mut helper, mut stamps, mut last) = (WatchMode::None, None::<DshSessionFeed>, None::<DshNodeZstdHelper>, BTreeMap::new(), None);
    let target = crate::source_watchers::WatchTarget {
        platform_id: "deepseek-harness",
        target_dir,
        home_base,
        label: DSH_LABEL,
        epoch,
    };
    while !should_stop(rt.stop, rt.global) {
        match check_real_dir(target_dir, home_base, DSH_LABEL) {
            Err(invalid_detail) => {
                (feed, helper) = (None, None); stamps.clear();
                if watch_missing_or_invalid_dir(&target, invalid_detail, &mut mode, &mut last, rt.wake_tx, rt.tx) { continue; }
            }
            Ok(()) if feed.is_none() => {
                let target_ready = if matches!(mode, WatchMode::Target(_)) { Ok(true) } else {
                    mode.clear();
                    start_fs_watcher(target_dir, rt.wake_tx).map(|w| if check_real_dir(target_dir, home_base, DSH_LABEL).is_err() { drop(w); false } else { mode = WatchMode::Target(w); true })
                };
                match target_ready {
                    Ok(false) => continue,
                    Ok(true) => match DshNodeZstdHelper::spawn(node_bin) {
                        Ok(h) => {
                            let mut new_feed = DshSessionFeed::new(enable_ms, "local:default");
                            baseline_dsh_files(target_dir, home_base, &mut new_feed, &mut stamps);
                            (feed, helper) = (Some(new_feed), Some(h));
                            emit_state(rt.tx, "deepseek-harness", epoch, &mut last, SourceRunState::Ready);
                        }
                        Err(detail) => { (feed, helper) = (None, None); stamps.clear(); emit_state(rt.tx, "deepseek-harness", epoch, &mut last, SourceRunState::Failed { detail }); }
                    },
                    Err(detail) => emit_state(rt.tx, "deepseek-harness", epoch, &mut last, SourceRunState::Failed { detail }),
                }
            }
            Ok(()) => if let Some(active_feed) = feed.as_mut() {
                let (mut events, fatal_err) = scan_dsh_files(target_dir, home_base, node_bin, active_feed, &mut helper, &mut stamps);
                if !events.is_empty() {
                    events.sort_by(|a, b| a.occurred_at_secs.cmp(&b.occurred_at_secs).then_with(|| a.report_id.cmp(&b.report_id)));
                    let _ = rt.tx.send(RuntimeEvent::SourceIngest { platform_id: "deepseek-harness".into(), epoch, events });
                }
                if let Some(detail) = fatal_err { (feed, helper) = (None, None); stamps.clear(); emit_state(rt.tx, "deepseek-harness", epoch, &mut last, SourceRunState::Failed { detail }); }
            },
        }
        if should_stop(rt.stop, rt.global) || !matches!(rt.wake_rx.recv(), Ok(()) if coalesce_wakeups(rt.wake_rx, rt.stop, rt.global)) { break; }
    }
    drop(helper); mode.clear();
}
