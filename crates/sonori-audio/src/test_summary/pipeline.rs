use crate::summary::{
    build_summary_http_request, build_summary_http_request_with_model, extract_valid_text,
    format_news_broadcast, parse_summary_http_response, resolve_project_name, SummaryCache,
    SummaryCompletionEnvelope, SummaryError, SummaryJob, SummaryLengthValidator, SummaryOutcome,
    SummaryPipeline,
};
use crate::tiers::BroadcastTier;
use sonori_contract::{SpeakerIdentity, SummaryForm, SummaryProvider};

use super::golden::MockTransport;

#[test]
fn summary_cache_never_caches_failures_and_manual_retry_bypasses_cache() {
    let mut pipeline = SummaryPipeline::new();
    let mut job = SummaryJob {
        report_id: "rep-cache-1".into(),
        speaker_title: "Codex".into(),
        is_opening: false,
        manual_retry: false,
        raw_body: "すべてのテストが正常に完了しました。".into(),
        task_context: "ctx".into(),
        persona_prompt: "persona".into(),
        persona_id: None,
        triage_plan: None,
        reading_mode_original_language: false,
        target_lang: "ja".into(),
        voice_locale: Some("ja-JP".into()),
        form: SummaryForm::Short,
        primary_provider: SummaryProvider::Qwen,
        fallback_provider: None,
        cancelled: false,
    };

    let mut fail_transport = MockTransport::new(
        vec![SummaryCompletionEnvelope {
            http_status: 502,
            finish_reason: None,
            has_tool_calls: false,
            text: None,
        }],
        vec![],
    );
    let first = pipeline.execute(&job, &mut fail_transport);
    assert!(matches!(first, SummaryOutcome::Failed { .. }));
    assert!(pipeline.cache.is_empty(), "failures must never be cached");

    let mut ok_transport = MockTransport::new(
        vec![
            SummaryCompletionEnvelope {
                http_status: 200,
                finish_reason: Some("stop".into()),
                has_tool_calls: false,
                text: Some("初回の要約が正常に完了しました。".into()),
            },
            SummaryCompletionEnvelope {
                http_status: 200,
                finish_reason: Some("stop".into()),
                has_tool_calls: false,
                text: Some("手動リトライで再生成された要約です。".into()),
            },
        ],
        vec![],
    );
    let second = pipeline.execute(&job, &mut ok_transport);
    assert!(matches!(
        second,
        SummaryOutcome::Ready {
            from_cache: false,
            primary_calls: 1,
            ..
        }
    ));

    let cached_hit = pipeline.execute(&job, &mut ok_transport);
    assert!(matches!(
        cached_hit,
        SummaryOutcome::Ready {
            from_cache: true,
            primary_calls: 0,
            ..
        }
    ));

    job.manual_retry = true;
    let retry_hit = pipeline.execute(&job, &mut ok_transport);
    match retry_hit {
        SummaryOutcome::Ready {
            text,
            from_cache,
            primary_calls,
            ..
        } => {
            assert!(!from_cache);
            assert_eq!(primary_calls, 1);
            assert_eq!(text, "手動リトライで再生成された要約です。");
        }
        other => panic!("expected Ready on manual retry, got {other:?}"),
    }
}

#[test]
fn reading_original_language_falls_back_to_validated_raw_body_when_summary_fails() {
    let mut pipeline = SummaryPipeline::new();
    let job = SummaryJob {
        report_id: "rep-orig-1".into(),
        speaker_title: "Codex".into(),
        is_opening: false,
        manual_retry: false,
        raw_body: "すべてのテストが正常に完了しました。".into(),
        task_context: "ctx".into(),
        persona_prompt: "persona".into(),
        persona_id: None,
        triage_plan: None,
        reading_mode_original_language: true,
        target_lang: "ja".into(),
        voice_locale: Some("ja-JP".into()),
        form: SummaryForm::Short,
        primary_provider: SummaryProvider::Qwen,
        fallback_provider: None,
        cancelled: false,
    };
    let mut transport = MockTransport::new(
        vec![SummaryCompletionEnvelope {
            http_status: 500,
            finish_reason: None,
            has_tool_calls: false,
            text: None,
        }],
        vec![],
    );
    let outcome = pipeline.execute(&job, &mut transport);
    match outcome {
        SummaryOutcome::Ready {
            text,
            used_raw_body_fallback,
            ..
        } => {
            assert!(used_raw_body_fallback);
            assert_eq!(text, "すべてのテストが正常に完了しました。");
        }
        other => panic!("expected raw body fallback Ready, got {other:?}"),
    }
}

