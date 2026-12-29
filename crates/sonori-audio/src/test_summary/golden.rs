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

pub(super) struct MockTransport {
    primary_queue: VecDeque<SummaryCompletionEnvelope>,
    fallback_queue: VecDeque<SummaryCompletionEnvelope>,
    pub recorded_prompts: Vec<(SummaryProvider, String, bool)>,
    active_calls: usize,
    pub max_concurrent_observed: usize,
}

impl MockTransport {
    pub(super) fn new(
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
    let raw = include_str!("../../../../Tests/golden/language_keychain_summary.json");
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
                let (entered, release) = backend.hold_next_read(&bundle_loc);
                let vault = CredentialVault::with_memory_backend(
                    Arc::clone(&backend),
                    Duration::from_millis(15),
                );
                assert_eq!(vault.read_voice_key(VoiceProvider::Deepseek), CredentialReadStatus::TimedOut);
                entered.recv_timeout(Duration::from_secs(1)).unwrap();
                assert_eq!(vault.save_voice_key(VoiceProvider::Qwen, "ok"), Ok(()));
                release.send(()).expect("read gate expired before save completed");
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
