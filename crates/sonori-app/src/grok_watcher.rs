use crate::runtime::RuntimeEvent;
use crate::source_watchers::{
    check_real_dir, coalesce_wakeups, emit_state, should_stop, start_fs_watcher, unix_now_secs,
    watch_missing_or_invalid_dir, SourceRunState, WatchMode,
};
use sonori_contract::IngestEvent;
use sonori_ingest::{classify_grok_bot_blob, GrokBotBlobKind, GrokBotFeed, MAX_GROK_BOT_BLOB_BYTES};
use sonori_macos_sys::open_relpath_regular_file_nofollow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

const GROK_LABEL: &str = "缓存目录";

#[derive(Debug, Clone, PartialEq, Eq)]
struct BlobStamp { modified: Option<SystemTime>, len: u64 }

fn read_bounded_blob(target_dir: &Path, home_base: Option<&Path>, name: &str) -> Option<Vec<u8>> {
    let anchor = home_base.unwrap_or(target_dir);
    let full = target_dir.join(name);
    let rel = full.strip_prefix(anchor).ok()?;
    let file = open_relpath_regular_file_nofollow(anchor, rel).ok()?;
    let mut bytes = Vec::new();
    file.take((MAX_GROK_BOT_BLOB_BYTES + 1) as u64).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= MAX_GROK_BOT_BLOB_BYTES).then_some(bytes)
}

fn scan_grok_blobs(target_dir: &Path, home_base: Option<&Path>, feed: &mut GrokBotFeed, stamps: &mut BTreeMap<String, BlobStamp>, is_baseline: bool) -> Vec<IngestEvent> {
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
        if read_bounded_blob(target_dir, home_base, &name).is_some_and(|b| feed.ingest_roster_blob(&account, &b).is_ok()) {
            stamps.insert(name, stamp);
        }
    }
    let now_secs = unix_now_secs();
    let mut out_events = Vec::new();
    for (name, account, bot, stamp) in transcripts {
        if let Some(Ok(mut events)) = read_bounded_blob(target_dir, home_base, &name).map(|b| feed.ingest_transcript_blob(&account, &bot, &b, now_secs)) {
            if feed.rosters.get(&account).is_some_and(|r| r.contains_key(&bot)) { stamps.insert(name, stamp); }
            if !is_baseline { out_events.append(&mut events); }
        }
    }
    if !is_baseline { out_events.sort_by(|a, b| a.occurred_at_secs.cmp(&b.occurred_at_secs).then_with(|| a.report_id.cmp(&b.report_id))); }
    out_events
}

pub(crate) fn run_watcher_loop(
    target_dir: &Path, home_base: Option<&Path>, epoch: u64, enable_ms: i64,
    rt: &crate::source_watchers::WatcherRuntime<'_>,
) {
    let (mut mode, mut feed, mut stamps, mut last) = (WatchMode::None, None::<GrokBotFeed>, BTreeMap::new(), None);
    let target = crate::source_watchers::WatchTarget {
        platform_id: "grok-bot",
        target_dir,
        home_base,
        label: GROK_LABEL,
        epoch,
    };
    while !should_stop(rt.stop, rt.global) {
        match check_real_dir(target_dir, home_base, GROK_LABEL) {
            Err(invalid_detail) => {
                (feed, _) = (None, stamps.clear());
                if watch_missing_or_invalid_dir(&target, invalid_detail, &mut mode, &mut last, rt.wake_tx, rt.tx) { continue; }
            }
            Ok(()) if !matches!(mode, WatchMode::Target(_)) => {
                mode.clear();
                match start_fs_watcher(target_dir, rt.wake_tx) {
                    Ok(w) => {
                        if check_real_dir(target_dir, home_base, GROK_LABEL).is_err() { drop(w); continue; }
                        let mut new_feed = GrokBotFeed::new(enable_ms, "local:default");
                        let _ = scan_grok_blobs(target_dir, home_base, &mut new_feed, &mut stamps, true);
                        (feed, mode) = (Some(new_feed), WatchMode::Target(w));
                        emit_state(rt.tx, "grok-bot", epoch, &mut last, SourceRunState::Ready);
                    }
                    Err(detail) => emit_state(rt.tx, "grok-bot", epoch, &mut last, SourceRunState::Failed { detail }),
                }
            }
            Ok(()) => if let Some(active_feed) = feed.as_mut() {
                let events = scan_grok_blobs(target_dir, home_base, active_feed, &mut stamps, false);
                if !events.is_empty() { let _ = rt.tx.send(RuntimeEvent::SourceIngest { platform_id: "grok-bot".to_string(), epoch, events }); }
            },
        }
        if should_stop(rt.stop, rt.global) { break; }
        match rt.wake_rx.recv() { Ok(()) if coalesce_wakeups(rt.wake_rx, rt.stop, rt.global) => {} _ => break }
    }
    mode.clear();
}
