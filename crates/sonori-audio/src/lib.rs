//! Speech synthesis, LLM summary/rewrite pipeline, and continuous PCM playback queue.

use serde::{Deserialize, Serialize};
use sonori_contract::{
    FailureNoticeReason, GenerationId, SummaryForm, SummaryProvider, VoiceProvider,
};
use sonori_macos_sys::TextLanguageCheck;
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesisRequest {
    pub provider: VoiceProvider,
    pub voice_id: String,
    pub text: String,
    pub generation: GenerationId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", content = "detail", rename_all = "camelCase")]
pub enum SummaryError {
    HttpError(u16),
    Timeout,
    Truncated(String),
    Refused(String),
    ToolCallUnexpected,
    EmptyResponse,
    MalformedWrapper,
    TooLong {
        char_count: usize,
        sentence_count: usize,
    },
    LanguageMismatch {
        detected: Option<String>,
        target: String,
    },
    Cancelled,
}

impl SummaryError {
    pub fn is_rewrite_eligible(&self, target_lang: &str) -> bool {
        let is_ja =
            TextLanguageCheck::normalize_primary_subtag(target_lang).as_deref() == Some("ja");
        is_ja && matches!(self, Self::TooLong { .. } | Self::LanguageMismatch { .. })
    }

    pub fn failure_notice_reason(&self) -> FailureNoticeReason {
        match self {
            Self::LanguageMismatch { .. } => FailureNoticeReason::LanguageOrVoice,
            Self::TooLong { .. } => FailureNoticeReason::TooLong,
            _ => FailureNoticeReason::SummaryOrTranslation,
        }
    }
}

pub struct SummaryLengthValidator;

impl SummaryLengthValidator {
    pub const JA_SHORT_TARGET_MIN_CHARS: usize = 80;
    pub const JA_SHORT_TARGET_MAX_CHARS: usize = 120;
    pub const JA_SHORT_HARD_MAX_CHARS: usize = 160;
    pub const JA_SHORT_MAX_SENTENCES: usize = 3;

    pub fn japanese_sentence_count(text: &str) -> usize {
        text.split(['。', '！', '？', '!', '?', '\n'])
            .filter(|seg| !seg.trim().is_empty())
            .count()
    }

    pub fn max_chars_for(target_lang: &str, form: SummaryForm) -> usize {
        let primary =
            TextLanguageCheck::normalize_primary_subtag(target_lang).unwrap_or_default();
        if primary == "ja" && form == SummaryForm::Short {
            return Self::JA_SHORT_HARD_MAX_CHARS;
        }
        if matches!(primary.as_str(), "zh" | "ja" | "ko") {
            match form {
                SummaryForm::Short => 300,
                SummaryForm::Standard => 650,
                SummaryForm::Detailed => 1200,
            }
        } else {
            match form {
                SummaryForm::Short => 1200,
                SummaryForm::Standard => 2400,
                SummaryForm::Detailed => 4500,
            }
        }
    }

    pub fn validate(text: &str, target_lang: &str, form: SummaryForm) -> Result<(), SummaryError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(SummaryError::EmptyResponse);
        }
        let char_count = trimmed.chars().count();
        let sentence_count = Self::japanese_sentence_count(trimmed);
        let primary =
            TextLanguageCheck::normalize_primary_subtag(target_lang).unwrap_or_default();

        if primary == "ja" && form == SummaryForm::Short {
            if char_count > Self::JA_SHORT_HARD_MAX_CHARS
                || sentence_count > Self::JA_SHORT_MAX_SENTENCES
            {
                return Err(SummaryError::TooLong {
                    char_count,
                    sentence_count,
                });
            }
            return Ok(());
        }

        let max_chars = Self::max_chars_for(target_lang, form);
        if char_count > max_chars {
            return Err(SummaryError::TooLong {
                char_count,
                sentence_count,
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryCompletionEnvelope {
    pub http_status: u16,
    pub finish_reason: Option<String>,
    pub has_tool_calls: bool,
    pub text: Option<String>,
}

pub fn extract_valid_text(envelope: &SummaryCompletionEnvelope) -> Result<String, SummaryError> {
    if envelope.http_status != 200 {
        return Err(SummaryError::HttpError(envelope.http_status));
    }
    if envelope.has_tool_calls {
        return Err(SummaryError::ToolCallUnexpected);
    }
    if let Some(reason) = envelope.finish_reason.as_deref() {
        let trimmed_reason = reason.trim();
        let lower = trimmed_reason.to_ascii_lowercase();
        if matches!(lower.as_str(), "length" | "max_tokens") {
            return Err(SummaryError::Truncated(trimmed_reason.to_string()));
        }
        if matches!(
            lower.as_str(),
            "safety" | "recitation" | "content_filter" | "refusal"
        ) {
            return Err(SummaryError::Refused(trimmed_reason.to_string()));
        }
        if !lower.is_empty() && lower != "stop" {
            return Err(SummaryError::MalformedWrapper);
        }
    }

    let Some(raw) = envelope.text.as_deref() else {
        return Err(SummaryError::EmptyResponse);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SummaryError::EmptyResponse);
    }
    if has_markdown_or_json_wrapper(trimmed) {
        return Err(SummaryError::MalformedWrapper);
    }
    Ok(trimmed.to_string())
}

fn has_markdown_or_json_wrapper(text: &str) -> bool {
    if (text.starts_with('{') && text.ends_with('}'))
        || (text.starts_with('[') && text.ends_with(']'))
    {
        return true;
    }
    if text.contains("```") || text.contains('`') || text.contains("**") || text.contains("](") {
        return true;
    }
    for line in text.lines() {
        let l = line.trim_start();
        if l.starts_with("# ")
            || l.starts_with("## ")
            || l.starts_with("### ")
            || l.starts_with("- ")
            || l.starts_with("* ")
        {
            return true;
        }
    }
    false
}

pub fn build_japanese_rewrite_prompt(candidate: &str, form: SummaryForm) -> String {
    let trimmed = candidate.trim();
    match form {
        SummaryForm::Short => format!(
            "以下の要約案を自然な日本語のプレーンテキストのみに書き直してください。目安は80〜120文字、上限は160文字以内、最大3文以内とし、Markdown記号やコードブロックは一切含めないでください。\n\n{}",
            trimmed
        ),
        SummaryForm::Standard => format!(
            "以下の要約案を自然な日本語のプレーンテキストのみ（上限650文字以内、Markdownなし）に書き直してください。\n\n{}",
            trimmed
        ),
        SummaryForm::Detailed => format!(
            "以下の要約案を自然な日本語のプレーンテキストのみ（上限1200文字以内、Markdownなし）に書き直してください。\n\n{}",
            trimmed
        ),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SummaryCacheKey {
    pub version: &'static str,
    pub report_id: String,
    pub target_lang: String,
    pub form: SummaryForm,
    pub persona_prompt: String,
}

#[derive(Debug, Clone)]
pub struct SummaryCache {
    capacity: usize,
    entries: VecDeque<(SummaryCacheKey, String)>,
}

impl Default for SummaryCache {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

impl SummaryCache {
    pub const SCHEMA_VERSION: &'static str = "v5";
    pub const DEFAULT_CAPACITY: usize = 128;
    pub const CACHE_FAILURES: bool = false;

    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: VecDeque::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, key: &SummaryCacheKey) -> Option<String> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    }

    pub fn insert_success(&mut self, key: SummaryCacheKey, summary: String) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        } else if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back((key, summary));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryJob {
    pub report_id: String,
    pub speaker_title: String,
    pub is_opening: bool,
    pub manual_retry: bool,
    pub raw_body: String,
    pub task_context: String,
    pub persona_prompt: String,
    pub reading_mode_original_language: bool,
    pub target_lang: String,
    pub voice_locale: Option<String>,
    pub form: SummaryForm,
    pub primary_provider: SummaryProvider,
    pub fallback_provider: Option<SummaryProvider>,
    pub cancelled: bool,
}

pub trait SummaryTransport {
    fn complete(
        &mut self,
        provider: SummaryProvider,
        prompt: &str,
        is_rewrite: bool,
    ) -> SummaryCompletionEnvelope;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SummaryOutcome {
    Ready {
        text: String,
        provider: SummaryProvider,
        primary_calls: usize,
        primary_rewrites: usize,
        fallback_calls: usize,
        fallback_rewrites: usize,
        used_fallback_provider: bool,
        used_raw_body_fallback: bool,
        from_cache: bool,
    },
    Failed {
        error: SummaryError,
        notice_reason: Option<FailureNoticeReason>,
        notice_text: Option<String>,
        primary_calls: usize,
        primary_rewrites: usize,
        fallback_calls: usize,
        fallback_rewrites: usize,
        used_fallback_provider: bool,
    },
}

#[derive(Default)]
pub struct SummaryPipeline {
    pub cache: SummaryCache,
}

impl SummaryPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build_initial_prompt(job: &SummaryJob) -> String {
        format!(
            "TargetLanguage: {}\nForm: {:?}\nPersona: {}\nContext: {}\n\nBody:\n{}",
            job.target_lang, job.form, job.persona_prompt, job.task_context, job.raw_body
        )
    }

    fn validate_candidate(
        candidate: &str,
        target_lang: &str,
        form: SummaryForm,
    ) -> Result<(), SummaryError> {
        let lang_eval = TextLanguageCheck::evaluate(candidate, target_lang);
        if !lang_eval.accepted {
            return Err(SummaryError::LanguageMismatch {
                detected: lang_eval.retry_language.or(lang_eval.initial_language),
                target: lang_eval.target_language,
            });
        }
        SummaryLengthValidator::validate(candidate, target_lang, form)
    }

    fn run_provider(
        provider: SummaryProvider,
        job: &SummaryJob,
        transport: &mut dyn SummaryTransport,
    ) -> Result<(String, usize, usize), (SummaryError, usize, usize)> {
        let initial_prompt = Self::build_initial_prompt(job);
        let first_env = transport.complete(provider, &initial_prompt, false);
        let candidate = match extract_valid_text(&first_env) {
            Ok(text) => text,
            Err(err) => return Err((err, 1, 0)),
        };

        let first_check = Self::validate_candidate(&candidate, &job.target_lang, job.form);
        let Err(first_err) = first_check else {
            return Ok((candidate, 1, 0));
        };

        if !first_err.is_rewrite_eligible(&job.target_lang) {
            return Err((first_err, 1, 0));
        }

        let rewrite_prompt = build_japanese_rewrite_prompt(&candidate, job.form);
        let second_env = transport.complete(provider, &rewrite_prompt, true);
        let rewritten = match extract_valid_text(&second_env) {
            Ok(text) => text,
            Err(err) => return Err((err, 2, 1)),
        };

        match Self::validate_candidate(&rewritten, &job.target_lang, job.form) {
            Ok(()) => Ok((rewritten, 2, 1)),
            Err(second_err) => Err((second_err, 2, 1)),
        }
    }

    pub fn execute(
        &mut self,
        job: &SummaryJob,
        transport: &mut dyn SummaryTransport,
    ) -> SummaryOutcome {
        let cache_key = SummaryCacheKey {
            version: SummaryCache::SCHEMA_VERSION,
            report_id: job.report_id.clone(),
            target_lang: job.target_lang.clone(),
            form: job.form,
            persona_prompt: job.persona_prompt.clone(),
        };

        if !job.manual_retry {
            if let Some(cached) = self.cache.get(&cache_key) {
                return SummaryOutcome::Ready {
                    text: cached,
                    provider: job.primary_provider,
                    primary_calls: 0,
                    primary_rewrites: 0,
                    fallback_calls: 0,
                    fallback_rewrites: 0,
                    used_fallback_provider: false,
                    used_raw_body_fallback: false,
                    from_cache: true,
                };
            }
        }

        match Self::run_provider(job.primary_provider, job, transport) {
            Ok((text, primary_calls, primary_rewrites)) => {
                self.cache.insert_success(cache_key, text.clone());
                SummaryOutcome::Ready {
                    text,
                    provider: job.primary_provider,
                    primary_calls,
                    primary_rewrites,
                    fallback_calls: 0,
                    fallback_rewrites: 0,
                    used_fallback_provider: false,
                    used_raw_body_fallback: false,
                    from_cache: false,
                }
            }
            Err((primary_err, primary_calls, primary_rewrites)) => {
                if job.cancelled {
                    return SummaryOutcome::Failed {
                        error: SummaryError::Cancelled,
                        notice_reason: None,
                        notice_text: None,
                        primary_calls,
                        primary_rewrites,
                        fallback_calls: 0,
                        fallback_rewrites: 0,
                        used_fallback_provider: false,
                    };
                }

                let mut final_err = primary_err;
                let mut fallback_calls = 0;
                let mut fallback_rewrites = 0;
                let mut used_fallback_provider = false;

                if let Some(fb_provider) = job.fallback_provider {
                    used_fallback_provider = true;
                    match Self::run_provider(fb_provider, job, transport) {
                        Ok((text, fb_calls, fb_rewrites)) => {
                            self.cache.insert_success(cache_key, text.clone());
                            return SummaryOutcome::Ready {
                                text,
                                provider: fb_provider,
                                primary_calls,
                                primary_rewrites,
                                fallback_calls: fb_calls,
                                fallback_rewrites: fb_rewrites,
                                used_fallback_provider: true,
                                used_raw_body_fallback: false,
                                from_cache: false,
                            };
                        }
                        Err((fb_err, fb_calls, fb_rewrites)) => {
                            final_err = fb_err;
                            fallback_calls = fb_calls;
                            fallback_rewrites = fb_rewrites;
                        }
                    }
                }

                if job.reading_mode_original_language {
                    let raw_trimmed = job.raw_body.trim();
                    match Self::validate_candidate(raw_trimmed, &job.target_lang, job.form) {
                        Ok(()) => {
                            return SummaryOutcome::Ready {
                                text: raw_trimmed.to_string(),
                                provider: job.primary_provider,
                                primary_calls,
                                primary_rewrites,
                                fallback_calls,
                                fallback_rewrites,
                                used_fallback_provider,
                                used_raw_body_fallback: true,
                                from_cache: false,
                            };
                        }
                        Err(raw_err) => {
                            final_err = raw_err;
                        }
                    }
                }

                let reason = final_err.failure_notice_reason();
                let notice_text = spoken_failure_notice(
                    reason,
                    &job.speaker_title,
                    job.voice_locale.as_deref(),
                    job.is_opening,
                );
                SummaryOutcome::Failed {
                    error: final_err,
                    notice_reason: Some(reason),
                    notice_text,
                    primary_calls,
                    primary_rewrites,
                    fallback_calls,
                    fallback_rewrites,
                    used_fallback_provider,
                }
            }
        }
    }
}

pub fn spoken_failure_notice(
    reason: FailureNoticeReason,
    speaker_title: &str,
    voice_locale: Option<&str>,
    is_opening: bool,
) -> Option<String> {
    if is_opening {
        return None;
    }
    let locale = voice_locale?;
    let primary = TextLanguageCheck::normalize_primary_subtag(locale)?;
    let trimmed_speaker = speaker_title.trim();

    match primary.as_str() {
        "zh" => {
            let name = if trimmed_speaker.is_empty() {
                "智能体"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "摘要或翻译没有成功。",
                FailureNoticeReason::LanguageOrVoice => "朗读语言和音色对不上。",
                FailureNoticeReason::TooLong => "内容太长。",
            };
            Some(format!("{name}的回报没有播出：{reason_str}"))
        }
        "ja" => {
            let name = if trimmed_speaker.is_empty() {
                "エージェント"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "要約か翻訳ができませんでした。",
                FailureNoticeReason::LanguageOrVoice => {
                    "読み上げの言語が音声と合っていません。"
                }
                FailureNoticeReason::TooLong => "内容が長すぎます。",
            };
            Some(format!("{name}の報告は読み上げませんでした。{reason_str}"))
        }
        "en" => {
            let name = if trimmed_speaker.is_empty() {
                "Agent"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "The summary or translation failed.",
                FailureNoticeReason::LanguageOrVoice => {
                    "The reading language does not match the voice."
                }
                FailureNoticeReason::TooLong => "It is too long.",
            };
            Some(format!("{name}'s report was not read. {reason_str}"))
        }
        "ko" => {
            let name = if trimmed_speaker.is_empty() {
                "에이전트"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "요약이나 번역에 실패했습니다.",
                FailureNoticeReason::LanguageOrVoice => "읽기 언어가 음성과 맞지 않습니다.",
                FailureNoticeReason::TooLong => "내용이 너무 깁니다.",
            };
            Some(format!("{name}의 보고를 읽지 못했습니다. {reason_str}"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_contract::CredentialReadStatus;
    use sonori_macos_sys::{
        CredentialRepairTicket, CredentialSlot, CredentialVault, InMemoryKeychainBackend,
        VerificationRuntime,
    };
    use std::collections::BTreeMap;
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
                    let slot = CredentialSlot::Voice(VoiceProvider::Grok);
                    backend.set_read_delay(&slot, Some(Duration::from_millis(80)));
                    let vault = CredentialVault::with_memory_backend(
                        Arc::clone(&backend),
                        Duration::from_millis(15),
                    );
                    assert_eq!(vault.read(&slot), CredentialReadStatus::TimedOut);
                    assert_eq!(vault.save_voice_key(VoiceProvider::Qwen, "ok"), Ok(()));
                }
                "voice_read_waits_for_pending_save" => {
                    let backend = InMemoryKeychainBackend::new();
                    let vault = CredentialVault::with_memory_backend(
                        backend,
                        Duration::from_millis(200),
                    );
                    vault.save_voice_key(VoiceProvider::Openai, "k-confirmed").unwrap();
                    assert_eq!(
                        vault.read(&CredentialSlot::Voice(VoiceProvider::Openai)),
                        CredentialReadStatus::Loaded("k-confirmed".into())
                    );
                }
                "repair_ticket_three_state" => {
                    let ticket = CredentialRepairTicket::new();
                    assert_eq!(ticket.state(), CredentialRepairTicket::STATE_PENDING);
                    assert!(ticket.cancel_if_pending());
                    assert!(!ticket.begin());
                }
                "summary_atomic_snapshot" => {
                    let backend = InMemoryKeychainBackend::new();
                    let vault = CredentialVault::with_memory_backend(
                        backend,
                        Duration::from_millis(200),
                    );
                    vault
                        .update_summary_keys(("p", Some("k1")), ("f", Some("k2")), None)
                        .unwrap();
                    let (p, f) = vault.read_summary_snapshot("p", "f");
                    assert_eq!(
                        (p, f),
                        (
                            CredentialReadStatus::Loaded("k1".into()),
                            CredentialReadStatus::Loaded("k2".into())
                        )
                    );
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
}
