use crate::dsh::{DeepSeekHarnessDecoder, DshSessionFeed};
use crate::feeds::herdr::HerdrDecoder;
use crate::http::HookEndpoint;
use crate::types::{DecodeDecision, HookStatus, IngestError, PlatformId, SourceDecoder};
use crate::webhooks::{
    decode_hook_payload, AntigravityDecoder, CodexDecoder, HookDecodeContext,
};
use crate::zstd::encode_zstd_raw_frame;
use sonori_contract::{canonical_platforms, SourcePreferences};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[test]
fn all_supported_source_decoders_implement_trait_uniformly() {
    let decoders: Vec<Box<dyn SourceDecoder>> = vec![
        Box::new(CodexDecoder::default()),
        Box::new(DeepSeekHarnessDecoder::default()),
        Box::new(AntigravityDecoder::default()),
        Box::new(HerdrDecoder::default()),
    ];
    let ids: Vec<&str> = decoders.iter().map(|d| d.platform_id()).collect();
    let canonical: Vec<String> = canonical_platforms().into_iter().map(|p| p.id).collect();
    let canonical_refs: Vec<&str> = canonical.iter().map(String::as_str).collect();
    assert_eq!(ids, canonical_refs);
    assert!(PlatformId::from_slug("claude-code").is_none());
    assert!(PlatformId::from_slug("zcode").is_none());
    assert!(PlatformId::from_slug("grok-build").is_none());
    assert!(PlatformId::from_slug("grok-bot").is_none());
    let ctx = HookDecodeContext::default();
    let raw = br#"{"hookEventName":"Stop","sessionId":"s1","lastAssistantMessage":"Retired"}"#;
    assert_eq!(
        decode_hook_payload(raw, "grok-bot", "Stop", &ctx, 1_792_411_200),
        Err(IngestError::UnsupportedPlatform)
    );
    assert_eq!(
        decode_hook_payload(raw, "grok-build", "Stop", &ctx, 1_792_411_200),
        Err(IngestError::UnsupportedPlatform)
    );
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
    let DecodeDecision::Emitted(dsh_events) =
        decode_hook_payload(&raw_dsh, "deepseek-harness", "Stop", &ctx, 1_792_411_200)
            .expect("dsh stop hook")
    else {
        panic!("expected dsh stop hook to emit");
    };
    assert_eq!(dsh_events.len(), 1);
    assert_eq!(dsh_events[0].agent.session_id, "project:/Users/dev/sonori");
    assert_eq!(
        dsh_events[0].body_text,
        "已完成 DSH Stop 尾部摘要提取并通过测试。"
    );
    assert_eq!(
        dsh_events[0].task_context.as_deref(),
        Some("本轮指令=修复 DSH Stop 钩子播报 | 执行动作=edit_file,bash")
    );

    let token = "test-secret-token-1234567890123456".to_string();
    let ep = HookEndpoint {
        tokens: vec![token.clone()],
        context: ctx.clone(),
        preview_mode: false,
        announces_turn_finish: true,
    };
    let mut prefs = SourcePreferences::default();
    prefs.hook_enabled_sources.insert("deepseek-harness".to_string());
    let wire_dsh = format!(
        "POST /hook?agent=deepseek-harness HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{}",
        raw_dsh.len(),
        String::from_utf8_lossy(&raw_dsh)
    );
    let mut known = BTreeSet::new();
    let (status, wire_events) =
        ep.process_wire_request(wire_dsh.as_bytes(), &prefs, &mut known, 1_792_411_200);
    assert_eq!(status, HookStatus::Created);
    assert_eq!(wire_events.len(), 1);

    let codex_lines = [
        "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"统一三平台回合三要素提取\"}}",
        "{\"type\":\"response_item\",\"payload\":{\"type\":\"function_call\",\"name\":\"exec_command\"}}",
        "{\"type\":\"response_item\",\"payload\":{\"type\":\"custom_tool_call\",\"name\":\"apply_patch\"}}",
        "{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"Codex 已完成三要素提取。\"}}",
    ];
    let codex_tp = PathBuf::from("/Users/test/.codex/sessions/2026/11/10/rollout-codex-1.jsonl");
    ctx.in_memory_transcripts
        .insert(codex_tp.clone(), (codex_lines.join("\n") + "\n").into_bytes());
    let codex_stop_payload = serde_json::json!({
        "hook_event_name": "Stop", "session_id": "codex-1", "turn_id": "turn-99",
        "cwd": "/Users/dev/sonori", "transcript_path": codex_tp.to_str().unwrap(),
        "last_assistant_message": "Codex 已完成三要素提取。"
    });
    let raw_codex = serde_json::to_vec(&codex_stop_payload).unwrap();
    let DecodeDecision::Emitted(codex_events) =
        decode_hook_payload(&raw_codex, "codex", "Stop", &ctx, 1_792_411_200)
            .expect("codex stop hook")
    else {
        panic!("expected codex stop hook to emit");
    };
    assert_eq!(codex_events.len(), 1);
    assert_eq!(codex_events[0].agent.session_id, "project:/Users/dev/sonori");
    assert_eq!(
        codex_events[0].task_context.as_deref(),
        Some("本轮指令=统一三平台回合三要素提取 | 执行动作=exec_command,apply_patch")
    );

    let agy_tp = PathBuf::from(
        "/Users/test/.gemini/antigravity/brain/conv-333-xyz/.system_generated/logs/transcript.jsonl",
    );
    let agy_lines = [
        "{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>去除开场音并保留结束新闻播报</USER_REQUEST>\"}",
        "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Editing...\",\"tool_calls\":[{\"name\":\"edit_file\"},{\"name\":\"run_command\"}]}",
        "{\"step_index\":3,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Antigravity 改动已验证完成。\"}",
    ];
    ctx.in_memory_transcripts
        .insert(agy_tp.clone(), (agy_lines.join("\n") + "\n").into_bytes());
    let agy_stop_payload = serde_json::json!({
        "conversationId": "conv-333-xyz", "cwd": "/Users/dev/sonori",
        "transcriptPath": agy_tp.to_str().unwrap(), "terminationReason": "NO_TOOL_CALL"
    });
    let raw_agy = serde_json::to_vec(&agy_stop_payload).unwrap();
    let DecodeDecision::Emitted(agy_events) =
        decode_hook_payload(&raw_agy, "antigravity", "Stop", &ctx, 1_792_411_200)
            .expect("agy stop hook")
    else {
        panic!("expected agy stop hook to emit");
    };
    assert_eq!(agy_events.len(), 1);
    assert_eq!(agy_events[0].agent.session_id, "project:/Users/dev/sonori");
    assert_eq!(agy_events[0].body_text, "Antigravity 改动已验证完成。");
    assert_eq!(
        agy_events[0].task_context.as_deref(),
        Some("本轮指令=去除开场音并保留结束新闻播报 | 执行动作=edit_file,run_command")
    );
    let agy_loc = agy_events[0].locator.as_ref().expect("antigravity locator");
    assert_eq!(agy_loc.conversation_key.platform, "antigravity");
    assert_eq!(agy_loc.conversation_key.session_key, "conv-333-xyz");
    assert_eq!(agy_loc.cwd.as_deref(), Some("/Users/dev/sonori"));
    assert_eq!(
        agy_loc.host_bundle_id.as_deref(),
        Some("com.google.antigravity")
    );
}

