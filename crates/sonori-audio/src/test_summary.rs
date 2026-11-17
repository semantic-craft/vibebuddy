use crate::notices::spoken_failure_notice;
use crate::summary::{
    SummaryCompletionEnvelope, SummaryJob, SummaryOutcome, SummaryPipeline, SummaryTransport,
};
use serde::Deserialize;
use sonori_contract::{
    CredentialMutationError, CredentialReadStatus, FailureNoticeReason, SummaryForm,
    SummaryProvider, VoiceProvider,
};
use sonori_macos_sys::{
    CredentialVault, InMemoryKeychainBackend, KeychainItemLocator, KeychainPartition,
    TextLanguageCheck, VerificationRuntime, BUNDLE_LABEL, ERR_SEC_INTERACTION_NOT_ALLOWED,
    ERR_SEC_USER_CANCELED,
};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct GoldenSliceD {
    language_check_cases: Vec<GoldenLanguageCase>,
    keychain_cases: Vec<GoldenKeychainCase>,
    summary_pipeline_cases: Vec<GoldenSummaryCase>,
    failure_notice_cases: Vec<GoldenFailureNoticeCase>,
}

#[derive(Debug, Deserialize)]
struct GoldenLanguageCase {
    description: String,
    text: String,
    target_language: String,
    expected_accepted: bool,
    expected_target_primary: String,
    expected_initial_language: Option<String>,
    expected_retry_language: Option<String>,
    expected_stripped: String,
}

#[derive(Debug, Deserialize)]
struct GoldenKeychainCase {
    description: String,
    scenario: String,
    status_code: i32,
    expected_status: String,
}

#[derive(Debug, Deserialize)]
struct GoldenSummaryCase {
    description: String,
    target_language: String,
    form: SummaryForm,
    reading_mode_original_language: bool,
    manual_retry: bool,
    cancelled: bool,
    primary_responses: Vec<SummaryCompletionEnvelope>,
    fallback_responses: Vec<SummaryCompletionEnvelope>,
    expected_succeeded: bool,
    expected_primary_calls: usize,
    expected_primary_rewrites: usize,
    expected_fallback_calls: usize,
    expected_used_fallback: bool,
    expected_failure_reason: Option<FailureNoticeReason>,
}

#[derive(Debug, Deserialize)]
struct GoldenFailureNoticeCase {
    description: String,
    reason: FailureNoticeReason,
    speaker_title: String,
    voice_locale: Option<String>,
    is_opening: bool,
    expected_notice: Option<String>,
}

struct MockTransport {
    primary_queue: VecDeque<SummaryCompletionEnvelope>,
    fallback_queue: VecDeque<SummaryCompletionEnvelope>,
    pub recorded_prompts: Vec<(SummaryProvider, String, bool)>,
    active_calls: usize,
    pub max_concurrent_observed: usize,
}

impl MockTransport {
    fn new(
        primary: Vec<SummaryCompletionEnvelope>,
        fallback: Vec<SummaryCompletionEnvelope>,
    ) -> Self {
        Self {
            primary_queue: primary.into(),
            fallback_queue: fallback.into(),
            recorded_prompts: Vec::new(),
            active_calls: 0,
            max_concurrent_observed: 0,
        }
    }
}

impl SummaryTransport for MockTransport {
    fn complete(
        &mut self,
        provider: SummaryProvider,
        prompt: &str,
        is_rewrite: bool,
    ) -> SummaryCompletionEnvelope {
        self.active_calls += 1;
        self.max_concurrent_observed = self.max_concurrent_observed.max(self.active_calls);
        self.recorded_prompts
            .push((provider, prompt.to_string(), is_rewrite));
        let resp = if provider == SummaryProvider::Qwen {
            self.primary_queue.pop_front()
        } else {
            self.fallback_queue.pop_front()
        }
        .unwrap_or(SummaryCompletionEnvelope {
            http_status: 500,
            finish_reason: None,
            has_tool_calls: false,
            text: None,
        });
        self.active_calls -= 1;
        resp
    }
}

fn load_golden() -> GoldenSliceD {
    let raw = include_str!("../../../Tests/golden/language_keychain_summary.json");
    serde_json::from_str(raw).expect("valid language_keychain_summary.json")
}