#[test]
fn news_broadcast_omits_slug_prefixes_and_caps_at_three_sentences() {
    let codex_proj = SpeakerIdentity {
        source: "codex".into(),
        session_id: "project:/Users/dev/sonori".into(),
    };
    let dsh_proj = SpeakerIdentity {
        source: "deepseek-harness".into(),
        session_id: "project:/Users/dev/agent-fleet".into(),
    };
    assert_eq!(resolve_project_name(&codex_proj), "sonori");
    assert_eq!(resolve_project_name(&dsh_proj), "agent-fleet");

    let broadcast = format_news_broadcast(
        "sonori",
        "Antigravity 快讯，围绕桌面语音播报链路的多轮改造已进入收尾阶段。第二句说明整体进展顺畅且耗时仅 3.5 秒。第三句确认全部离线门禁验证均已通过。第四句多余细节不应被播报。",
    );
    assert!(!broadcast.contains("sonori 快讯"));
    assert!(!broadcast.contains("Antigravity 快讯"));
    assert!(!broadcast.contains("Antigravity"));
    assert!(broadcast.contains("3.5 秒"));
    assert!(broadcast.contains("第三句"));
    assert!(!broadcast.contains("第四句"));
    assert!(SummaryLengthValidator::japanese_sentence_count(&broadcast) <= 3);

    let (url, headers, raw_body) = build_summary_http_request(
        SummaryProvider::Openai,
        "sk-test",
        "系统规约\n\n=== 回报材料 ===\n播报提示词",
    );
    assert_eq!(url, "https://api.openai.com/v1/chat/completions");
    assert!(headers
        .iter()
        .any(|(k, v)| k == "Authorization" && v == "Bearer sk-test"));
    let parsed: serde_json::Value = serde_json::from_slice(&raw_body).expect("valid json payload");
    assert_eq!(parsed["model"], "gpt-5.6-luna");
    assert_eq!(parsed["store"], false);
    assert_eq!(parsed["reasoning_effort"], "low");
    assert_eq!(parsed["max_completion_tokens"], 1024);
    assert_eq!(parsed["messages"][0]["role"], "developer");
    assert_eq!(parsed["messages"][0]["content"], "系统规约");
    assert_eq!(parsed["messages"][1]["role"], "user");
    assert_eq!(parsed["messages"][1]["content"], "播报提示词");
    assert!(parsed.get("temperature").is_none());

    let (_, _, custom_body) = build_summary_http_request_with_model(
        SummaryProvider::Openai,
        "sk-test",
        "系统规约\n\n=== 回报材料 ===\n播报提示词",
        Some("gpt-4o"),
    );
    let custom_parsed: serde_json::Value = serde_json::from_slice(&custom_body).unwrap();
    assert_eq!(custom_parsed["model"], "gpt-4o");
    assert_eq!(custom_parsed["temperature"], 0.7);
    assert!(custom_parsed.get("reasoning_effort").is_none());

    let mut sample_job = SummaryJob {
        report_id: "rep-briefing".into(),
        speaker_title: "sonori".into(),
        is_opening: false,
        manual_retry: false,
        raw_body: "已完成第三步验证。".into(),
        task_context: "会话轮次=第3轮 | 立项初衷=重塑新闻播报简讯体验 | 已完成脉络=第1轮:梳理协议；第2轮:流式解析 | 本轮指令=继续".into(),
        persona_prompt: "先说风险代价".into(),
        persona_id: Some("reviewer".into()),
        triage_plan: None,
        reading_mode_original_language: false,
        target_lang: "zh-CN".into(),
        voice_locale: Some("zh-CN".into()),
        form: SummaryForm::Short,
        primary_provider: SummaryProvider::Openai,
        fallback_provider: None,
        cancelled: false,
    };
    let prompt = SummaryPipeline::build_initial_prompt(&sample_job);
    let (sys, user) = crate::briefing::split_editorial_prompt(&prompt);
    let sys_text = sys.expect("system split present");
    assert!(sys_text.contains("毒舌主审"));
    assert!(sys_text.contains("先说风险代价"));
    assert!(!sys_text.contains("新闻联播"));
    assert!(!user.contains("立项初衷=重塑新闻播报简讯体验"));
    assert!(user.contains("会话轮次=第3轮"));

    sample_job.persona_id = Some("coquettish".into());
    sample_job.persona_prompt.clear();
    let retired_prompt = SummaryPipeline::build_initial_prompt(&sample_job);
    assert!(retired_prompt.contains(BroadcastTier::WireFlash.display_name()));
    assert!(!retired_prompt.contains("清甜"));

    sample_job.task_context = "会话轮次=第1轮 | 立项初衷=重塑简报语气 | 本轮指令=启动".into();
    let turn1_prompt = SummaryPipeline::build_initial_prompt(&sample_job);
    assert!(turn1_prompt.contains("立项初衷=重塑简报语气"));
}

