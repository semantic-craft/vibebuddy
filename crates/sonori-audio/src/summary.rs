use serde::{Deserialize, Serialize};
use sonori_contract::{
    FailureNoticeReason, GenerationId, SummaryForm, SummaryProvider, VoiceProvider,
};
use sonori_macos_sys::TextLanguageCheck;
use std::collections::VecDeque;

use crate::notices::spoken_failure_notice;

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