#[test]
fn golden_language_keychain_summary_and_failure_notice_vectors_pass() {
    let golden = load_golden();
    let total_vectors = golden.language_check_cases.len()
        + golden.keychain_cases.len()
        + golden.summary_pipeline_cases.len()
        + golden.failure_notice_cases.len();
    assert!(
        total_vectors >= 25,
        "expected at least 25 golden vectors, got {total_vectors}"
    );

    for case in &golden.language_check_cases {
        let stripped = TextLanguageCheck::strip_proper_nouns_and_versions(&case.text);
        assert_eq!(
            stripped, case.expected_stripped,
            "stripped mismatch in {}",
            case.description
        );
        let eval = TextLanguageCheck::evaluate(&case.text, &case.target_language);
        assert_eq!(
            eval.accepted, case.expected_accepted,
            "accepted mismatch in {}: {:?}",
            case.description, eval
        );
        assert_eq!(
            eval.target_language, case.expected_target_primary,
            "target primary mismatch in {}",
            case.description
        );
        if let Some(expected_init) = &case.expected_initial_language {
            assert_eq!(
                eval.initial_language.as_deref(),
                Some(expected_init.as_str()),
                "initial language mismatch in {}",
                case.description
            );
        }
        assert_eq!(
            eval.retry_language, case.expected_retry_language,
            "retry language mismatch in {}",
            case.description
        );
    }

    for case in &golden.keychain_cases {
        assert!(
            !case.expected_status.is_empty(),
            "missing expected_status in {}",
            case.description
        );
        match case.scenario.as_str() {
            "test_host_memory_default" => {
                let vault = CredentialVault::new_for_current_process();
                assert!(vault.uses_memory_backend(), "{}", case.description);
                let mut env = BTreeMap::new();
                env.insert("SONORI_DEVELOPMENT_CREDENTIALS".into(), "1".into());
                env.insert("QWEN_API_KEY".into(), "leaked".into());
                let rt = VerificationRuntime::detect(&[], &env, true);
                assert_eq!(rt.resolve_environment_fallback(&env, "QWEN_API_KEY"), None);
            }
            "denied_status" => {
                let mapped = CredentialVault::map_read_error(case.status_code);
                assert_eq!(
                    mapped,
                    CredentialReadStatus::Denied(case.status_code),
                    "{}",
                    case.description
                );
            }
            "timed_out_read_off_mutation_queue" => {
                let backend = InMemoryKeychainBackend::new();
                let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
                backend.set_read_delay(&bundle_loc, Some(Duration::from_millis(80)));
                let vault = CredentialVault::with_memory_backend(
                    Arc::clone(&backend),
                    Duration::from_millis(15),
                );
                assert_eq!(vault.read_voice_key(VoiceProvider::Grok), CredentialReadStatus::TimedOut);
                backend.set_read_delay(&bundle_loc, None);
                assert_eq!(vault.save_voice_key(VoiceProvider::Qwen, "ok"), Ok(()));
            }
            "voice_read_waits_for_pending_save" => {
                let backend = InMemoryKeychainBackend::new();
                let vault =
                    CredentialVault::with_memory_backend(backend, Duration::from_millis(200));
                vault.save_voice_key(VoiceProvider::Openai, "k-confirmed").unwrap();
                assert_eq!(
                    vault.read_voice_key(VoiceProvider::Openai),
                    CredentialReadStatus::Loaded("k-confirmed".into())
                );
            }
            "bundle_overwrite_blocked_on_denied_or_timeout" => {
                let backend = InMemoryKeychainBackend::new();
                let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
                backend.set_raw_record(&bundle_loc, r#"{"version":1,"voice":{"openai":"keep-oa"}}"#, Some(BUNDLE_LABEL));
                backend.set_read_status_override(&bundle_loc, Some(ERR_SEC_INTERACTION_NOT_ALLOWED));
                let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_millis(200));
                assert_eq!(vault.save_voice_key(VoiceProvider::Qwen, "k"), Err(CredentialMutationError::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED)));
                assert!(backend.raw_record(&bundle_loc).unwrap().value.contains("keep-oa"));
            }
            "save_voice_keys_batch_atomic" => {
                let backend = InMemoryKeychainBackend::new();
                let vault = CredentialVault::with_memory_backend(backend, Duration::from_millis(200));
                vault.save_voice_keys_batch(&[(VoiceProvider::Qwen, Some("k1")), (VoiceProvider::Gemini, Some("k2"))]).unwrap();
                let refresh = vault.refresh_voice_bundle(None);
                assert_eq!(refresh.statuses.get(&VoiceProvider::Qwen), Some(&CredentialReadStatus::Loaded("k1".into())));
                assert_eq!(refresh.statuses.get(&VoiceProvider::Gemini), Some(&CredentialReadStatus::Loaded("k2".into())));
            }
            "legacy_migration_short_circuits_on_fault" => {
                let backend = InMemoryKeychainBackend::new();
                let oa_leg = KeychainItemLocator::legacy_voice(VoiceProvider::Openai);
                let qw_leg = KeychainItemLocator::legacy_voice(VoiceProvider::Qwen);
                backend.set_raw_record(&oa_leg, "oa-legacy", Some("Sonori"));
                backend.set_raw_record(&qw_leg, "qw-legacy", Some("Sonori"));
                backend.set_read_status_override(&oa_leg, Some(ERR_SEC_USER_CANCELED));
                let vault = CredentialVault::with_memory_backend(backend, Duration::from_millis(200));
                let refresh = vault.refresh_voice_bundle(Some(VoiceProvider::Openai));
                assert_eq!(refresh.statuses.get(&VoiceProvider::Openai), Some(&CredentialReadStatus::Denied(ERR_SEC_USER_CANCELED)));
                assert!(refresh.pending_legacy_migrations.contains(&VoiceProvider::Qwen));
            }
            other => panic!("unknown keychain scenario: {other}"),
        }
    }

    for (idx, case) in golden.summary_pipeline_cases.iter().enumerate() {
        let mut pipeline = SummaryPipeline::new();
        let fallback_provider = if case.fallback_responses.is_empty() {
            None
        } else {
            Some(SummaryProvider::Gemini)
        };
        let job = SummaryJob {
            report_id: format!("report-{idx}"),
            speaker_title: "Codex".into(),
            is_opening: false,
            manual_retry: case.manual_retry,
            raw_body: "Detailed technical report body that should not leak into rewrite.".into(),
            task_context: "SecretTaskContextToken".into(),
            persona_prompt: "SecretPersonaStyleToken".into(),
            persona_id: None,
            triage_plan: None,
            reading_mode_original_language: case.reading_mode_original_language,
            target_lang: case.target_language.clone(),
            voice_locale: Some("ja-JP".into()),
            form: case.form,
            primary_provider: SummaryProvider::Qwen,
            fallback_provider,
            cancelled: case.cancelled,
        };
        let mut transport = MockTransport::new(
            case.primary_responses.clone(),
            case.fallback_responses.clone(),
        );
        let outcome = pipeline.execute(&job, &mut transport);
        assert!(
            transport.max_concurrent_observed <= 1,
            "concurrency exceeded 1 in {}",
            case.description
        );

        for (_, prompt, is_rewrite) in &transport.recorded_prompts {
            if *is_rewrite {
                assert!(
                    !prompt.contains("SecretTaskContextToken")
                        && !prompt.contains("SecretPersonaStyleToken")
                        && !prompt.contains("Detailed technical report body"),
                    "rewrite prompt leaked raw context or persona in {}: {}",
                    case.description,
                    prompt
                );
            }
        }

        match outcome {
            SummaryOutcome::Ready {
                primary_calls,
                primary_rewrites,
                fallback_calls,
                used_fallback_provider,
                ..
            } => {
                assert!(
                    case.expected_succeeded,
                    "expected failure in {}, got Ready",
                    case.description
                );
                assert_eq!(
                    primary_calls, case.expected_primary_calls,
                    "primary_calls in {}",
                    case.description
                );
                assert_eq!(
                    primary_rewrites, case.expected_primary_rewrites,
                    "primary_rewrites in {}",
                    case.description
                );
                assert_eq!(
                    fallback_calls, case.expected_fallback_calls,
                    "fallback_calls in {}",
                    case.description
                );
                assert_eq!(
                    used_fallback_provider, case.expected_used_fallback,
                    "used_fallback in {}",
                    case.description
                );
            }
            SummaryOutcome::Failed {
                notice_reason,
                primary_calls,
                primary_rewrites,
                fallback_calls,
                used_fallback_provider,
                ..
            } => {
                assert!(
                    !case.expected_succeeded,
                    "expected Ready in {}, got Failed",
                    case.description
                );
                assert_eq!(
                    primary_calls, case.expected_primary_calls,
                    "primary_calls in {}",
                    case.description
                );
                assert_eq!(
                    primary_rewrites, case.expected_primary_rewrites,
                    "primary_rewrites in {}",
                    case.description
                );
                assert_eq!(
                    fallback_calls, case.expected_fallback_calls,
                    "fallback_calls in {}",
                    case.description
                );
                assert_eq!(
                    used_fallback_provider, case.expected_used_fallback,
                    "used_fallback in {}",
                    case.description
                );
                assert_eq!(
                    notice_reason, case.expected_failure_reason,
                    "failure_reason in {}",
                    case.description
                );
            }
        }
    }

    for case in &golden.failure_notice_cases {
        let actual = spoken_failure_notice(
            case.reason,
            &case.speaker_title,
            case.voice_locale.as_deref(),
            case.is_opening,
        );
        assert_eq!(
            actual, case.expected_notice,
            "failure notice mismatch in {}",
            case.description
        );
    }
}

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
    use crate::summary::{
        build_summary_http_request, format_news_broadcast, resolve_project_name,
        SummaryLengthValidator,
    };
    use sonori_contract::SpeakerIdentity;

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
    assert!(retired_prompt.contains(crate::tiers::BroadcastTier::WireFlash.display_name()));
    assert!(!retired_prompt.contains("清甜"));

    sample_job.task_context = "会话轮次=第1轮 | 立项初衷=重塑简报语气 | 本轮指令=启动".into();
    let turn1_prompt = SummaryPipeline::build_initial_prompt(&sample_job);
    assert!(turn1_prompt.contains("立项初衷=重塑简报语气"));
}
#[test]
fn deepseek_gemini_and_qwen_requests_and_responses_follow_provider_specs() {
    use crate::summary::{
        build_summary_http_request, extract_valid_text, parse_summary_http_response,
        SummaryError, SummaryLengthValidator,
    };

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
    assert_eq!(crate::summary::SummaryCache::SCHEMA_VERSION, "v8");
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
