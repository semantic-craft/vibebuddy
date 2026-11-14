use crate::dsh::DshSessionFeed;
use crate::dsh_stream::scan_zstd_frame_end_from_reader;
use crate::dsh_zstd_helper::DshNodeZstdHelper;
use crate::types::{IngestError, MAX_DSH_FRAME_BYTES};
use crate::zstd::{
    decompress_zstd_frame, decompress_zstd_frame_with, encode_zstd_raw_frame, scan_zstd_frame_end,
};
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

fn encode_synthetic_compressed_frame(compressed_body: &[u8], with_checksum: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(compressed_body.len() + 16);
    out.extend_from_slice(&0xFD2F_B528u32.to_le_bytes());
    let d: u8 = if with_checksum { 0x20 | 0x04 } else { 0x20 };
    out.push(d);
    out.push(0);
    let header: u32 = ((compressed_body.len() as u32) << 3) | (2 << 1) | 1;
    out.push((header & 0xff) as u8);
    out.push(((header >> 8) & 0xff) as u8);
    out.push(((header >> 16) & 0xff) as u8);
    out.extend_from_slice(compressed_body);
    if with_checksum {
        out.extend_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);
    }
    out
}

struct CountingReader {
    inner: Cursor<Vec<u8>>,
    bytes_read: usize,
}

impl CountingReader {
    fn new(data: Vec<u8>) -> Self {
        Self {
            inner: Cursor::new(data),
            bytes_read: 0,
        }
    }
}

impl Read for CountingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.bytes_read += n;
        Ok(n)
    }
}

impl Seek for CountingReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

#[test]
fn reader_scanner_matches_slice_scanner_and_rejects_bad_frames() {
    let raw = encode_zstd_raw_frame(b"{\"type\":\"session\"}\n", true);
    let comp = encode_synthetic_compressed_frame(&vec![0x5a; 4096], true);
    let mut combined = raw.clone();
    combined.extend_from_slice(&comp);

    let len = combined.len() as u64;
    let mut reader = CountingReader::new(combined.clone());
    assert_eq!(
        scan_zstd_frame_end_from_reader(&mut reader, 0, len),
        Ok(Some(raw.len() as u64))
    );
    assert_eq!(
        scan_zstd_frame_end_from_reader(&mut reader, raw.len() as u64, len),
        Ok(Some(len))
    );
    assert!(
        reader.bytes_read < 64,
        "scanner read {} bytes instead of skipping payloads",
        reader.bytes_read
    );
    assert_eq!(
        scan_zstd_frame_end_from_reader(&mut reader, raw.len() as u64, len - 2),
        Ok(None)
    );
    assert_eq!(
        scan_zstd_frame_end(&combined, raw.len()),
        Ok(Some(combined.len()))
    );

    let mut bad_magic = Cursor::new(vec![0x00, 0x00, 0x00, 0x00, 0x20, 0x00]);
    assert_eq!(
        scan_zstd_frame_end_from_reader(&mut bad_magic, 0, 6),
        Err(IngestError::ZstdInvalidFrame("bad_magic"))
    );

    let mut dict_flag = Cursor::new(vec![0x28, 0xb5, 0x2f, 0xfd, 0x21, 0x00]);
    assert_eq!(
        scan_zstd_frame_end_from_reader(&mut dict_flag, 0, 6),
        Err(IngestError::ZstdUnsupportedFrame("dictionary_or_reserved_bit"))
    );

    let mut reserved_block = Cursor::new(vec![0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x00, 0x07, 0x00, 0x00]);
    assert_eq!(
        scan_zstd_frame_end_from_reader(&mut reserved_block, 0, 9),
        Err(IngestError::ZstdInvalidBlock)
    );

    let mut too_large = encode_zstd_raw_frame(&vec![b'x'; MAX_DSH_FRAME_BYTES + 64], false);
    assert_eq!(
        scan_zstd_frame_end(&too_large, 0),
        Err(IngestError::ZstdFrameTooLarge)
    );
    let too_large_len = too_large.len() as u64;
    let mut too_large_cur = Cursor::new(std::mem::take(&mut too_large));
    assert_eq!(
        scan_zstd_frame_end_from_reader(&mut too_large_cur, 0, too_large_len),
        Err(IngestError::ZstdFrameTooLarge)
    );
}