#[test]
fn deepseek_gemini_and_qwen_requests_and_responses_follow_provider_specs() {
    let (ds_url, ds_headers, ds_body) = build_summary_http_request(
        SummaryProvider::Deepseek,
        "fixture-key",
        "编辑规则\n\n=== 回报材料 ===\n简报与语音摘要",
    );
    assert_eq!(ds_url, "https://api.deepseek.com/chat/completions");
    assert!(ds_headers.contains(&("Authorization".into(), "Bearer fixture-key".into())));
    let ds_json: serde_json::Value = serde_json::from_slice(&ds_body).unwrap();
    assert_eq!(ds_json["model"], "deepseek-flash");
    assert_eq!(ds_json["thinking"]["type"], "disabled");
    assert_eq!(ds_json["temperature"], 0.7);
    assert_eq!(ds_json["messages"][0]["role"], "system");
    assert_eq!(ds_json["messages"][1]["role"], "user");
    let ds_resp = parse_summary_http_response(
        SummaryProvider::Deepseek,
        200,
        br#"{"choices":[{"finish_reason":"stop","message":{"content":"Ready.","reasoning_content":"Do not read."}}]}"#,
    );
    assert_eq!(ds_resp.text.as_deref(), Some("Ready."));
    assert_eq!(ds_resp.finish_reason.as_deref(), Some("stop"));

    let (gm_url, gm_headers, gm_body) = build_summary_http_request(
        SummaryProvider::Gemini,
        "gm-key",
        "案头指令\n\n=== 回报材料 ===\n测试已跑通。",
    );
    assert_eq!(gm_url, "https://generativelanguage.googleapis.com/v1/interactions");
    assert!(gm_headers.contains(&("x-goog-api-key".into(), "gm-key".into())));
    assert!(gm_headers.contains(&("Api-Revision".into(), "2026-05-20".into())));
    let gm_json: serde_json::Value = serde_json::from_slice(&gm_body).unwrap();
    assert_eq!(gm_json["model"], "gemini-3.5-flash-lite");
    assert_eq!(gm_json["store"], false);
    assert_eq!(gm_json["stream"], false);
    assert_eq!(gm_json["system_instruction"], "案头指令");
    assert_eq!(gm_json["input"], "测试已跑通。");
    assert_eq!(gm_json["generation_config"]["thinking_level"], "low");
    assert_eq!(gm_json["generation_config"]["max_output_tokens"], 1024);
    assert!(gm_json.get("temperature").is_none());

    let gm_steps_resp = parse_summary_http_response(
        SummaryProvider::Gemini,
        200,
        r#"{
            "status": "COMPLETED",
            "steps": [
                { "type": "thought", "content": [{ "type": "thought", "text": "internal thought" }] },
                { "type": "model_output", "content": [{ "type": "text", "text": "核心测试全过，等你拍板。" }] }
            ]
        }"#.as_bytes(),
    );
    assert_eq!(gm_steps_resp.finish_reason.as_deref(), Some("stop"));
    assert_eq!(gm_steps_resp.text.as_deref(), Some("核心测试全过，等你拍板。"));

    let gm_incomplete = parse_summary_http_response(
        SummaryProvider::Gemini,
        200,
        r#"{ "status": "REQUIRES_CONTINUATION", "steps": [{ "type": "model_output", "content": [{ "type": "text", "text": "截断" }] }] }"#.as_bytes(),
    );
    assert!(matches!(
        extract_valid_text(&gm_incomplete),
        Err(SummaryError::Truncated(_))
    ));

    let gm_candidates = parse_summary_http_response(
        SummaryProvider::Gemini,
        200,
        r#"{ "candidates": [{ "finishReason": "STOP", "content": { "parts": [{ "thought": true, "text": "skip" }, { "text": "干净结论。" }] } }] }"#.as_bytes(),
    );
    assert_eq!(gm_candidates.text.as_deref(), Some("干净结论。"));

    let (qw_url, _, qw_body) = build_summary_http_request(
        SummaryProvider::Qwen,
        "qw-key",
        "系统\n\n=== 回报材料 ===\n内容",
    );
    assert_eq!(
        qw_url,
        "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions"
    );
    let qw_json: serde_json::Value = serde_json::from_slice(&qw_body).unwrap();
    assert_eq!(qw_json["model"], "qwen-turbo");
    assert_eq!(qw_json["temperature"], 0.7);
    assert_eq!(qw_json["messages"][0]["role"], "system");

    assert!(SummaryLengthValidator::validate(
        "第一句。第二句。第三句。第四句。第五句。",
        "zh-CN",
        SummaryForm::Short
    )
    .is_ok());
    assert!(SummaryLengthValidator::validate(
        "一文目です。二文目です。三文目です。",
        "ja",
        SummaryForm::Short
    )
    .is_err());
}

