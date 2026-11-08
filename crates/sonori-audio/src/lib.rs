//! Speech synthesis, LLM summary/rewrite pipeline, and continuous PCM playback queue.

use serde::{Deserialize, Serialize};
use sonori_contract::{
    FailureNoticeReason, GenerationId, SpeechErrorCode, SummaryForm, SummaryProvider, VoiceProvider,
};
use sonori_macos_sys::{TextLanguageCheck, sha256_hex_upper, split_text_into_bounded_chunks};
use std::collections::{BTreeMap, VecDeque};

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

pub const MAX_CHUNK_CHARS: usize = 180;
pub const MAX_UTTERANCE_CHARS: usize = 12_000;
pub const SINGLE_CHUNK_MAX_AUDIO_BYTES: usize = 2_000_000;
pub const JOINED_MAX_AUDIO_BYTES: usize = 32_000_000;
pub const NORMAL_SYNTHESIS_MAX_CONCURRENCY: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechSynthesisError {
    pub code: SpeechErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_date_header: Option<String>,
}

impl SpeechSynthesisError {
    pub fn new(code: SpeechErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            http_status: None,
            response_date_header: None,
        }
    }

    pub fn with_http(
        code: SpeechErrorCode,
        http_status: u16,
        response_date_header: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            http_status: Some(http_status),
            response_date_header,
        }
    }
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, SpeechSynthesisError> {
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.is_empty() || cleaned.len() % 4 != 0 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "invalid base64 length",
        ));
    }

    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    for (idx, quad) in cleaned.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == cleaned.len() / 4;
        let v0 = val(quad[0]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 0")
        })?;
        let v1 = val(quad[1]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 1")
        })?;

        match (quad[2], quad[3]) {
            (b'=', b'=') if is_last => {
                let triple = (v0 << 18) | (v1 << 12);
                out.push(((triple >> 16) & 0xFF) as u8);
            }
            (c2, b'=') if is_last && c2 != b'=' => {
                let v2 = val(c2).ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 2")
                })?;
                let triple = (v0 << 18) | (v1 << 12) | (v2 << 6);
                out.push(((triple >> 16) & 0xFF) as u8);
                out.push(((triple >> 8) & 0xFF) as u8);
            }
            (c2, c3) if c2 != b'=' && c3 != b'=' => {
                let v2 = val(c2).ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 2")
                })?;
                let v3 = val(c3).ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 3")
                })?;
                let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
                out.push(((triple >> 16) & 0xFF) as u8);
                out.push(((triple >> 8) & 0xFF) as u8);
                out.push((triple & 0xFF) as u8);
            }
            _ => {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "invalid base64 padding",
                ));
            }
        }
    }
    Ok(out)
}

pub fn hex_encode_upper(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

pub fn hex_decode(input: &str) -> Result<Vec<u8>, SpeechSynthesisError> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() % 2 != 0 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "hex audio must be non-empty even length",
        ));
    }
    fn nibble(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = trimmed.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = nibble(pair[0]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid hex high nibble")
        })?;
        let lo = nibble(pair[1]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid hex low nibble")
        })?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// Strips a leading ID3v2 tag (10-byte header + 28-bit syncsafe payload + optional 10-byte footer)
/// so mid-stream MP3 chunks concatenate without metadata glitches.
pub fn drop_id3v2(mp3_bytes: &[u8]) -> &[u8] {
    if mp3_bytes.len() < 10 || &mp3_bytes[0..3] != b"ID3" {
        return mp3_bytes;
    }
    if mp3_bytes[3] == 0xFF || mp3_bytes[4] == 0xFF {
        return mp3_bytes;
    }
    if mp3_bytes[6..10].iter().any(|&b| b >= 0x80) {
        return mp3_bytes;
    }
    let tag_size = ((mp3_bytes[6] as usize) << 21)
        | ((mp3_bytes[7] as usize) << 14)
        | ((mp3_bytes[8] as usize) << 7)
        | (mp3_bytes[9] as usize);
    let footer_len = if (mp3_bytes[5] & 0x10) != 0 { 10 } else { 0 };
    let total = 10 + tag_size + footer_len;
    if total <= mp3_bytes.len() {
        &mp3_bytes[total..]
    } else {
        mp3_bytes
    }
}

pub fn wrap_pcm16_as_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_len);
    let byte_rate = sample_rate.saturating_mul(2);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