#[test]
fn decompress_without_helper_rejects_compressed_blocks_while_callback_handles_them() {
    let comp = encode_synthetic_compressed_frame(b"compressed-payload", false);
    assert_eq!(
        decompress_zstd_frame(&comp),
        Err(IngestError::ZstdUnsupportedFrame(
            "compressed_block_requires_helper"
        ))
    );
    let out = decompress_zstd_frame_with(&comp, |frame| {
        assert_eq!(frame, comp.as_slice());
        Ok(b"decoded-by-helper".to_vec())
    });
    assert_eq!(out, Ok(b"decoded-by-helper".to_vec()));
}

#[test]
fn stream_reader_skips_historical_compressed_frames_waits_for_partial_and_resets_on_shrink() {
    let f0 = encode_zstd_raw_frame(
        b"{\"type\":\"session\",\"version\":4,\"id\":\"s-stream\",\"cwd\":\"/Users/dev/sonori\"}\n",
        true,
    );
    let f1_hist = encode_synthetic_compressed_frame(&vec![0x11; 8192], true);
    let f2_hist = encode_synthetic_compressed_frame(&vec![0x22; 8192], true);

    let mut file = Vec::new();
    file.extend_from_slice(&f0);
    file.extend_from_slice(&f1_hist);
    file.extend_from_slice(&f2_hist);
    let baseline = file.len();

    let mut feed = DshSessionFeed::new(1000, "local:test");
    feed.record_baseline_with_id("s-stream.v4.jsonl.zstd", baseline, Some((1, 42)))
        .expect("record baseline");

    let live_turn2_jsonl = [
        "{\"type\":\"turn/start\",\"time\":2000,\"data\":{\"turn\":2}}",
        "{\"type\":\"user/message\",\"time\":2100,\"data\":{\"turn\":2,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"流式读取验证\"}]}}}",
        "{\"type\":\"assistant/message\",\"time\":2200,\"data\":{\"turn\":2,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"已完成第二轮流式验证。\"}]}}}",
        "{\"type\":\"turn/end\",\"time\":2300,\"data\":{\"turn\":2,\"reason\":{\"kind\":\"completed\"}}}",
    ]
    .join("\n")
        + "\n";
    let f3_live = encode_synthetic_compressed_frame(b"fake-compressed-turn-2", true);

    let half_cut = f3_live.len() / 2;
    let mut partial = file.clone();
    partial.extend_from_slice(&f3_live[..half_cut]);
    let mut partial_reader = CountingReader::new(partial);
    let mut callback_calls = 0usize;
    let early = feed
        .ingest_zstd_reader("s-stream.v4.jsonl.zstd", &mut partial_reader, 1_792_500_000, |_| {
            callback_calls += 1;
            Ok(Vec::new())
        })
        .expect("partial frame should not error");
    assert!(early.is_empty());
    assert_eq!(callback_calls, 0);
    assert_eq!(feed.file_offset("s-stream.v4.jsonl.zstd"), Some(baseline));
    assert!(
        partial_reader.bytes_read < f0.len() + 64,
        "historical compressed frames must not be read, read {} bytes",
        partial_reader.bytes_read
    );

    file.extend_from_slice(&f3_live);
    let mut full_reader = CountingReader::new(file.clone());
    let events = feed
        .ingest_zstd_reader("s-stream.v4.jsonl.zstd", &mut full_reader, 1_792_500_000, |frame| {
            callback_calls += 1;
            assert_eq!(frame, f3_live.as_slice());
            Ok(live_turn2_jsonl.as_bytes().to_vec())
        })
        .expect("completed frame ingests cleanly");
    assert_eq!(callback_calls, 1);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].body_text, "已完成第二轮流式验证。");
    assert_eq!(feed.file_offset("s-stream.v4.jsonl.zstd"), Some(file.len()));

    assert!(!feed.sync_file_id("s-stream.v4.jsonl.zstd", (1, 42)));

    let mut shrunk = Vec::new();
    shrunk.extend_from_slice(&f0);
    shrunk.extend_from_slice(&f1_hist);
    let shrunk_len = shrunk.len();
    let mut shrunk_reader = Cursor::new(shrunk.clone());
    let after_shrink = feed
        .ingest_zstd_reader("s-stream.v4.jsonl.zstd", &mut shrunk_reader, 1_792_500_010, |_| {
            panic!("historical frame after truncation must not decompress")
        })
        .expect("shrink resets cleanly");
    assert!(after_shrink.is_empty());
    assert_eq!(feed.file_offset("s-stream.v4.jsonl.zstd"), Some(shrunk_len));

    let live_turn3_jsonl = [
        "{\"type\":\"turn/start\",\"time\":3000,\"data\":{\"turn\":3}}",
        "{\"type\":\"assistant/message\",\"time\":3100,\"data\":{\"turn\":3,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"截断重建后的第三轮。\"}]}}}",
        "{\"type\":\"turn/end\",\"time\":3200,\"data\":{\"turn\":3,\"reason\":{\"kind\":\"completed\"}}}",
    ]
    .join("\n")
        + "\n";
    let f4_after_shrink = encode_zstd_raw_frame(live_turn3_jsonl.as_bytes(), true);
    shrunk.extend_from_slice(&f4_after_shrink);
    let mut after_shrink_append = Cursor::new(shrunk);
    let turn3_events = feed
        .ingest_zstd_reader(
            "s-stream.v4.jsonl.zstd",
            &mut after_shrink_append,
            1_792_500_020,
            |_| panic!("raw frame needs no helper"),
        )
        .expect("append after shrink emits");
    assert_eq!(turn3_events.len(), 1);
    assert_eq!(turn3_events[0].body_text, "截断重建后的第三轮。");

    assert!(feed.sync_file_id("s-stream.v4.jsonl.zstd", (1, 99)));
    assert_eq!(feed.file_offset("s-stream.v4.jsonl.zstd"), Some(0));
}

