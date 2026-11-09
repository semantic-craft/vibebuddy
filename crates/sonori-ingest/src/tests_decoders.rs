use crate::dsh::{DeepSeekHarnessDecoder, DshSessionFeed};
use crate::feeds::grok_bot::{classify_grok_bot_blob, encode_grok_bot_blob_filename, GrokBotBlobKind, GrokBotDecoder, GrokBotFeed};
use crate::feeds::herdr::{HerdrDecoder, HerdrFeed};
use crate::http::HookEndpoint;
use crate::types::{
    base32_decode_utf8, base32_encode_lower, constant_time_eq, parse_iso8601_ms,
    parse_iso8601_secs, sha256_hex, DecodeDecision, HookStatus, PlatformId,
    SourceDecoder,
};
use crate::webhooks::{
    decode_hook_payload, AntigravityDecoder, CindyDecoder, CodexDecoder, HookDecodeContext,
};
use crate::zstd::{
    decompress_zstd_frame, encode_zstd_raw_frame, encode_zstd_rle_frame, scan_zstd_frame_end,
};
use serde::Deserialize;
use serde_json::Value;
use sonori_contract::{canonical_platforms, IngestEvent, SourcePreferences};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::thread;

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenIngestFile {
        webhook_vectors: Vec<WebhookVector>,
        antigravity_vectors: Vec<AntigravityVector>,
        dsh_vectors: Vec<DshVector>,
        grok_bot_vectors: Vec<GrokBotVector>,
        herdr_vectors: Vec<HerdrVector>,
        http_wire_vectors: Vec<HttpWireVector>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct WebhookVector {
        id: String,
        agent: String,
        event: String,
        received_at_secs: i64,
        payload: Value,
        expect_outcome: String,
        expected_source: Option<String>,
        expected_session: Option<String>,
        expected_native_id: Option<String>,
        expected_native_id_prefix: Option<String>,
        expected_is_opening: Option<bool>,
        expected_body: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AntigravityVector {
        id: String,
        event: String,
        home: String,
        payload: Value,
        compact_lines: Vec<String>,
        full_lines: Vec<String>,
        symlink_paths: Vec<String>,
        expect_outcome: String,
        expected_is_opening: Option<bool>,
        expected_body: Option<String>,
        expected_rejection: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DshExpectedEvent {
        native_id: String,
        is_opening: bool,
        body: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DshVector {
        id: String,
        since_ms: Option<i64>,
        baseline_frame_count: Option<usize>,
        frames: Option<Vec<Vec<String>>>,
        expected_events: Option<Vec<DshExpectedEvent>>,
        raw_frame_hex: Option<String>,
        expect_scan_error: Option<bool>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GrokBotExpectedEvent {
        native_id: String,
        speaker_session: String,
        is_opening: bool,
        body: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GrokBotVector {
        id: String,
        since_ms: i64,
        account: String,
        bot: String,
        roster_blob: Value,
        transcript_blob: Value,
        expected_events: Vec<GrokBotExpectedEvent>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct HerdrVector {
        id: String,
        ndjson_lines: Vec<String>,
        expected_events: Vec<GrokBotExpectedEvent>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct HttpWireVector {
        id: String,
        method: String,
        target: String,
        headers: Vec<(String, String)>,
        body: String,
        #[serde(default)]
        seed_duplicate: bool,
        disable_platform: Option<String>,
        expected_status: u16,
    }


    fn load_golden() -> GoldenIngestFile {
        let raw = include_str!("../../../Tests/golden/ingest_payloads.json");
        serde_json::from_str(raw).expect("parse ingest_payloads.json")
    }

    fn decode_hex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
            .collect()
    }

    #[test]
    fn sha256_and_base32_and_iso8601_primitives_match_rfc_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(constant_time_eq(b"Bearer secret-token", b"Bearer secret-token"));
        assert!(!constant_time_eq(b"Bearer secret-token", b"Bearer wrong-token!"));

        let key = "sand.client.slice.account.acct1.roster.last-roster";
        let encoded = base32_encode_lower(key);
        assert_eq!(base32_decode_utf8(&encoded).as_deref(), Some(key));

        assert_eq!(parse_iso8601_secs("2026-10-19T12:00:00Z"), Some(1_792_411_200));
        assert_eq!(
            parse_iso8601_secs("2026-10-19T20:00:00.250+08:00"),
            Some(1_792_411_200)
        );
        assert_eq!(
            parse_iso8601_ms("2026-10-19T20:00:00.250+08:00"),
            Some(1_792_411_200_250)
        );
    }

    #[test]
    fn zstd_raw_and_rle_scanner_and_decompressor_roundtrip() {
        let payload = b"{\"type\":\"session\",\"version\":4,\"id\":\"s1\"}\n";
        let frame = encode_zstd_raw_frame(payload, true);
        assert_eq!(scan_zstd_frame_end(&frame, 0), Ok(Some(frame.len())));
        assert_eq!(scan_zstd_frame_end(&frame[..frame.len() - 2], 0), Ok(None));
        assert_eq!(decompress_zstd_frame(&frame).as_deref(), Ok(&payload[..]));

        let rle = encode_zstd_rle_frame(b'A', 64);
        assert_eq!(scan_zstd_frame_end(&rle, 0), Ok(Some(rle.len())));
        assert_eq!(decompress_zstd_frame(&rle), Ok(vec![b'A'; 64]));
    }

    #[test]
    fn golden_webhook_vectors_cover_cindy_codex_and_grok() {
        let golden = load_golden();
        assert!(golden.webhook_vectors.len() >= 6);
        let ctx = HookDecodeContext::default();
        for vec in golden.webhook_vectors {
            let raw = serde_json::to_vec(&vec.payload).expect("serialize payload");
            let res = decode_hook_payload(&raw, &vec.agent, &vec.event, &ctx, vec.received_at_secs);
            match vec.expect_outcome.as_str() {
                "emitted" => {
                    let DecodeDecision::Emitted(events) =
                        res.unwrap_or_else(|e| panic!("vector {} failed: {:?}", vec.id, e))
                    else {
                        panic!("vector {} expected emitted, got ignored", vec.id);
                    };
                    assert_eq!(events.len(), 1, "vector {}", vec.id);
                    let ev = &events[0];
                    if let Some(src) = &vec.expected_source {
                        assert_eq!(&ev.agent.source, src, "vector {}", vec.id);
                    }
                    if let Some(sess) = &vec.expected_session {
                        assert_eq!(&ev.agent.session_id, sess, "vector {}", vec.id);
                    }
                    if let Some(nid) = &vec.expected_native_id {
                        let scope = PlatformId::from_slug(&ev.agent.source)
                            .unwrap()
                            .account_scope(&ctx.local_scope);
                        let raw_sess = vec
                            .payload
                            .get("session_id")
                            .and_then(Value::as_str)
                            .unwrap_or(&ev.agent.session_id);
                        let expected_rid = IngestEvent::canonical_report_id(
                            &ev.agent.source,
                            &scope,
                            raw_sess,
                            nid,
                        );
                        assert_eq!(&ev.report_id, &expected_rid, "vector {}", vec.id);
                    }
                    if let Some(prefix) = &vec.expected_native_id_prefix {
                        assert!(
                            ev.report_id.contains(prefix),
                            "vector {} report_id {} missing prefix {}",
                            vec.id,
                            ev.report_id,
                            prefix
                        );
                    }
                    if let Some(open) = vec.expected_is_opening {
                        assert_eq!(ev.is_opening, open, "vector {}", vec.id);
                    }
                    if let Some(body) = &vec.expected_body {
                        assert_eq!(&ev.body_text, body, "vector {}", vec.id);
                    }
                }
                "ignored" => {
                    assert!(
                        matches!(res, Ok(DecodeDecision::Ignored(_))),
                        "vector {} expected ignored, got {:?}",
                        vec.id,
                        res
                    );
                }
                "error" => {
                    assert!(res.is_err(), "vector {} expected error, got {:?}", vec.id, res);
                }
                other => panic!("unknown outcome {other}"),
            }
        }
    }

    #[test]
    fn golden_antigravity_dual_track_and_path_jail_vectors() {
        let golden = load_golden();
        assert!(golden.antigravity_vectors.len() >= 6);
        for vec in golden.antigravity_vectors {
            let mut ctx = HookDecodeContext {
                local_scope: "local:test".to_string(),
                home_dir: PathBuf::from(&vec.home),
                in_memory_transcripts: BTreeMap::new(),
                symlink_paths: vec.symlink_paths.iter().map(PathBuf::from).collect(),
            };
            if let Some(tp) = vec.payload.get("transcriptPath").and_then(Value::as_str) {
                let p = PathBuf::from(tp);
                if let Some(parent) = p.parent() {
                    if !vec.compact_lines.is_empty() {
                        ctx.in_memory_transcripts.insert(
                            parent.join("transcript.jsonl"),
                            (vec.compact_lines.join("\n") + "\n").into_bytes(),
                        );
                    }
                    if !vec.full_lines.is_empty() {
                        ctx.in_memory_transcripts.insert(
                            parent.join("transcript_full.jsonl"),
                            (vec.full_lines.join("\n") + "\n").into_bytes(),
                        );
                    }
                }
            }
            let raw = serde_json::to_vec(&vec.payload).expect("serialize payload");
            let res = decode_hook_payload(&raw, "antigravity", &vec.event, &ctx, 1_792_411_200);
            match vec.expect_outcome.as_str() {
                "emitted" => {
                    let DecodeDecision::Emitted(events) =
                        res.unwrap_or_else(|e| panic!("vector {} failed: {:?}", vec.id, e))
                    else {
                        panic!("vector {} expected emitted", vec.id);
                    };
                    assert_eq!(events.len(), 1, "vector {}", vec.id);
                    assert_eq!(events[0].is_opening, vec.expected_is_opening.unwrap());
                    assert_eq!(&events[0].body_text, vec.expected_body.as_ref().unwrap());
                }
                "ignored" => {
                    assert!(
                        matches!(res, Ok(DecodeDecision::Ignored(_))),
                        "vector {} expected ignored, got {:?}",
                        vec.id,
                        res
                    );
                }
                "error" => {
                    let err = res.expect_err(&format!("vector {} expected error", vec.id));
                    if let Some(expected_rej) = &vec.expected_rejection {
                        assert_eq!(
                            err.as_message(),
                            format!("antigravity:{expected_rej}"),
                            "vector {}",
                            vec.id
                        );
                    }
                }
                other => panic!("unknown outcome {other}"),
            }
        }
    }

    #[test]
    fn golden_dsh_zstd_incremental_frames_and_corrupt_header_vectors() {
        let golden = load_golden();
        assert!(golden.dsh_vectors.len() >= 7);
        for vec in golden.dsh_vectors {
            if let Some(hex) = &vec.raw_frame_hex {
                let raw = decode_hex(hex);
                let res = scan_zstd_frame_end(&raw, 0);
                assert_eq!(
                    res.is_err(),
                    vec.expect_scan_error.unwrap_or(false),
                    "vector {}",
                    vec.id
                );
                continue;
            }
            let mut feed = DshSessionFeed::new(vec.since_ms.unwrap_or(0), "local:test");
            let frames = vec.frames.as_ref().expect("frames present");
            let baseline_count = vec.baseline_frame_count.unwrap_or(0);
            let mut file_bytes = Vec::new();
            let mut baseline_offset = 0;
            for (idx, lines) in frames.iter().enumerate() {
                let payload = lines.join("\n") + "\n";
                let encoded = encode_zstd_raw_frame(payload.as_bytes(), true);
                file_bytes.extend_from_slice(&encoded);
                if idx + 1 == baseline_count {
                    baseline_offset = file_bytes.len();
                }
            }
            feed.record_baseline("session.v4.jsonl.zstd", baseline_offset)
                .expect("record baseline");

            if file_bytes.len() > 4 && baseline_count < frames.len() {
                let partial = &file_bytes[..file_bytes.len() - 3];
                let early = feed
                    .ingest_zstd_bytes("session.v4.jsonl.zstd", partial, 1_792_411_200)
                    .expect("partial read ok");
                assert!(early.is_empty(), "partial trailing frame must wait: {}", vec.id);
            }

            let emitted = feed
                .ingest_zstd_bytes("session.v4.jsonl.zstd", &file_bytes, 1_792_411_200)
                .expect("full read ok");
            let expected = vec.expected_events.as_ref().expect("expectedEvents");
            assert_eq!(emitted.len(), expected.len(), "vector {}", vec.id);
            for (ev, exp) in emitted.iter().zip(expected.iter()) {
                assert!(
                    ev.report_id.ends_with(&format!(":{}" , exp.native_id)),
                    "vector {} report_id {} vs {}",
                    vec.id,
                    ev.report_id,
                    exp.native_id
                );
                assert_eq!(ev.is_opening, exp.is_opening, "vector {}", vec.id);
                assert_eq!(ev.body_text, exp.body, "vector {}", vec.id);
            }
            let reread = feed
                .ingest_zstd_bytes("session.v4.jsonl.zstd", &file_bytes, 1_792_411_200)
                .expect("reread ok");
            assert!(reread.is_empty(), "unchanged offset must emit nothing");
        }
    }

    #[test]
    fn golden_grok_bot_base32_and_transcript_vectors() {
        let golden = load_golden();
        assert!(golden.grok_bot_vectors.len() >= 2);
        for vec in golden.grok_bot_vectors {
            let roster_kind = GrokBotBlobKind::Roster {
                account: vec.account.clone(),
            };
            let roster_file = encode_grok_bot_blob_filename(&roster_kind);
            assert_eq!(classify_grok_bot_blob(&roster_file), Some(roster_kind));

            let transcript_kind = GrokBotBlobKind::Transcript {
                account: vec.account.clone(),
                bot: vec.bot.clone(),
            };
            let transcript_file = encode_grok_bot_blob_filename(&transcript_kind);
            assert_eq!(classify_grok_bot_blob(&transcript_file), Some(transcript_kind));

            let mut feed = GrokBotFeed::new(vec.since_ms, "local:test");
            let roster_bytes = serde_json::to_vec(&vec.roster_blob).unwrap();
            feed.ingest_roster_blob(&vec.account, &roster_bytes)
                .expect("ingest roster");
            let transcript_bytes = serde_json::to_vec(&vec.transcript_blob).unwrap();
            let emitted = feed
                .ingest_transcript_blob(&vec.account, &vec.bot, &transcript_bytes, 1_792_411_200)
                .expect("ingest transcript");
            assert_eq!(emitted.len(), vec.expected_events.len(), "vector {}", vec.id);
            for (ev, exp) in emitted.iter().zip(vec.expected_events.iter()) {
                assert_eq!(ev.agent.session_id, exp.speaker_session, "vector {}", vec.id);
                assert!(ev.report_id.ends_with(&format!(":{}", exp.native_id)));
                assert_eq!(ev.is_opening, exp.is_opening);
                assert_eq!(ev.body_text, exp.body);
            }
            let second_pass = feed
                .ingest_transcript_blob(&vec.account, &vec.bot, &transcript_bytes, 1_792_411_200)
                .expect("second pass");
            assert!(second_pass.is_empty(), "last_seq must deduplicate unchanged entries");
        }
    }

    #[test]
    fn golden_herdr_state_machine_vectors() {
        let golden = load_golden();
        assert!(!golden.herdr_vectors.is_empty());
        for vec in golden.herdr_vectors {
            let mut feed = HerdrFeed::new("local:test");
            let mut emitted = Vec::new();
            for line in &vec.ndjson_lines {
                let evs = feed
                    .ingest_ndjson_line(line.as_bytes(), 10_000, 1_792_411_200)
                    .expect("ingest herdr line");
                emitted.extend(evs);
            }
            assert_eq!(emitted.len(), vec.expected_events.len(), "vector {}", vec.id);
            for (ev, exp) in emitted.iter().zip(vec.expected_events.iter()) {
                assert_eq!(ev.agent.session_id, exp.speaker_session, "vector {}", vec.id);
                assert!(ev.report_id.ends_with(&format!(":{}", exp.native_id)));
                assert_eq!(ev.is_opening, exp.is_opening);
                assert_eq!(ev.body_text, exp.body);
            }
        }
    }

    #[test]
    fn golden_http_wire_vectors_and_live_loopback_socket_roundtrip() {
        let golden = load_golden();
        assert!(golden.http_wire_vectors.len() >= 13);
        let token = "test-secret-token-1234567890123456".to_string();
        let endpoint = HookEndpoint {
            tokens: vec![token.clone()],
            context: HookDecodeContext::default(),
            preview_mode: false,
            announces_turn_start: false,
            announces_turn_finish: true,
        };

        for vec in golden.http_wire_vectors {
            let mut prefs = SourcePreferences::default();
            for p in PlatformId::ALL {
                prefs.hook_enabled_sources.insert(p.as_str().to_string());
            }
            if let Some(disabled) = &vec.disable_platform {
                prefs.hook_enabled_sources.remove(disabled);
                prefs.hook_disabled_sources.insert(disabled.clone());
            }

            let mut wire = format!("{} {} HTTP/1.1\r\n", vec.method, vec.target);
            for (k, v) in &vec.headers {
                wire.push_str(&format!("{k}: {v}\r\n"));
            }
            wire.push_str(&format!("Content-Length: {}\r\n\r\n{}", vec.body.len(), vec.body));

            let mut known = BTreeSet::new();
            if vec.seed_duplicate {
                let _ = endpoint.process_wire_request(
                    wire.as_bytes(),
                    &prefs,
                    &mut known,
                    1_792_411_200,
                );
            }
            let (status, _) = endpoint.process_wire_request(
                wire.as_bytes(),
                &prefs,
                &mut known,
                1_792_411_200,
            );
            assert_eq!(status.code(), vec.expected_status, "vector {}", vec.id);
        }

        let listener = HookEndpoint::bind_loopback(0).expect("bind 127.0.0.1:0");
        let addr = listener.local_addr().expect("local addr");
        let server_ep = endpoint.clone();
        let handle = thread::spawn(move || {
            let mut prefs = SourcePreferences::default();
            prefs.hook_enabled_sources.insert("codex".to_string());
            let mut known = BTreeSet::new();
            server_ep
                .serve_once(&listener, &mut prefs, &mut known, 1_792_411_200)
                .expect("serve once")
        });

        let body = "{\"hook_event_name\":\"Stop\",\"session_id\":\"live-s1\",\"turn_id\":\"live-t1\",\"last_assistant_message\":\"Socket hello\"}";
        let req = format!(
            "POST /hook?agent=codex HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut client = TcpStream::connect(addr).expect("connect loopback");
        client.write_all(req.as_bytes()).expect("write request");
        let mut resp = String::new();
        client.read_to_string(&mut resp).expect("read response");
        assert!(resp.starts_with("HTTP/1.1 201 Created\r\n"));

        let (status, events) = handle.join().expect("server thread join");
        assert_eq!(status, HookStatus::Created);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].body_text, "Socket hello");
    }

    #[test]
    fn all_six_source_decoders_implement_trait_uniformly() {
        let decoders: Vec<Box<dyn SourceDecoder>> = vec![
            Box::new(CindyDecoder::default()),
            Box::new(CodexDecoder::default()),
            Box::new(DeepSeekHarnessDecoder::default()),
            Box::new(AntigravityDecoder::default()),
            Box::new(GrokBotDecoder::default()),
            Box::new(HerdrDecoder::default()),
        ];
        let ids: Vec<&str> = decoders.iter().map(|d| d.platform_id()).collect();
        let canonical: Vec<String> = canonical_platforms().into_iter().map(|p| p.id).collect();
        let canonical_refs: Vec<&str> = canonical.iter().map(String::as_str).collect();
        assert_eq!(ids, canonical_refs);
        assert!(PlatformId::from_slug("claude-code").is_none());
        assert!(PlatformId::from_slug("zcode").is_none());
        assert!(PlatformId::from_slug("grok-build").is_none());
    }
