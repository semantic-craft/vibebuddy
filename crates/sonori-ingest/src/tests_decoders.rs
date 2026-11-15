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
    decode_hook_payload, AntigravityDecoder, CodexDecoder, HookDecodeContext,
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
        expected_session: Option<String>,
        expected_cwd: Option<String>,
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
    fn golden_webhook_vectors_cover_supported_and_retired_sources() {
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
                    if let Some(src) = &vec.expected_source { assert_eq!(&ev.agent.source, src, "vector {}", vec.id); }
                    if let Some(sess) = &vec.expected_session { assert_eq!(&ev.agent.session_id, sess, "vector {}", vec.id); }
                    if let Some(nid) = &vec.expected_native_id {
                        let scope = PlatformId::from_slug(&ev.agent.source).unwrap().account_scope(&ctx.local_scope);
                        let raw_sess = vec.payload.get("session_id").and_then(Value::as_str).unwrap_or(&ev.agent.session_id);
                        let expected_rid = IngestEvent::canonical_report_id(&ev.agent.source, &scope, raw_sess, nid);
                        assert_eq!(&ev.report_id, &expected_rid, "vector {}", vec.id);
                    }
                    if let Some(prefix) = &vec.expected_native_id_prefix {
                        assert!(ev.report_id.contains(prefix), "vector {} report_id {} missing prefix {}", vec.id, ev.report_id, prefix);
                    }
                    if let Some(open) = vec.expected_is_opening { assert_eq!(ev.is_opening, open, "vector {}", vec.id); }
                    if let Some(body) = &vec.expected_body { assert_eq!(&ev.body_text, body, "vector {}", vec.id); }
                }
                "ignored" => assert!(matches!(res, Ok(DecodeDecision::Ignored(_))), "vector {} expected ignored, got {:?}", vec.id, res),
                "error" => assert!(res.is_err(), "vector {} expected error, got {:?}", vec.id, res),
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
                ..Default::default()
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
                    if let Some(sess) = &vec.expected_session {
                        assert_eq!(&events[0].agent.session_id, sess, "vector {}", vec.id);
                    }
                    if let Some(cwd) = &vec.expected_cwd {
                        assert_eq!(
                            events[0].locator.as_ref().and_then(|l| l.cwd.as_deref()),
                            Some(cwd.as_str()),
                            "vector {}",
                            vec.id
                        );
                    }
                }
                "ignored" => assert!(matches!(res, Ok(DecodeDecision::Ignored(_))), "vector {} expected ignored, got {:?}", vec.id, res),
                "error" => {
                    let err = res.expect_err(&format!("vector {} expected error", vec.id));
                    if let Some(expected_rej) = &vec.expected_rejection {
                        assert_eq!(err.as_message(), format!("antigravity:{expected_rej}"), "vector {}", vec.id);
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
    fn all_supported_source_decoders_implement_trait_uniformly() {
        let decoders: Vec<Box<dyn SourceDecoder>> = vec![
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

    #[test]
    fn on_stop_tail_digest_extracts_three_elements_across_dsh_codex_and_antigravity() {
        let dsh_lines = [
            "{\"type\":\"session\",\"version\":4,\"id\":\"dsh-live-1\",\"cwd\":\"/Users/dev/sonori\"}",
            "{\"type\":\"turn/start\",\"time\":1000,\"data\":{\"turn\":7}}",
            "{\"type\":\"user/message\",\"time\":1100,\"data\":{\"turn\":7,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"修复 DSH Stop 钩子播报\"}]}}}",
            "{\"type\":\"tool/call\",\"time\":1200,\"data\":{\"turn\":7,\"call\":{\"name\":\"edit_file\"}}}",
            "{\"type\":\"tool/call\",\"time\":1300,\"data\":{\"turn\":7,\"call\":{\"name\":\"bash\"}}}",
            "{\"type\":\"assistant/message\",\"time\":1400,\"data\":{\"turn\":7,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"已完成 DSH Stop 尾部摘要提取并通过测试。\"}]}}}",
            "{\"type\":\"turn/end\",\"time\":1500,\"data\":{\"turn\":7,\"reason\":{\"kind\":\"completed\"}}}",
        ];
        let dsh_zstd = encode_zstd_raw_frame((dsh_lines.join("\n") + "\n").as_bytes(), true);
        let dsh_tp = PathBuf::from("/Users/test/.dsh/sessions/dsh-live-1/session.v4.jsonl.zstd");
        let mut ctx = HookDecodeContext::default();
        ctx.in_memory_transcripts.insert(dsh_tp.clone(), dsh_zstd);

        let dsh_stop_payload = serde_json::json!({
            "hook_event_name": "Stop", "session_id": "dsh-live-1", "turn_id": "7",
            "cwd": "/Users/dev/sonori", "transcript_path": dsh_tp.to_str().unwrap(),
            "stop_hook_active": false, "last_assistant_message": null
        });
        let raw_dsh = serde_json::to_vec(&dsh_stop_payload).unwrap();
        let DecodeDecision::Emitted(dsh_events) = decode_hook_payload(&raw_dsh, "deepseek-harness", "Stop", &ctx, 1_792_411_200).expect("dsh stop hook") else {
            panic!("expected dsh stop hook to emit");
        };
        assert_eq!(dsh_events.len(), 1);
        assert_eq!(dsh_events[0].agent.session_id, "project:/Users/dev/sonori");
        assert_eq!(dsh_events[0].body_text, "已完成 DSH Stop 尾部摘要提取并通过测试。");
        assert_eq!(dsh_events[0].task_context.as_deref(), Some("本轮指令=修复 DSH Stop 钩子播报 | 执行动作=edit_file,bash"));

        let token = "test-secret-token-1234567890123456".to_string();
        let ep = HookEndpoint {
            tokens: vec![token.clone()], context: ctx.clone(),
            preview_mode: false, announces_turn_start: false, announces_turn_finish: true,
        };
        let mut prefs = SourcePreferences::default();
        prefs.hook_enabled_sources.insert("deepseek-harness".to_string());
        let wire_dsh = format!(
            "POST /hook?agent=deepseek-harness HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{}",
            raw_dsh.len(), String::from_utf8_lossy(&raw_dsh)
        );
        let mut known = BTreeSet::new();
        let (status, wire_events) = ep.process_wire_request(wire_dsh.as_bytes(), &prefs, &mut known, 1_792_411_200);
        assert_eq!(status, HookStatus::Created);
        assert_eq!(wire_events.len(), 1);

        let codex_lines = [
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"统一三平台回合三要素提取\"}}",
            "{\"type\":\"response_item\",\"payload\":{\"type\":\"function_call\",\"name\":\"exec_command\"}}",
            "{\"type\":\"response_item\",\"payload\":{\"type\":\"custom_tool_call\",\"name\":\"apply_patch\"}}",
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"Codex 已完成三要素提取。\"}}",
        ];
        let codex_tp = PathBuf::from("/Users/test/.codex/sessions/2026/11/10/rollout-codex-1.jsonl");
        ctx.in_memory_transcripts.insert(codex_tp.clone(), (codex_lines.join("\n") + "\n").into_bytes());
        let codex_stop_payload = serde_json::json!({
            "hook_event_name": "Stop", "session_id": "codex-1", "turn_id": "turn-99",
            "cwd": "/Users/dev/sonori", "transcript_path": codex_tp.to_str().unwrap(),
            "last_assistant_message": "Codex 已完成三要素提取。"
        });
        let raw_codex = serde_json::to_vec(&codex_stop_payload).unwrap();
        let DecodeDecision::Emitted(codex_events) = decode_hook_payload(&raw_codex, "codex", "Stop", &ctx, 1_792_411_200).expect("codex stop hook") else {
            panic!("expected codex stop hook to emit");
        };
        assert_eq!(codex_events.len(), 1);
        assert_eq!(codex_events[0].agent.session_id, "project:/Users/dev/sonori");
        assert_eq!(codex_events[0].task_context.as_deref(), Some("本轮指令=统一三平台回合三要素提取 | 执行动作=exec_command,apply_patch"));

        let agy_tp = PathBuf::from("/Users/test/.gemini/antigravity/brain/conv-333-xyz/.system_generated/logs/transcript.jsonl");
        let agy_lines = [
            "{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>去除开场音并保留结束新闻播报</USER_REQUEST>\"}",
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Editing...\",\"tool_calls\":[{\"name\":\"edit_file\"},{\"name\":\"run_command\"}]}",
            "{\"step_index\":3,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Antigravity 改动已验证完成。\"}",
        ];
        ctx.in_memory_transcripts.insert(agy_tp.clone(), (agy_lines.join("\n") + "\n").into_bytes());
        let agy_stop_payload = serde_json::json!({
            "conversationId": "conv-333-xyz", "cwd": "/Users/dev/sonori",
            "transcriptPath": agy_tp.to_str().unwrap(), "terminationReason": "NO_TOOL_CALL"
        });
        let raw_agy = serde_json::to_vec(&agy_stop_payload).unwrap();
        let DecodeDecision::Emitted(agy_events) = decode_hook_payload(&raw_agy, "antigravity", "Stop", &ctx, 1_792_411_200).expect("agy stop hook") else {
            panic!("expected agy stop hook to emit");
        };
        assert_eq!(agy_events.len(), 1);
        assert_eq!(agy_events[0].agent.session_id, "project:/Users/dev/sonori");
        assert_eq!(agy_events[0].body_text, "Antigravity 改动已验证完成。");
        assert_eq!(agy_events[0].task_context.as_deref(), Some("本轮指令=去除开场音并保留结束新闻播报 | 执行动作=edit_file,run_command"));
        let agy_loc = agy_events[0].locator.as_ref().expect("antigravity locator");
        assert_eq!(agy_loc.conversation_key.platform, "antigravity");
        assert_eq!(agy_loc.conversation_key.session_key, "conv-333-xyz");
        assert_eq!(agy_loc.cwd.as_deref(), Some("/Users/dev/sonori"));
        assert_eq!(agy_loc.host_bundle_id.as_deref(), Some("com.google.antigravity"));
    }

    #[test]
    fn hook_wire_parses_client_locator_headers_and_rejects_flag_injection() {
        let body = serde_json::to_vec(&serde_json::json!({
            "hook_event_name": "Stop", "session_id": "sess-wire-42", "turn_id": "turn-1",
            "cwd": "/Users/dev/sonori", "last_assistant_message": "完成线缆定位解析。"
        })).unwrap();
        let raw = format!(
            "POST /hook?agent=codex&event=Stop HTTP/1.1\r\nAuthorization: Bearer tok-secret-123456789012345678901234\r\nContent-Length: {}\r\nX-Sonori-Client-Pid: 48210\r\nX-Sonori-Tty: /dev/ttys012\r\nX-Sonori-Term-Program: ghostty\r\nX-Sonori-Herdr-Pane: -injected-flag\r\nX-Sonori-Tmux-Pane: %7\r\n\r\n",
            body.len()
        );
        let mut wire = raw.into_bytes();
        wire.extend_from_slice(&body);
        let ep = crate::http::HookEndpoint { tokens: vec!["tok-secret-123456789012345678901234".to_string()], ..Default::default() };
        let mut prefs = sonori_contract::SourcePreferences::default();
        prefs.hook_enabled_sources.insert("codex".to_string());
        let mut seen = std::collections::BTreeSet::new();
        let (status, events) = ep.process_wire_request(&wire, &prefs, &mut seen, 1_792_500_000);
        assert_eq!(status, crate::types::HookStatus::Created);
        assert_eq!(events.len(), 1);
        let loc = events[0].locator.as_ref().expect("codex locator");
        assert_eq!(loc.conversation_key.session_key, "sess-wire-42");
        assert_eq!(loc.client_pid, Some(48210));
        assert_eq!(loc.tty_device.as_deref(), Some("/dev/ttys012"));
        assert_eq!(loc.term_program.as_deref(), Some("ghostty"));
        assert_eq!(loc.herdr_pane_id, None);
        assert_eq!(loc.tmux_pane_id.as_deref(), Some("%7"));
    }

    #[test]
    fn streaming_multi_turn_arc_preserves_mission_and_cwd_across_oversized_blobs() {
        let mut ctx = HookDecodeContext::default();
        let agy_tp = PathBuf::from("/Users/test/.gemini/antigravity/brain/conv-arc-4/.system_generated/logs/transcript.jsonl");
        let giant_blob = "X".repeat(350 * 1024);
        let agy_lines = [
            "{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<user_information>\\nActive Workspaces:\\n- /Users/dev/other\\nCommand Working Directory: /Users/dev/sonori\\n</user_information>\\n<USER_REQUEST>重构语音播报管道，消除机械前缀并串联全对话脉络</USER_REQUEST>\"}".to_string(),
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"已完成流式读取器架构设计。下一步准备改造解码器。\"}".to_string(),
            "{\"step_index\":3,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>接入多轮状态提取</USER_REQUEST>\"}".to_string(),
            "{\"step_index\":4,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Reading...\",\"tool_calls\":[{\"name\":\"read_file\"}]}".to_string(),
            format!("{{\"step_index\":5,\"type\":\"TOOL_RESPONSE\",\"source\":\"TOOL\",\"content\":\"{giant_blob}\"}}"),
            "{\"step_index\":6,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"已完成多轮状态机接线。接着处理简报提示词。\"}".to_string(),
            "{\"step_index\":7,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>切换到新版简报模型</USER_REQUEST>\"}".to_string(),
            "{\"step_index\":8,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"已完成模型协议切换并通过离线测试。\"}".to_string(),
            "{\"step_index\":9,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>继续，跑完最终验证</USER_REQUEST>\"}".to_string(),
            "{\"step_index\":10,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Running check\",\"tool_calls\":[{\"name\":\"run_command\"}]}".to_string(),
            "{\"step_index\":11,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"全量检查与端到端回归均已通过。\"}".to_string(),
        ];
        ctx.in_memory_transcripts.insert(agy_tp.clone(), (agy_lines.join("\n") + "\n").into_bytes());
        let agy_payload = serde_json::json!({
            "conversationId": "conv-arc-4", "transcriptPath": agy_tp.to_str().unwrap(), "terminationReason": "NO_TOOL_CALL"
        });
        let DecodeDecision::Emitted(agy_evs) = decode_hook_payload(&serde_json::to_vec(&agy_payload).unwrap(), "antigravity", "Stop", &ctx, 1_792_500_100)
            .expect("decode 4-turn antigravity") else { panic!("expected 4-turn antigravity emission") };
        assert_eq!(agy_evs[0].agent.session_id, "project:/Users/dev/sonori");
        assert_eq!(agy_evs[0].locator.as_ref().and_then(|l| l.cwd.as_deref()), Some("/Users/dev/sonori"));
        let agy_ctx = agy_evs[0].task_context.as_deref().expect("agy multi-turn context");
        assert!(agy_ctx.contains("会话轮次=第4轮"), "{agy_ctx}");
        assert!(agy_ctx.contains("立项初衷=重构语音播报管道，消除机械前缀并串联全对话脉络"), "{agy_ctx}");
        assert!(agy_ctx.contains("已完成脉络=第1轮:已完成流式读取器架构设计"), "{agy_ctx}");
        assert!(agy_ctx.contains("本轮指令=继续，跑完最终验证"), "{agy_ctx}");
        assert!(agy_ctx.contains("执行动作=run_command"), "{agy_ctx}");

        let codex_tp = PathBuf::from("/Users/test/.codex/sessions/2026/11/12/rollout-big.jsonl");
        let giant_codex_out = "Y".repeat(310 * 1024);
        let codex_lines = [
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"codex-big\",\"cwd\":\"/Users/dev/sonori\"}}".to_string(),
            "{\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"<environment_context>\\n<cwd>/Users/dev/sonori</cwd>\\n</environment_context>\"}]}}".to_string(),
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"## My request for Codex:\\n建立零驻留全对话流式读取管道\"}}".to_string(),
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"已完成流式读取模块初版实现。\"}}".to_string(),
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"补充超大工具输出测试\"}}".to_string(),
            format!("{{\"type\":\"response_item\",\"payload\":{{\"type\":\"function_call_output\",\"output\":\"{giant_codex_out}\"}}}}"),
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"已补充超大行跳过验证。\"}}".to_string(),
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"继续\"}}".to_string(),
            "{\"type\":\"response_item\",\"payload\":{\"type\":\"function_call\",\"name\":\"exec_command\"}}".to_string(),
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"全部回归检查已通过。\"}}".to_string(),
        ];
        ctx.in_memory_transcripts.insert(codex_tp.clone(), (codex_lines.join("\n") + "\n").into_bytes());
        let codex_payload = serde_json::json!({
            "hook_event_name": "Stop", "session_id": "codex-big", "turn_id": "turn-3", "transcript_path": codex_tp.to_str().unwrap()
        });
        let DecodeDecision::Emitted(codex_evs) = decode_hook_payload(&serde_json::to_vec(&codex_payload).unwrap(), "codex", "Stop", &ctx, 1_792_500_200)
            .expect("decode 3-turn codex") else { panic!("expected 3-turn codex emission") };
        assert_eq!(codex_evs[0].agent.session_id, "project:/Users/dev/sonori");
        assert_eq!(codex_evs[0].body_text, "全部回归检查已通过。");
        let codex_ctx = codex_evs[0].task_context.as_deref().expect("codex multi-turn context");
        assert!(codex_ctx.contains("会话轮次=第3轮"), "{codex_ctx}");
        assert!(codex_ctx.contains("立项初衷=建立零驻留全对话流式读取管道"), "{codex_ctx}");
        assert!(codex_ctx.contains("已完成脉络=第1轮:已完成流式读取模块初版实现；第2轮:已补充超大行跳过验证"), "{codex_ctx}");
        assert!(codex_ctx.contains("本轮指令=继续"), "{codex_ctx}");

        let mut dsh_feed = DshSessionFeed::new(0, "local:test");
        let dsh_raw = [
            "{\"type\":\"session\",\"version\":4,\"id\":\"dsh-arc\",\"cwd\":\"/Users/dev/sonori\"}",
            "{\"type\":\"turn/start\",\"time\":1000,\"data\":{\"turn\":1}}",
            "{\"type\":\"user/message\",\"time\":1100,\"data\":{\"turn\":1,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"统一多轮会话简报脉络\"}]}}}",
            "{\"type\":\"assistant/message\",\"time\":1200,\"data\":{\"turn\":1,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"已完成首轮状态建模。\"}]}}}",
            "{\"type\":\"turn/end\",\"time\":1300,\"data\":{\"turn\":1,\"reason\":{\"kind\":\"completed\"}}}",
            "{\"type\":\"turn/start\",\"time\":2000,\"data\":{\"turn\":2}}",
            "{\"type\":\"user/message\",\"time\":2100,\"data\":{\"turn\":2,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"继续验证\"}]}}}",
            "{\"type\":\"assistant/message\",\"time\":2200,\"data\":{\"turn\":2,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"第二轮验证已完成。\"}]}}}",
            "{\"type\":\"turn/end\",\"time\":2300,\"data\":{\"turn\":2,\"reason\":{\"kind\":\"completed\"}}}",
        ].join("\n") + "\n";
        let dsh_evs = dsh_feed.ingest_raw_jsonl_bytes("dsh-arc.jsonl", dsh_raw.as_bytes(), 1_792_500_300).expect("dsh multi-turn");
        assert_eq!(dsh_evs.len(), 2);
        let dsh_ctx = dsh_evs[1].task_context.as_deref().expect("dsh turn 2 context");
        assert!(dsh_ctx.contains("会话轮次=第2轮") && dsh_ctx.contains("立项初衷=统一多轮会话简报脉络") && dsh_ctx.contains("已完成脉络=第1轮:已完成首轮状态建模"), "{dsh_ctx}");
    }

    #[test]
    fn antigravity_recovers_oversized_full_cwd_and_nested_metadata_paths() {
        let mut ctx = HookDecodeContext::default();
        let dir = PathBuf::from("/Users/test/.gemini/antigravity/brain/conv-full-cwd/.system_generated/logs");
        let (compact_path, full_path) = (dir.join("transcript.jsonl"), dir.join("transcript_full.jsonl"));
        let pad = "P".repeat(300 * 1024);
        ctx.in_memory_transcripts.insert(compact_path.clone(), [
            "{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>Inspect large prompt</USER_REQUEST>\",\"truncated_fields\":[\"content\"]}",
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Short\",\"truncated_fields\":[\"content\"]}",
        ].join("\n").into_bytes());
        ctx.in_memory_transcripts.insert(full_path, [
            format!("{{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>{pad}</USER_REQUEST>\\n<user_information>\\nCommand Working Directory: /Users/dev/sonori\\n</user_information>\"}}"),
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Full planner reply after oversized prompt.\"}".to_string(),
        ].join("\n").into_bytes());
        let payload = serde_json::json!({
            "conversationId": "conv-full-cwd",
            "transcriptPath": compact_path.to_str().unwrap(),
            "terminationReason": "NO_TOOL_CALL"
        });
        let DecodeDecision::Emitted(evs) = decode_hook_payload(&serde_json::to_vec(&payload).unwrap(), "antigravity", "Stop", &ctx, 1_792_500_400).unwrap() else { panic!("expected emitted") };
        assert_eq!(evs[0].agent.session_id, "project:/Users/dev/sonori");
        assert_eq!(evs[0].locator.as_ref().and_then(|l| l.cwd.as_deref()), Some("/Users/dev/sonori"));
        assert_eq!(evs[0].body_text, "Full planner reply after oversized prompt.");

        let sys_compact = PathBuf::from("/Users/test/.gemini/antigravity/brain/conv-sys/.system_generated/logs/transcript.jsonl");
        ctx.in_memory_transcripts.insert(sys_compact.clone(), [
            "{\"step_index\":0,\"type\":\"SYSTEM\",\"source\":\"SYSTEM\",\"content\":\"<user_information>\\nActive Workspaces:\\n- /Users/dev/sys-ws\\n</user_information>\"}",
            "{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"Hello\"}",
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Done.\"}",
        ].join("\n").into_bytes());
        for (extra, expected_cwd) in [
            (serde_json::json!({"trajectoryMetadata": {"workspacePath": "file:///Users/dev/meta-ws"}}), "/Users/dev/meta-ws"),
            (serde_json::json!({"metadata": {"workspace": "file:///Users/dev/nested-ws"}}), "/Users/dev/nested-ws"),
            (serde_json::json!({"metadata": {"cwd": "relative/invalid"}}), "/Users/dev/sys-ws"),
        ] {
            let mut p = serde_json::json!({ "conversationId": "conv-sys", "transcriptPath": sys_compact.to_str().unwrap() });
            for (k, v) in extra.as_object().unwrap() { p.as_object_mut().unwrap().insert(k.clone(), v.clone()); }
            let DecodeDecision::Emitted(evs) = decode_hook_payload(&serde_json::to_vec(&p).unwrap(), "antigravity", "Stop", &ctx, 1_792_500_401).unwrap() else { panic!("expected emitted") };
            assert_eq!(evs[0].agent.session_id, format!("project:{expected_cwd}"));
            assert_eq!(evs[0].locator.as_ref().and_then(|l| l.cwd.as_deref()), Some(expected_cwd));
        }
    }