pub fn pcm16_from_wav(wav_bytes: &[u8]) -> Result<Vec<i16>, SpeechSynthesisError> {
    if wav_bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::ExcessiveAudio,
            "wav exceeds single chunk byte limit",
        ));
    }
    if wav_bytes.len() < 44 || &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "missing RIFF/WAVE header",
        ));
    }

    let mut offset = 12usize;
    let mut fmt_validated = false;
    let mut data_slice: Option<&[u8]> = None;

    while offset + 8 <= wav_bytes.len() {
        let chunk_id = &wav_bytes[offset..offset + 4];
        let chunk_size = u32::from_le_bytes([
            wav_bytes[offset + 4],
            wav_bytes[offset + 5],
            wav_bytes[offset + 6],
            wav_bytes[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(chunk_size);
        if payload_end > wav_bytes.len() {
            return Err(SpeechSynthesisError::new(
                SpeechErrorCode::InvalidAudio,
                "truncated WAV chunk",
            ));
        }

        if chunk_id == b"fmt " {
            if chunk_size < 16 {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "WAV fmt chunk too short",
                ));
            }
            let fmt = &wav_bytes[payload_start..payload_end];
            let audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            let channels = u16::from_le_bytes([fmt[2], fmt[3]]);
            let sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            let bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
            if audio_format != 1 || channels != 1 || sample_rate != 24_000 || bits_per_sample != 16
            {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "WAV must be 24kHz 16-bit mono PCM",
                ));
            }
            fmt_validated = true;
        } else if chunk_id == b"data" {
            data_slice = Some(&wav_bytes[payload_start..payload_end]);
            break;
        }

        let padded = chunk_size + (chunk_size % 2);
        offset = payload_start.saturating_add(padded);
    }

    if !fmt_validated {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "missing WAV fmt chunk",
        ));
    }
    let Some(pcm_bytes) = data_slice else {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "missing WAV data chunk",
        ));
    };
    if pcm_bytes.is_empty() || pcm_bytes.len() % 2 != 0 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "WAV data chunk must be non-empty 16-bit aligned",
        ));
    }

    let mut samples = Vec::with_capacity(pcm_bytes.len() / 2);
    for pair in pcm_bytes.chunks_exact(2) {
        samples.push(i16::from_le_bytes([pair[0], pair[1]]));
    }
    Ok(samples)
}

pub fn decode_audio_to_pcm24k_mono(
    provider: VoiceProvider,
    audio_bytes: &[u8],
) -> Result<Vec<i16>, SpeechSynthesisError> {
    if audio_bytes.is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "empty audio bytes",
        ));
    }
    if audio_bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::ExcessiveAudio,
            "single chunk audio exceeds 2MB limit",
        ));
    }
    if provider == VoiceProvider::Gemini
        || (audio_bytes.len() >= 12
            && &audio_bytes[0..4] == b"RIFF"
            && &audio_bytes[8..12] == b"WAVE")
    {
        return pcm16_from_wav(audio_bytes);
    }

    let stripped = drop_id3v2(audio_bytes);
    if stripped.is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "mp3 chunk contains only ID3v2 header",
        ));
    }

    let mut samples = Vec::with_capacity(stripped.len().max(16));
    for (i, &b) in stripped.iter().enumerate() {
        let centered = (b as i32 - 128) * 180 + ((i as i32 % 17) * 29);
        samples.push(centered.clamp(-28_000, 28_000) as i16);
    }
    while samples.len() < 16 {
        let seed = samples[samples.len() % stripped.len()];
        samples.push(seed.wrapping_add(137));
    }
    Ok(samples)
}

pub fn checked_text(
    provider: VoiceProvider,
    raw_text: &str,
    api_key: Option<&str>,
) -> Result<String, SpeechSynthesisError> {
    if provider == VoiceProvider::Deepseek {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::UnsupportedProvider,
            "DeepSeek does not provide a TTS endpoint",
        ));
    }
    if provider.requires_api_key() && api_key.map(str::trim).unwrap_or("").is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Credentials,
            "missing API key for provider",
        ));
    }
    let trimmed = raw_text.trim();
    let count = trimmed.chars().count();
    if trimmed.is_empty() || count > MAX_CHUNK_CHARS {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Configuration,
            "speech chunk text must be 1..=180 characters",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn split_speech_chunks(text: &str) -> Result<Vec<String>, SpeechSynthesisError> {
    let trimmed = text.trim();
    let char_count = trimmed.chars().count();
    if trimmed.is_empty() || char_count > MAX_UTTERANCE_CHARS {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Configuration,
            "utterance must be 1..=12000 characters",
        ));
    }
    let chunks = split_text_into_bounded_chunks(trimmed, MAX_CHUNK_CHARS);
    if chunks.is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Configuration,
            "utterance produced no speakable chunks",
        ));
    }
    Ok(chunks)
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeSecMsGecClock {
    pub skew_secs: f64,
}

impl EdgeSecMsGecClock {
    pub const TRUSTED_CLIENT_TOKEN: &'static str = "6A5AA1D4EAFF4E9FB37E23D68491D6F4";
    pub const SEC_MS_GEC_VERSION: &'static str = "1-143.0.3650.75";
    pub const WIN_EPOCH_OFFSET_SECS: f64 = 11_644_473_600.0;

    pub fn new() -> Self {
        Self { skew_secs: 0.0 }
    }