#[test]
fn hook_wire_parses_client_locator_headers_and_rejects_flag_injection() {
    let body = serde_json::to_vec(&serde_json::json!({
        "hook_event_name": "Stop", "session_id": "sess-wire-42", "turn_id": "turn-1",
        "cwd": "/Users/dev/sonori", "last_assistant_message": "完成线缆定位解析。"
    }))
    .unwrap();
    let raw = format!(
        "POST /hook?agent=codex&event=Stop HTTP/1.1\r\nAuthorization: Bearer tok-secret-123456789012345678901234\r\nContent-Length: {}\r\nX-Sonori-Client-Pid: 48210\r\nX-Sonori-Tty: /dev/ttys012\r\nX-Sonori-Term-Program: ghostty\r\nX-Sonori-Herdr-Pane: -injected-flag\r\nX-Sonori-Tmux-Pane: %7\r\n\r\n",
        body.len()
    );
    let mut wire = raw.into_bytes();
    wire.extend_from_slice(&body);
    let ep = HookEndpoint {
        tokens: vec!["tok-secret-123456789012345678901234".to_string()],
        ..Default::default()
    };
    let mut prefs = SourcePreferences::default();
    prefs.hook_enabled_sources.insert("codex".to_string());
    let mut seen = BTreeSet::new();
    let (status, events) = ep.process_wire_request(&wire, &prefs, &mut seen, 1_792_500_000);
    assert_eq!(status, HookStatus::Created);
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
    let agy_tp = PathBuf::from(
        "/Users/test/.gemini/antigravity/brain/conv-arc-4/.system_generated/logs/transcript.jsonl",
    );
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
    ctx.in_memory_transcripts
        .insert(agy_tp.clone(), (agy_lines.join("\n") + "\n").into_bytes());
    let agy_payload = serde_json::json!({
        "conversationId": "conv-arc-4", "transcriptPath": agy_tp.to_str().unwrap(), "terminationReason": "NO_TOOL_CALL"
    });
    let DecodeDecision::Emitted(agy_evs) = decode_hook_payload(
        &serde_json::to_vec(&agy_payload).unwrap(),
        "antigravity",
        "Stop",
        &ctx,
        1_792_500_100,
    )
    .expect("decode 4-turn antigravity")
    else {
        panic!("expected 4-turn antigravity emission")
    };
    assert_eq!(agy_evs[0].agent.session_id, "project:/Users/dev/sonori");
    assert_eq!(
        agy_evs[0].locator.as_ref().and_then(|l| l.cwd.as_deref()),
        Some("/Users/dev/sonori")
    );
    let agy_ctx = agy_evs[0].task_context.as_deref().expect("agy multi-turn context");
    assert!(agy_ctx.contains("会话轮次=第4轮"), "{agy_ctx}");
    assert!(
        agy_ctx.contains("立项初衷=重构语音播报管道，消除机械前缀并串联全对话脉络"),
        "{agy_ctx}"
    );
    assert!(
        agy_ctx.contains("已完成脉络=第1轮:已完成流式读取器架构设计"),
        "{agy_ctx}"
    );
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
    ctx.in_memory_transcripts.insert(
        codex_tp.clone(),
        (codex_lines.join("\n") + "\n").into_bytes(),
    );
    let codex_payload = serde_json::json!({
        "hook_event_name": "Stop", "session_id": "codex-big", "turn_id": "turn-3", "transcript_path": codex_tp.to_str().unwrap()
    });
    let DecodeDecision::Emitted(codex_evs) = decode_hook_payload(
        &serde_json::to_vec(&codex_payload).unwrap(),
        "codex",
        "Stop",
        &ctx,
        1_792_500_200,
    )
    .expect("decode 3-turn codex")
    else {
        panic!("expected 3-turn codex emission")
    };
    assert_eq!(codex_evs[0].agent.session_id, "project:/Users/dev/sonori");
    assert_eq!(codex_evs[0].body_text, "全部回归检查已通过。");
    let codex_ctx = codex_evs[0]
        .task_context
        .as_deref()
        .expect("codex multi-turn context");
    assert!(codex_ctx.contains("会话轮次=第3轮"), "{codex_ctx}");
    assert!(
        codex_ctx.contains("立项初衷=建立零驻留全对话流式读取管道"),
        "{codex_ctx}"
    );
    assert!(
        codex_ctx.contains(
            "已完成脉络=第1轮:已完成流式读取模块初版实现；第2轮:已补充超大行跳过验证"
        ),
        "{codex_ctx}"
    );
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
    ]
    .join("\n")
        + "\n";
    let dsh_evs = dsh_feed
        .ingest_raw_jsonl_bytes("dsh-arc.jsonl", dsh_raw.as_bytes(), 1_792_500_300)
        .expect("dsh multi-turn");
    assert_eq!(dsh_evs.len(), 2);
    let dsh_ctx = dsh_evs[1]
        .task_context
        .as_deref()
        .expect("dsh turn 2 context");
    assert!(
        dsh_ctx.contains("会话轮次=第2轮")
            && dsh_ctx.contains("立项初衷=统一多轮会话简报脉络")
            && dsh_ctx.contains("已完成脉络=第1轮:已完成首轮状态建模"),
        "{dsh_ctx}"
    );
}