#[test]
fn node_helper_spawn_rejects_missing_and_symlink_paths() {
    let missing = DshNodeZstdHelper::spawn(Path::new("/nonexistent/sonori-dsh-node-missing"));
    assert!(missing.is_err());

    #[cfg(unix)]
    {
        let dir = std::env::temp_dir().join(format!("sonori-node-sym-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let real_bin = dir.join("node-real");
        std::fs::write(&real_bin, b"#!/bin/sh\nexit 0\n").expect("write real bin");
        let sym_bin = dir.join("node-link");
        std::os::unix::fs::symlink(&real_bin, &sym_bin).expect("symlink node");
        let err = DshNodeZstdHelper::spawn(&sym_bin)
            .err()
            .expect("symlink must be rejected");
        assert!(err.contains("符号链接"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn seeded_session_clears_inherited_seed_in_historical_frame_then_skips_remaining_history() {
    let f0 = encode_zstd_raw_frame(
        b"{\"type\":\"session\",\"version\":4,\"id\":\"s-seeded\",\"cwd\":\"/Users/dev/sonori\",\"isSeeded\":true}\n",
        true,
    );
    let f1_end_seed = encode_synthetic_compressed_frame(b"end-seed-compressed", true);
    let f2_hist_skip = encode_synthetic_compressed_frame(b"hist-after-end-seed", true);
    let mut file = Vec::new();
    file.extend_from_slice(&f0);
    file.extend_from_slice(&f1_end_seed);
    file.extend_from_slice(&f2_hist_skip);
    let baseline = file.len();

    let live_turn = [
        "{\"type\":\"turn/start\",\"time\":2000,\"data\":{\"turn\":1}}",
        "{\"type\":\"assistant/message\",\"time\":2100,\"data\":{\"turn\":1,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"种子结束后首轮播报。\"}]}}}",
        "{\"type\":\"turn/end\",\"time\":2200,\"data\":{\"turn\":1,\"reason\":{\"kind\":\"completed\"}}}",
    ]
    .join("\n")
        + "\n";
    let f3_live = encode_zstd_raw_frame(live_turn.as_bytes(), true);
    file.extend_from_slice(&f3_live);

    let mut feed = DshSessionFeed::new(1000, "local:test");
    feed.record_baseline_with_id("s-seeded.v4.jsonl.zstd", baseline, Some((1, 55)))
        .expect("record baseline");
    let mut cur = Cursor::new(file);
    let mut helper_frames = Vec::new();
    let mut emitted = Vec::new();
    feed.ingest_zstd_reader_into(
        "s-seeded.v4.jsonl.zstd",
        Some((1, 55)),
        &mut cur,
        1_792_500_000,
        &mut emitted,
        |frame| {
            helper_frames.push(frame.to_vec());
            Ok(b"{\"type\":\"session/end-seed\",\"time\":1500}\n".to_vec())
        },
    )
    .expect("seeded ingest");
    assert_eq!(helper_frames.len(), 1);
    assert_eq!(helper_frames[0], f1_end_seed);
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].body_text, "种子结束后首轮播报。");
}

#[test]
fn ingest_zstd_reader_into_preserves_frame1_on_frame2_failure_and_skips_corrupt_frame0() {
    let mut feed = DshSessionFeed::new(1000, "local:test");
    let bad_file = encode_synthetic_compressed_frame(b"bad-frame-0", true);
    let mut bad_cur = Cursor::new(bad_file);
    let mut out = Vec::new();
    let err = feed.ingest_zstd_reader_into(
        "corrupt.v4.jsonl.zstd",
        Some((1, 10)),
        &mut bad_cur,
        1_792_500_000,
        &mut out,
        |_| Err(IngestError::ZstdInvalidFrame("node_decompress_failed")),
    );
    assert!(err.is_err());
    assert!(out.is_empty());
    assert!(!feed.files.contains_key("corrupt.v4.jsonl.zstd"));

    let f0 = encode_zstd_raw_frame(
        b"{\"type\":\"session\",\"version\":4,\"id\":\"s-partial\",\"cwd\":\"/Users/dev/sonori\"}\n",
        true,
    );
    let turn1 = [
        "{\"type\":\"turn/start\",\"time\":2000,\"data\":{\"turn\":1}}",
        "{\"type\":\"assistant/message\",\"time\":2100,\"data\":{\"turn\":1,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"第一帧保留事件。\"}]}}}",
        "{\"type\":\"turn/end\",\"time\":2200,\"data\":{\"turn\":1,\"reason\":{\"kind\":\"completed\"}}}",
    ]
    .join("\n")
        + "\n";
    let f1 = encode_zstd_raw_frame(turn1.as_bytes(), true);
    let f2_bad = encode_synthetic_compressed_frame(b"crash-on-frame-2", true);
    let mut combined = Vec::new();
    combined.extend_from_slice(&f0);
    let f1_end = f0.len() + f1.len();
    combined.extend_from_slice(&f1);
    combined.extend_from_slice(&f2_bad);
    let mut cur = Cursor::new(combined);
    let mut partial_out = Vec::new();
    let res = feed.ingest_zstd_reader_into(
        "partial.v4.jsonl.zstd",
        Some((1, 20)),
        &mut cur,
        1_792_500_000,
        &mut partial_out,
        |_| Err(IngestError::ZstdInvalidFrame("node_helper_died")),
    );
    assert!(res.is_err());
    assert_eq!(partial_out.len(), 1);
    assert_eq!(partial_out[0].body_text, "第一帧保留事件。");
    assert_eq!(feed.file_offset("partial.v4.jsonl.zstd"), Some(f1_end));
    assert_eq!(
        feed.files
            .get("partial.v4.jsonl.zstd")
            .and_then(|s| s.file_id),
        Some((1, 20))
    );
}

#[cfg(unix)]
#[test]
fn node_helper_spawn_times_out_cleanly_on_hung_script() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("sonori-node-hung-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let hung_bin = dir.join("node-hung");
    std::fs::write(&hung_bin, b"#!/bin/sh\nexec /bin/sleep 30\n").expect("write hung script");
    std::fs::set_permissions(&hung_bin, std::fs::Permissions::from_mode(0o755))
        .expect("chmod hung script");
    let started = std::time::Instant::now();
    let err = DshNodeZstdHelper::spawn(&hung_bin)
        .err()
        .expect("hung script must time out cleanly");
    assert!(err.contains("超时"), "{err}");
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    let _ = std::fs::remove_dir_all(&dir);
}