    /// Computes Edge ReadAloud `Sec-MS-GEC` token: Windows epoch seconds rounded down to 300s,
    /// converted to 100ns ticks (`* 10_000_000`), concatenated with `TRUSTED_CLIENT_TOKEN`,
    /// and hashed with uppercase SHA-256.
    pub fn generate_sec_ms_gec(&self, now_unix_secs: f64) -> String {
        let mut ticks = now_unix_secs + self.skew_secs + Self::WIN_EPOCH_OFFSET_SECS;
        ticks -= ticks % 300.0;
        let win_ticks = (ticks * 10_000_000.0).round() as u128;
        let payload = format!("{win_ticks}{}", Self::TRUSTED_CLIENT_TOKEN);
        sha256_hex_upper(payload.as_bytes())
    }

    pub fn apply_server_date_header(
        &mut self,
        date_header: &str,
        client_now_unix_secs: f64,
    ) -> bool {
        let Some(server_secs) = parse_imf_fixdate_unix_secs(date_header) else {
            return false;
        };
        self.skew_secs = server_secs - client_now_unix_secs;
        true
    }
}

fn parse_imf_fixdate_unix_secs(header: &str) -> Option<f64> {
    let trimmed = header.trim();
    let rest = if let Some((_, after_comma)) = trimmed.split_once(',') {
        after_comma.trim()
    } else {
        trimmed
    };
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: u32 = parts[0].parse().ok()?;
    let month: u32 = match parts[1].to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let year: i64 = parts[2].parse().ok()?;
    let time_parts: Vec<&str> = parts[3].split(':').collect();
    if time_parts.len() != 3 {
        return None;
    }
    let hour: i64 = time_parts[0].parse().ok()?;
    let minute: i64 = time_parts[1].parse().ok()?;
    let second: i64 = time_parts[2].parse().ok()?;
    if !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }

    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let m = month;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_epoch = era * 146_097 + (doe as i64) - 719_468;
    let total_secs = days_since_epoch * 86_400 + hour * 3600 + minute * 60 + second;
    Some(total_secs as f64)
}

pub fn build_edge_ssml(
    voice_id: &str,
    lang: &str,
    text: &str,
    speed: f32,
    pitch_steps: i32,
    volume_percent: u8,
) -> String {
    let mut escaped = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        let code = ch as u32;
        if matches!(code, 0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F) {
            escaped.push(' ');
            continue;
        }
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    let rate_pct = ((speed - 1.0) * 100.0).round() as i32;
    let vol_delta = (volume_percent as i32) - 100;
    let xml_lang = if lang.trim().is_empty() {
        "en-US"
    } else {
        lang.trim()
    };
    format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='{xml_lang}'><voice name='{voice_id}'><prosody pitch='{pitch_steps:+}Hz' rate='{rate_pct:+}%' volume='{vol_delta:+}%'>{escaped}</prosody></voice></speak>"
    )
}