#[test]
fn antigravity_recovers_oversized_full_cwd_and_nested_metadata_paths() {
    let mut ctx = HookDecodeContext::default();
    let dir = PathBuf::from(
        "/Users/test/.gemini/antigravity/brain/conv-full-cwd/.system_generated/logs",
    );
    let (compact_path, full_path) = (dir.join("transcript.jsonl"), dir.join("transcript_full.jsonl"));
    let pad = "P".repeat(300 * 1024);
    ctx.in_memory_transcripts.insert(
        compact_path.clone(),
        [
            "{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>Inspect large prompt</USER_REQUEST>\",\"truncated_fields\":[\"content\"]}",
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Short\",\"truncated_fields\":[\"content\"]}",
        ]
        .join("\n")
        .into_bytes(),
    );
    ctx.in_memory_transcripts.insert(
        full_path,
        [
            format!("{{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>{pad}</USER_REQUEST>\\n<user_information>\\nCommand Working Directory: /Users/dev/sonori\\n</user_information>\"}}"),
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Full planner reply after oversized prompt.\"}".to_string(),
        ]
        .join("\n")
        .into_bytes(),
    );
    let payload = serde_json::json!({
        "conversationId": "conv-full-cwd",
        "transcriptPath": compact_path.to_str().unwrap(),
        "terminationReason": "NO_TOOL_CALL"
    });
    let DecodeDecision::Emitted(evs) = decode_hook_payload(
        &serde_json::to_vec(&payload).unwrap(),
        "antigravity",
        "Stop",
        &ctx,
        1_792_500_400,
    )
    .unwrap()
    else {
        panic!("expected emitted")
    };
    assert_eq!(evs[0].agent.session_id, "project:/Users/dev/sonori");
    assert_eq!(
        evs[0].locator.as_ref().and_then(|l| l.cwd.as_deref()),
        Some("/Users/dev/sonori")
    );
    assert_eq!(
        evs[0].body_text,
        "Full planner reply after oversized prompt."
    );

    let sys_compact = PathBuf::from(
        "/Users/test/.gemini/antigravity/brain/conv-sys/.system_generated/logs/transcript.jsonl",
    );
    ctx.in_memory_transcripts.insert(
        sys_compact.clone(),
        [
            "{\"step_index\":0,\"type\":\"SYSTEM\",\"source\":\"SYSTEM\",\"content\":\"<user_information>\\nActive Workspaces:\\n- /Users/dev/sys-ws\\n</user_information>\"}",
            "{\"step_index\":1,\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"Hello\"}",
            "{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"source\":\"MODEL\",\"content\":\"Done.\"}",
        ]
        .join("\n")
        .into_bytes(),
    );
    for (extra, expected_cwd) in [
        (
            serde_json::json!({"trajectoryMetadata": {"workspacePath": "file:///Users/dev/meta-ws"}}),
            "/Users/dev/meta-ws",
        ),
        (
            serde_json::json!({"metadata": {"workspace": "file:///Users/dev/nested-ws"}}),
            "/Users/dev/nested-ws",
        ),
        (
            serde_json::json!({"metadata": {"cwd": "relative/invalid"}}),
            "/Users/dev/sys-ws",
        ),
    ] {
        let mut p = serde_json::json!({ "conversationId": "conv-sys", "transcriptPath": sys_compact.to_str().unwrap() });
        for (k, v) in extra.as_object().unwrap() {
            p.as_object_mut().unwrap().insert(k.clone(), v.clone());
        }
        let DecodeDecision::Emitted(evs) = decode_hook_payload(
            &serde_json::to_vec(&p).unwrap(),
            "antigravity",
            "Stop",
            &ctx,
            1_792_500_401,
        )
        .unwrap()
        else {
            panic!("expected emitted")
        };
        assert_eq!(evs[0].agent.session_id, format!("project:{expected_cwd}"));
        assert_eq!(
            evs[0].locator.as_ref().and_then(|l| l.cwd.as_deref()),
            Some(expected_cwd)
        );
    }
}