#[test]
fn summary_cache_canonicalizes_style_and_trimmed_prompt_and_separates_providers() {
    assert_eq!(SummaryCache::SCHEMA_VERSION, "v8");
    let mut pipeline = SummaryPipeline::new();
    let mut job = SummaryJob {
        report_id: "rep-canon-1".into(),
        speaker_title: "Codex".into(),
        is_opening: false,
        manual_retry: false,
        raw_body: "すべてのテストが正常に完了しました。".into(),
        task_context: String::new(),
        persona_prompt: "  簡潔に  ".into(),
        persona_id: None,
        triage_plan: None,
        reading_mode_original_language: false,
        target_lang: "ja".into(),
        voice_locale: Some("ja-JP".into()),
        form: SummaryForm::Short,
        primary_provider: SummaryProvider::Qwen,
        fallback_provider: None,
        cancelled: false,
    };
    let ok_env = SummaryCompletionEnvelope {
        http_status: 200,
        finish_reason: Some("stop".into()),
        has_tool_calls: false,
        text: Some("テストが正常に完了しました。".into()),
    };
    let mut transport = MockTransport::new(
        vec![ok_env.clone()],
        vec![ok_env.clone(), ok_env],
    );

    let first = pipeline.execute(&job, &mut transport);
    assert!(matches!(first, SummaryOutcome::Ready { from_cache: false, primary_calls: 1, .. }));

    job.persona_id = Some("standard".into());
    job.persona_prompt = "簡潔に".into();
    let hit_standard = pipeline.execute(&job, &mut transport);
    assert!(matches!(hit_standard, SummaryOutcome::Ready { from_cache: true, primary_calls: 0, .. }));

    job.persona_id = Some("sultry".into());
    let hit_retired = pipeline.execute(&job, &mut transport);
    assert!(matches!(hit_retired, SummaryOutcome::Ready { from_cache: true, primary_calls: 0, .. }));

    job.primary_provider = SummaryProvider::Openai;
    let miss_provider = pipeline.execute(&job, &mut transport);
    assert!(matches!(miss_provider, SummaryOutcome::Ready { from_cache: false, primary_calls: 1, .. }));

    job.triage_plan = Some(crate::triage::plan_locally(
        "报错已解决，卡点已解，全绿顺利通过！",
        Some("会话轮次=第2轮 | 本轮指令=排查报错"),
        false,
    ));
    let miss_tier = pipeline.execute(&job, &mut transport);
    assert!(matches!(miss_tier, SummaryOutcome::Ready { from_cache: false, primary_calls: 1, .. }));
}