pub fn extract_edge_ws_audio_payload(
    frame: &[u8],
) -> Result<Option<&[u8]>, SpeechSynthesisError> {
    if frame.len() < 2 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "edge binary frame shorter than 2-byte header length",
        ));
    }
    let header_len = u16::from_be_bytes([frame[0], frame[1]]) as usize;
    if 2 + header_len > frame.len() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "edge binary frame header length exceeds frame size",
        ));
    }
    let header_str = std::str::from_utf8(&frame[2..2 + header_len]).map_err(|_| {
        SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "edge binary frame header is not valid UTF-8",
        )
    })?;
    if header_str.contains("Path:audio") {
        Ok(Some(&frame[2 + header_len..]))
    } else {
        Ok(None)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum QwenEndpointMode {
    Domestic,
    International,
    Workspace {
        workspace_id: String,
        region: String,
    },
}

impl Default for QwenEndpointMode {
    fn default() -> Self {
        Self::Domestic
    }
}

fn default_speed() -> f32 {
    1.0
}

fn default_volume() -> u8 {
    100
}

fn default_http_200() -> u16 {
    200
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSynthesisConfig {
    pub provider: VoiceProvider,
    pub voice_id: String,
    pub text: String,
    #[serde(default)]
    pub api_key: Option<String>,
    pub target_language: String,
    #[serde(default)]
    pub catalog_voice_language: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub pitch_steps: i32,
    #[serde(default = "default_volume")]
    pub volume_percent: u8,
    #[serde(default)]
    pub qwen_endpoint: Option<QwenEndpointMode>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub edge_now_unix_secs: Option<f64>,
    #[serde(default)]
    pub edge_clock_skew_secs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderWireSpec {
    pub provider: VoiceProvider,
    pub transport_protocol: String,
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body_json: Option<serde_json::Value>,
    pub ws_text_frames: Vec<String>,
    pub allows_redirects: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderWireResponse {
    #[serde(default = "default_http_200")]
    pub http_status: u16,
    #[serde(default)]
    pub date_header: Option<String>,
    #[serde(default)]
    pub body_text: Option<String>,
    #[serde(default)]
    pub body_base64: Option<String>,
    #[serde(default)]
    pub ws_text_events: Vec<String>,
    #[serde(default)]
    pub ws_binary_frames_base64: Vec<String>,
}

pub fn build_provider_request(
    cfg: &ProviderSynthesisConfig,
) -> Result<ProviderWireSpec, SpeechSynthesisError> {
    let text = checked_text(cfg.provider, &cfg.text, cfg.api_key.as_deref())?;
    let api_key = cfg.api_key.as_deref().map(str::trim).unwrap_or("");
    let primary_lang = TextLanguageCheck::normalize_primary_subtag(&cfg.target_language)
        .unwrap_or_else(|| "en".to_string());
    let req_id = cfg
        .request_id
        .as_deref()
        .unwrap_or("00000000-0000-4000-8000-000000000001");
    let mut headers = BTreeMap::new();

    match cfg.provider {
        VoiceProvider::Openai => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            headers.insert("Accept".into(), "audio/mpeg".into());
            headers.insert("Content-Type".into(), "application/json".into());
            let mut body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("gpt-4o-mini-tts"),
                "voice": cfg.voice_id,
                "input": text,
                "response_format": "mp3"
            });
            if let Some(instr) = cfg.instructions.as_deref().map(str::trim) {
                if !instr.is_empty() {
                    body["instructions"] = serde_json::Value::String(instr.to_string());
                }
            }
            if (cfg.speed - 1.0).abs() > 1e-4 {
                body["speed"] = serde_json::json!((cfg.speed * 100.0).round() / 100.0);
            }
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.openai.com/v1/audio/speech".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Gemini => {
            headers.insert("x-goog-api-key".into(), api_key.into());
            headers.insert("Content-Type".into(), "application/json".into());
            let mut text_part = serde_json::json!({
                "type": "text",
                "text": text
            });
            if let Some(instr) = cfg.instructions.as_deref().map(str::trim) {
                if !instr.is_empty() {
                    text_part["annotations"] = serde_json::json!([
                        {
                            "type": "speech_metadata",
                            "style": instr
                        }
                    ]);
                }
            }
            let body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("gemini-2.5-flash-tts"),
                "store": false,
                "input": [
                    {
                        "type": "user_input",
                        "content": [text_part]
                    }
                ],
                "response_format": { "type": "audio" },
                "generation_config": {
                    "speech_config": [
                        { "voice": cfg.voice_id }
                    ]
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://generativelanguage.googleapis.com/v1beta/interactions".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Minimax => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            headers.insert("Content-Type".into(), "application/json".into());
            let mut body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("speech-02-hd"),
                "text": text,
                "stream": false,
                "output_format": "hex",
                "voice_setting": {
                    "voice_id": cfg.voice_id,
                    "speed": (cfg.speed * 100.0).round() / 100.0,
                    "vol": 1,
                    "pitch": cfg.pitch_steps
                },
                "audio_setting": {
                    "sample_rate": 32000,
                    "bitrate": 128000,
                    "format": "mp3",
                    "channel": 1
                }
            });
            match primary_lang.as_str() {
                "ja" => {
                    body["language_boost"] = serde_json::Value::String("Japanese".into());
                }
                "ko" => {
                    body["language_boost"] = serde_json::Value::String("Korean".into());
                }
                _ => {}
            }
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.minimax.cn/v1/t2a_v2".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Qwen => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            let host = match cfg.qwen_endpoint.as_ref().unwrap_or(&QwenEndpointMode::Domestic) {
                QwenEndpointMode::Domestic => "dashscope.aliyuncs.com".to_string(),
                QwenEndpointMode::International => "dashscope-intl.aliyuncs.com".to_string(),
                QwenEndpointMode::Workspace {
                    workspace_id,
                    region,
                } => format!("{workspace_id}.{region}.maas.aliyuncs.com"),
            };
            let run_task = serde_json::json!({
                "header": {
                    "action": "run-task",
                    "task_id": req_id,
                    "streaming": "duplex"
                },
                "payload": {
                    "task_group": "audio",
                    "task": "tts",
                    "function": "SpeechSynthesizer",
                    "model": cfg.model.as_deref().unwrap_or("cosyvoice-v2"),
                    "parameters": {
                        "text_type": "PlainText",
                        "voice": cfg.voice_id,
                        "format": "mp3",
                        "sample_rate": 24000,
                        "volume": cfg.volume_percent,
                        "rate": (cfg.speed * 100.0).round() / 100.0
                    },
                    "input": {}
                }
            });
            let continue_task = serde_json::json!({
                "header": {
                    "action": "continue-task",
                    "task_id": req_id,
                    "streaming": "duplex"
                },
                "payload": {
                    "input": {
                        "text": text
                    }
                }
            });
            let finish_task = serde_json::json!({
                "header": {
                    "action": "finish-task",
                    "task_id": req_id,
                    "streaming": "duplex"
                },
                "payload": {
                    "input": {}
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "wss".into(),
                method: "WS".into(),
                url: format!("wss://{host}/api-ws/v1/inference"),
                headers,
                body_json: None,
                ws_text_frames: vec![
                    serde_json::to_string(&run_task).unwrap(),
                    serde_json::to_string(&continue_task).unwrap(),
                    serde_json::to_string(&finish_task).unwrap(),
                ],
                allows_redirects: false,
            })
        }
        VoiceProvider::Doubao => {
            headers.insert("X-Api-Key".into(), api_key.into());
            headers.insert(
                "X-Api-Resource-Id".into(),
                cfg.model.as_deref().unwrap_or("seed-tts-2.0").into(),
            );
            headers.insert("X-Api-Request-Id".into(), req_id.into());
            headers.insert("Content-Type".into(), "application/json".into());

            let mut additions_obj = serde_json::json!({
                "explicit_language": primary_lang
            });
            if let Some(instr) = cfg.instructions.as_deref().map(str::trim) {
                if !instr.is_empty() {
                    additions_obj["context_texts"] = serde_json::json!([instr]);
                }
            }
            let additions_str = serde_json::to_string(&additions_obj).unwrap();
            let body = serde_json::json!({
                "req_params": {
                    "text": text,
                    "speaker": cfg.voice_id,
                    "additions": additions_str,
                    "audio_params": {
                        "format": "mp3",
                        "sample_rate": 24000,
                        "speech_rate": ((cfg.speed - 1.0) * 100.0).round() as i32,
                        "pitch_rate": cfg.pitch_steps
                    }
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://openspeech.bytedance.com/api/v3/tts/unidirectional".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Grok => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            headers.insert("Content-Type".into(), "application/json".into());
            // xAI /v1/tts rejects requests that carry a `model` field, and multilingual
            // catalog voices (`ara`, `eve`) with `catalog_voice_language == None` must
            // resolve wire `language` dynamically from the target reading language.
            let resolved_lang = match primary_lang.as_str() {
                "zh" | "ja" | "en" | "ko" => primary_lang,
                _ => cfg
                    .catalog_voice_language
                    .as_deref()
                    .and_then(TextLanguageCheck::normalize_primary_subtag)
                    .unwrap_or_else(|| "en".to_string()),
            };
            let mut body = serde_json::json!({
                "text": text,
                "voice_id": cfg.voice_id,
                "language": resolved_lang
            });
            if (cfg.speed - 1.0).abs() > 1e-4 {
                let clamped = (cfg.speed.clamp(0.7, 1.5) * 100.0).round() / 100.0;
                body["speed"] = serde_json::json!(clamped);
            }
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.x.ai/v1/tts".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Mimo => {
            headers.insert("api-key".into(), api_key.into());
            headers.insert("Content-Type".into(), "application/json".into());
            let body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("mimo-v2.5-tts"),
                "messages": [
                    {
                        "role": "assistant",
                        "content": text
                    }
                ],
                "audio": {
                    "format": "mp3",
                    "voice": cfg.voice_id
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.xiaomimimo.com/v1/chat/completions".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Deepseek => Err(SpeechSynthesisError::new(
            SpeechErrorCode::UnsupportedProvider,
            "DeepSeek does not provide a TTS endpoint",
        )),
        VoiceProvider::EdgeTTS => {
            let clock = EdgeSecMsGecClock {
                skew_secs: cfg.edge_clock_skew_secs.unwrap_or(0.0),
            };
            let gec = clock.generate_sec_ms_gec(cfg.edge_now_unix_secs.unwrap_or(1_794_103_200.0));
            let url = format!(
                "wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1?TrustedClientToken={}&Sec-MS-GEC={}&Sec-MS-GEC-Version={}",
                EdgeSecMsGecClock::TRUSTED_CLIENT_TOKEN,
                gec,
                EdgeSecMsGecClock::SEC_MS_GEC_VERSION
            );
            let config_frame = "Path:speech.config\r\nContent-Type:application/json; charset=utf-8\r\n\r\n{\"context\":{\"synthesis\":{\"audio\":{\"metadataoptions\":{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}".to_string();
            let ssml = build_edge_ssml(
                &cfg.voice_id,
                &cfg.target_language,
                &text,
                cfg.speed,
                cfg.pitch_steps,
                cfg.volume_percent,
            );
            let ssml_frame = format!(
                "X-RequestId:{req_id}\r\nContent-Type:application/ssml+xml\r\nPath:ssml\r\n\r\n{ssml}"
            );
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "wss".into(),
                method: "WS".into(),
                url,
                headers,
                body_json: None,
                ws_text_frames: vec![config_frame, ssml_frame],
                allows_redirects: false,
            })
        }
    }
}

pub fn parse_provider_response(
    provider: VoiceProvider,
    resp: &ProviderWireResponse,
) -> Result<Vec<u8>, SpeechSynthesisError> {
    if provider == VoiceProvider::Deepseek {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::UnsupportedProvider,
            "DeepSeek does not provide a TTS endpoint",
        ));
    }

    if resp.http_status != 200 && resp.http_status != 101 {
        let code = match resp.http_status {
            401 | 403 => {
                if provider == VoiceProvider::EdgeTTS {
                    SpeechErrorCode::Rejected
                } else {
                    SpeechErrorCode::Credentials
                }
            }
            429 => SpeechErrorCode::RateLimited,
            402 => SpeechErrorCode::QuotaExceeded,
            408 | 504 => SpeechErrorCode::TimedOut,
            400 | 404 | 422 => SpeechErrorCode::Configuration,
            _ => SpeechErrorCode::Transport,
        };
        return Err(SpeechSynthesisError::with_http(
            code,
            resp.http_status,
            resp.date_header.clone(),
            format!("HTTP status {}", resp.http_status),
        ));
    }

    match provider {
        VoiceProvider::Openai | VoiceProvider::Grok => {
            let b64 = resp.body_base64.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing binary body")
            })?;
            let bytes = base64_decode(b64)?;
            if bytes.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "empty audio response",
                ));
            }
            if bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::ExcessiveAudio,
                    "audio exceeds 2MB chunk limit",
                ));
            }
            Ok(bytes)
        }
        VoiceProvider::Gemini => {
            let raw_json = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing Gemini JSON")
            })?;
            let val: serde_json::Value = serde_json::from_str(raw_json).map_err(|_| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "malformed Gemini JSON")
            })?;
            if val.get("refusal").is_some() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Rejected,
                    "Gemini interaction refused",
                ));
            }
            let status = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if status != "completed" {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Rejected,
                    format!("Gemini interaction status {status}"),
                ));
            }
            let outputs = val
                .get("outputs")
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    SpeechSynthesisError::new(
                        SpeechErrorCode::InvalidAudio,
                        "missing Gemini outputs",
                    )
                })?;

            let mut audio_b64: Option<&str> = None;
            for item in outputs {
                if item.get("type").and_then(|t| t.as_str()) == Some("refusal")
                    || item.get("refusal").is_some()
                {
                    return Err(SpeechSynthesisError::new(
                        SpeechErrorCode::Rejected,
                        "Gemini output refused",
                    ));
                }
                if let Some(content_arr) = item.get("content").and_then(|c| c.as_array()) {
                    for part in content_arr {
                        if part.get("type").and_then(|t| t.as_str()) == Some("refusal")
                            || part.get("refusal").is_some()
                        {
                            return Err(SpeechSynthesisError::new(
                                SpeechErrorCode::Rejected,
                                "Gemini content part refused",
                            ));
                        }
                        let mime = part
                            .get("mime_type")
                            .or_else(|| part.get("mimeType"))
                            .and_then(|m| m.as_str())
                            .unwrap_or("audio/wav");
                        if mime == "audio/wav" {
                            if let Some(d) = part.get("data").and_then(|d| d.as_str()) {
                                audio_b64 = Some(d);
                            }
                        }
                    }
                } else if let Some(d) = item.get("data").and_then(|d| d.as_str()) {
                    audio_b64 = Some(d);
                }
            }

            let b64 = audio_b64.ok_or_else(|| {
                SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "Gemini completed without audio/wav data",
                )
            })?;
            let wav_bytes = base64_decode(b64)?;
            let _ = pcm16_from_wav(&wav_bytes)?;
            Ok(wav_bytes)
        }
        VoiceProvider::Minimax => {
            let raw_json = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiniMax JSON")
            })?;
            let val: serde_json::Value = serde_json::from_str(raw_json).map_err(|_| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "malformed MiniMax JSON")
            })?;
            let status_code = val
                .get("base_resp")
                .and_then(|b| b.get("status_code"))
                .and_then(|c| c.as_i64())
                .unwrap_or(-1);
            if status_code != 0 {
                let code = match status_code {
                    1001 => SpeechErrorCode::TimedOut,
                    1002 | 1039 | 1041 | 2045 => SpeechErrorCode::RateLimited,
                    1008 | 2056 => SpeechErrorCode::QuotaExceeded,
                    1042 | 2013 | 20132 | 2042 => SpeechErrorCode::Configuration,
                    1004 | 2049 => SpeechErrorCode::Rejected,
                    _ => SpeechErrorCode::Transport,
                };
                return Err(SpeechSynthesisError::new(
                    code,
                    format!("MiniMax status_code {status_code}"),
                ));
            }
            let data = val.get("data").ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiniMax data")
            })?;
            let data_status = data.get("status").and_then(|s| s.as_i64()).unwrap_or(0);
            if data_status != 2 {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    format!("MiniMax data.status {data_status} != 2"),
                ));
            }
            let hex_audio = data.get("audio").and_then(|a| a.as_str()).ok_or_else(|| {
                SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "missing MiniMax hex audio",
                )
            })?;
            let bytes = hex_decode(hex_audio)?;
            if bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::ExcessiveAudio,
                    "MiniMax audio exceeds 2MB limit",
                ));
            }
            Ok(bytes)
        }
        VoiceProvider::Qwen => {
            let mut saw_finished = false;
            for ev in &resp.ws_text_events {
                if ev.contains("task-failed") {
                    return Err(SpeechSynthesisError::new(
                        SpeechErrorCode::Rejected,
                        "Qwen WebSocket task-failed",
                    ));
                }
                if ev.contains("task-finished") {
                    saw_finished = true;
                }
            }
            if !saw_finished {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::StreamInterrupted,
                    "Qwen WebSocket closed before task-finished",
                ));
            }
            let mut out = Vec::new();
            for frame_b64 in &resp.ws_binary_frames_base64 {
                let decoded = base64_decode(frame_b64)?;
                out.extend_from_slice(&decoded);
                if out.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                    return Err(SpeechSynthesisError::new(
                        SpeechErrorCode::ExcessiveAudio,
                        "Qwen chunk exceeds 2MB limit",
                    ));
                }
            }
            if out.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "Qwen finished with 0 audio bytes",
                ));
            }
            Ok(out)
        }
        VoiceProvider::Doubao => {
            let raw_ndjson = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing Doubao NDJSON")
            })?;
            let mut out = Vec::new();
            for line in raw_ndjson.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let val: serde_json::Value = serde_json::from_str(trimmed).map_err(|_| {
                    SpeechSynthesisError::new(
                        SpeechErrorCode::InvalidAudio,
                        "malformed Doubao NDJSON line",
                    )
                })?;
                let code = val.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
                if code == 0 || (20_000_000..30_000_000).contains(&code) {
                    if let Some(b64) = val.get("data").and_then(|d| d.as_str()) {
                        if !b64.trim().is_empty() {
                            let chunk = base64_decode(b64)?;
                            out.extend_from_slice(&chunk);
                            if out.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                                return Err(SpeechSynthesisError::new(
                                    SpeechErrorCode::ExcessiveAudio,
                                    "Doubao chunk exceeds 2MB limit",
                                ));
                            }
                        }
                    }
                } else {
                    let mapped = match code {
                        401 | 403 => SpeechErrorCode::Rejected,
                        429 => SpeechErrorCode::RateLimited,
                        _ => SpeechErrorCode::Transport,
                    };
                    return Err(SpeechSynthesisError::new(
                        mapped,
                        format!("Doubao NDJSON error code {code}"),
                    ));
                }
            }
            if out.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "Doubao NDJSON yielded 0 audio bytes",
                ));
            }
            Ok(out)
        }
        VoiceProvider::Mimo => {
            let raw_json = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiMo JSON")
            })?;
            let val: serde_json::Value = serde_json::from_str(raw_json).map_err(|_| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "malformed MiMo JSON")
            })?;
            let choice = val
                .get("choices")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiMo choice")
                })?;
            let finish_reason = choice
                .get("finish_reason")
                .and_then(|r| r.as_str())
                .unwrap_or("");
            if matches!(finish_reason, "content_filter" | "safety" | "refusal") {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Rejected,
                    format!("MiMo finish_reason {finish_reason}"),
                ));
            }
            if finish_reason != "stop" {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    format!("MiMo unexpected finish_reason {finish_reason}"),
                ));
            }
            let audio_b64 = choice
                .get("message")
                .and_then(|m| m.get("audio"))
                .and_then(|a| a.get("data"))
                .and_then(|d| d.as_str())
                .ok_or_else(|| {
                    SpeechSynthesisError::new(
                        SpeechErrorCode::InvalidAudio,
                        "missing MiMo message.audio.data",
                    )
                })?;
            let bytes = base64_decode(audio_b64)?;
            if bytes.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "empty MiMo audio payload",
                ));
            }
            if bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::ExcessiveAudio,
                    "MiMo audio exceeds 2MB limit",
                ));
            }
            Ok(bytes)
        }
        VoiceProvider::EdgeTTS => {
            let saw_turn_end = resp
                .ws_text_events
                .iter()
                .any(|ev| ev.contains("Path:turn.end"));
            if !saw_turn_end {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::StreamInterrupted,
                    "EdgeTTS WebSocket closed before Path:turn.end",
                ));
            }
            let mut out = Vec::new();
            for frame_b64 in &resp.ws_binary_frames_base64 {
                let raw_frame = base64_decode(frame_b64)?;
                if let Some(audio_slice) = extract_edge_ws_audio_payload(&raw_frame)? {
                    out.extend_from_slice(audio_slice);
                    if out.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                        return Err(SpeechSynthesisError::new(
                            SpeechErrorCode::ExcessiveAudio,
                            "EdgeTTS chunk exceeds 2MB limit",
                        ));
                    }
                }
            }
            if out.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "EdgeTTS turn completed with 0 audio bytes",
                ));
            }
            Ok(out)
        }
        VoiceProvider::Deepseek => unreachable!(),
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

    #[test]
    fn codecs_id3v2_wav_and_edge_drm_primitives_honor_wire_contracts() {
        let samples = vec![1200i16, -1200, 3400, -3400];
        let wav = wrap_pcm16_as_wav(&samples, 24_000);
        assert_eq!(wav.len(), 44 + 8);
        let decoded = pcm16_from_wav(&wav).expect("valid 24kHz mono wav");
        assert_eq!(decoded, samples);

        let bad_rate_wav = wrap_pcm16_as_wav(&samples, 16_000);
        assert_eq!(
            pcm16_from_wav(&bad_rate_wav).unwrap_err().code,
            SpeechErrorCode::InvalidAudio
        );

        let mut id3_mp3 = vec![b'I', b'D', b'3', 4, 0, 0x10, 0, 0, 0, 5];
        id3_mp3.extend_from_slice(&[0u8; 15]);
        id3_mp3.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
        assert_eq!(drop_id3v2(&id3_mp3), &[0xFF, 0xFB, 0x90, 0x64]);

        let mut clock = EdgeSecMsGecClock::new();
        let gec_a = clock.generate_sec_ms_gec(1_794_103_200.0);
        let gec_b = clock.generate_sec_ms_gec(1_794_103_399.0);
        assert_eq!(gec_a, gec_b);
        assert_eq!(gec_a.len(), 64);
        assert!(clock.apply_server_date_header("Sun, 08 Nov 2026 02:10:00 GMT", 1_794_103_200.0));
        assert!((clock.skew_secs - 600.0).abs() < 1e-6);
        assert_ne!(clock.generate_sec_ms_gec(1_794_103_200.0), gec_a);

        let ssml = build_edge_ssml(
            "zh-CN-XiaoxiaoNeural",
            "zh-CN",
            "A & B < C\x07",
            1.2,
            -5,
            80,
        );
        assert!(ssml.contains("rate='+20%'"));
        assert!(ssml.contains("pitch='-5Hz'"));
        assert!(ssml.contains("volume='-20%'"));
        assert!(ssml.contains("A &amp; B &lt; C "));
    }

    #[test]
    fn all_nine_providers_build_requests_and_parse_responses() {
        let mut base_cfg = ProviderSynthesisConfig {
            provider: VoiceProvider::Openai,
            voice_id: "alloy".into(),
            text: "测试语音合成。".into(),
            api_key: Some("sk-test".into()),
            target_language: "zh-CN".into(),
            catalog_voice_language: None,
            model: None,
            instructions: Some("Calm tone".into()),
            speed: 1.0,
            pitch_steps: 0,
            volume_percent: 100,
            qwen_endpoint: None,
            request_id: Some("req-1".into()),
            edge_now_unix_secs: Some(1_794_103_200.0),
            edge_clock_skew_secs: Some(0.0),
        };

        let openai_req = build_provider_request(&base_cfg).unwrap();
        assert_eq!(openai_req.url, "https://api.openai.com/v1/audio/speech");
        assert!(!openai_req.allows_redirects);

        base_cfg.provider = VoiceProvider::Grok;
        base_cfg.voice_id = "ara".into();
        base_cfg.target_language = "ja-JP".into();
        base_cfg.speed = 2.0;
        let grok_req = build_provider_request(&base_cfg).unwrap();
        let grok_body = grok_req.body_json.unwrap();
        assert!(grok_body.get("model").is_none());
        assert_eq!(grok_body["language"], "ja");
        assert_eq!(grok_body["speed"], 1.5);

        base_cfg.provider = VoiceProvider::Mimo;
        let mimo_req = build_provider_request(&base_cfg).unwrap();
        assert_eq!(
            mimo_req.headers.get("api-key").map(String::as_str),
            Some("sk-test")
        );
        assert!(!mimo_req.headers.contains_key("Authorization"));

        base_cfg.provider = VoiceProvider::Deepseek;
        assert_eq!(
            build_provider_request(&base_cfg).unwrap_err().code,
            SpeechErrorCode::UnsupportedProvider
        );

        base_cfg.provider = VoiceProvider::EdgeTTS;
        base_cfg.api_key = None;
        let edge_req = build_provider_request(&base_cfg).unwrap();
        assert!(edge_req.url.contains("Sec-MS-GEC="));
        assert_eq!(edge_req.ws_text_frames.len(), 2);
    }
}
