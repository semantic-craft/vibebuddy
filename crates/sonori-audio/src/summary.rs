use serde::{Deserialize, Serialize};
use sonori_contract::{
    BroadcastStyle, FailureNoticeReason, SpeakerIdentity, SummaryForm, SummaryProvider,
    VoiceProvider,
};
use sonori_macos_sys::TextLanguageCheck;
use std::collections::VecDeque;

use crate::notices::spoken_failure_notice;
use crate::tiers::{effective_cache_tier, BroadcastTier};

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
    pub const JA_SHORT_MAX_SENTENCES: usize = 2;
    pub const MAX_NEWS_SENTENCES: usize = 3;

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
                SummaryForm::Short => 260,
                SummaryForm::Standard => 520,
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
        let max_sentences = match form {
            SummaryForm::Short => 6,
            SummaryForm::Standard => 8,
            SummaryForm::Detailed => 12,
        };
        if char_count > max_chars || sentence_count > max_sentences {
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
            "以下の要約案をニュースキャスター風の自然な日本語プレーンテキストのみに書き直してください。上限は160文字以内、最大2文以内とし、Markdown記号やコードブロックは一切含めないでください。\n\n{}",
            trimmed
        ),
        SummaryForm::Standard => format!(
            "以下の要約案をニュースキャスター風の自然な日本語プレーンテキストのみ（上限520文字以内、最大3文以内、Markdownなし）に書き直してください。\n\n{}",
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
    pub style: BroadcastStyle,
    pub tier: Option<BroadcastTier>,
    pub include_mission: Option<bool>,
    pub provider: SummaryProvider,
}

#[derive(Debug, Clone)]
pub struct SummaryCache {
    capacity: usize,
    entries: VecDeque<(SummaryCacheKey, String)>,
}

impl Default for SummaryCache {
    fn default() -> Self { Self::new(Self::DEFAULT_CAPACITY) }
}

impl SummaryCache {
    pub const SCHEMA_VERSION: &'static str = "v8";
    pub const DEFAULT_CAPACITY: usize = 128;
    pub const CACHE_FAILURES: bool = false;

    pub fn new(capacity: usize) -> Self {
        Self { capacity: capacity.max(1), entries: VecDeque::new() }
    }

    pub fn len(&self) -> usize { self.entries.len() }

    pub fn is_empty(&self) -> bool { self.entries.is_empty() }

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
    pub persona_id: Option<String>,
    pub triage_plan: Option<crate::triage::EditorialPlan>,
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
        crate::briefing::build_broadcast_briefing_prompt(job)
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
            persona_prompt: job.persona_prompt.trim().to_string(),
            style: BroadcastStyle::from_persisted_opt(job.persona_id.as_deref()),
            tier: effective_cache_tier(
                job.persona_id.as_deref(),
                job.triage_plan.as_ref().map(|p| p.tier),
            ),
            include_mission: job.triage_plan.as_ref().map(|p| p.include_mission),
            provider: job.primary_provider,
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

pub fn resolve_project_name(speaker: &SpeakerIdentity) -> String {
    let sid = speaker.session_id.trim();
    if let Some(rest) = sid.strip_prefix("project:") {
        if let Some(base) = rest.trim_end_matches('/').rsplit('/').next() {
            if !base.trim().is_empty() {
                return base.trim().to_string();
            }
        }
    }
    if let Some((_, path_part)) = sid.split_once("|path:") {
        if let Some(base) = path_part.trim_end_matches('/').rsplit('/').next() {
            if !base.trim().is_empty() {
                return base.trim().to_string();
            }
        }
    }
    if let Some((_, right)) = sid.split_once('|') {
        let base = right.trim_end_matches('/').rsplit('/').next().unwrap_or(right);
        if !base.trim().is_empty() && base != "none" {
            return base.trim().to_string();
        }
    }
    if let Some(bot) = sid.strip_prefix("bot:") {
        if !bot.trim().is_empty() {
            return bot.trim().to_string();
        }
    }
    match speaker.source.as_str() {
        "codex" => "Codex".to_string(),
        "antigravity" => "Antigravity".to_string(),
        "deepseek-harness" => "DeepSeek Harness".to_string(),
        "grok-bot" => "Grok Bot".to_string(),
        "herdr" => "Herdr".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "当前项目".to_string(),
    }
}

pub fn format_news_broadcast(_project_name: &str, raw_text: &str) -> String {
    crate::briefing::sanitize_spoken_briefing(
        raw_text,
        SummaryLengthValidator::MAX_NEWS_SENTENCES,
        240,
    )
}

pub fn summary_provider_voice_slot(provider: SummaryProvider) -> VoiceProvider {
    match provider {
        SummaryProvider::Gemini => VoiceProvider::Gemini,
        SummaryProvider::Qwen => VoiceProvider::Qwen,
        SummaryProvider::Openai => VoiceProvider::Openai,
        SummaryProvider::Deepseek => VoiceProvider::Deepseek,
    }
}

fn build_chat_messages(
    system_role: &str,
    system_prompt: Option<&str>,
    user_prompt: &str,
) -> Vec<serde_json::Value> {
    let mut messages = Vec::with_capacity(2);
    if let Some(sys) = system_prompt {
        messages.push(serde_json::json!({ "role": system_role, "content": sys }));
    }
    messages.push(serde_json::json!({ "role": "user", "content": user_prompt }));
    messages
}

pub fn build_summary_http_request(
    provider: SummaryProvider,
    api_key: &str,
    prompt: &str,
) -> (String, Vec<(String, String)>, Vec<u8>) {
    let (system_prompt, user_prompt) = crate::briefing::split_editorial_prompt(prompt);
    match provider {
        SummaryProvider::Gemini => {
            let url = "https://generativelanguage.googleapis.com/v1/interactions".to_string();
            let headers = vec![
                ("x-goog-api-key".to_string(), api_key.to_string()),
                ("Api-Revision".to_string(), "2026-05-20".to_string()),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let mut body = serde_json::json!({
                "model": "gemini-3.5-flash-lite",
                "store": false,
                "stream": false,
                "generation_config": {
                    "thinking_level": "low",
                    "max_output_tokens": 1024
                },
                "input": user_prompt
            });
            if let Some(sys) = system_prompt {
                body["system_instruction"] = serde_json::Value::String(sys.to_string());
            }
            (url, headers, serde_json::to_vec(&body).unwrap_or_default())
        }
        other => {
            let (url, model) = match other {
                SummaryProvider::Qwen => (
                    "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions",
                    "qwen-turbo".to_string(),
                ),
                SummaryProvider::Openai => {
                    let configured = std::env::var("SONORI_OPENAI_SUMMARY_MODEL")
                        .ok()
                        .map(|v| v.trim().to_string())
                        .filter(|v| !v.is_empty())
                        .unwrap_or_else(|| "gpt-5.6-luna".to_string());
                    ("https://api.openai.com/v1/chat/completions", configured)
                }
                SummaryProvider::Deepseek => (
                    "https://api.deepseek.com/chat/completions",
                    "deepseek-flash".to_string(),
                ),
                SummaryProvider::Gemini => unreachable!(),
            };
            let headers = vec![
                ("Authorization".to_string(), format!("Bearer {api_key}")),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let sys_role = if other == SummaryProvider::Openai { "developer" } else { "system" };
            let messages = build_chat_messages(sys_role, system_prompt, user_prompt);
            let is_reasoning = other == SummaryProvider::Openai
                && (model.starts_with("gpt-5")
                    || model.starts_with("o1")
                    || model.starts_with("o3")
                    || model.starts_with("o4"));
            let body = if other == SummaryProvider::Deepseek {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "thinking": { "type": "disabled" },
                    "temperature": 0.7
                })
            } else if other == SummaryProvider::Openai && is_reasoning {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "store": false,
                    "reasoning_effort": "low",
                    "max_completion_tokens": 1024
                })
            } else if other == SummaryProvider::Openai {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "store": false,
                    "temperature": 0.7
                })
            } else {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "temperature": 0.7
                })
            };
            (
                url.to_string(),
                headers,
                serde_json::to_vec(&body).unwrap_or_default(),
            )
        }
    }
}

fn collect_text_items(items: &[serde_json::Value]) -> String {
    items
        .iter()
        .filter(|item| item.get("type").and_then(|v| v.as_str()) == Some("text"))
        .filter_map(|item| item.get("text").and_then(|v| v.as_str()))
        .collect()
}

fn extract_interactions_text(val: &serde_json::Value) -> Option<String> {
    if let Some(steps) = val.get("steps").and_then(|v| v.as_array()) {
        let chunks: Vec<String> = steps
            .iter()
            .filter(|s| s.get("type").and_then(|v| v.as_str()) == Some("model_output"))
            .filter_map(|s| s.get("content").and_then(|v| v.as_array()))
            .map(|items| collect_text_items(items))
            .filter(|t| !t.trim().is_empty())
            .collect();
        if !chunks.is_empty() {
            return Some(chunks.join("\n"));
        }
    }
    val.get("outputs")
        .and_then(|v| v.as_array())
        .map(|items| collect_text_items(items))
        .filter(|t| !t.trim().is_empty())
}

fn extract_legacy_candidates_text(val: &serde_json::Value) -> Option<String> {
    let parts = val.pointer("/candidates/0/content/parts")?.as_array()?;
    let joined: String = parts
        .iter()
        .filter(|p| p.get("thought").and_then(|v| v.as_bool()) != Some(true))
        .filter_map(|p| p.get("text").and_then(|v| v.as_str()))
        .collect();
    (!joined.trim().is_empty()).then_some(joined)
}

pub fn parse_summary_http_response(
    provider: SummaryProvider,
    status: u16,
    raw_body: &[u8],
) -> SummaryCompletionEnvelope {
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(raw_body) else {
        return SummaryCompletionEnvelope {
            http_status: status,
            finish_reason: None,
            has_tool_calls: false,
            text: None,
        };
    };
    if provider == SummaryProvider::Gemini {
        let is_interactions =
            val.get("steps").is_some() || val.get("outputs").is_some() || val.get("status").is_some();
        if is_interactions {
            let status_lower = val
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let finish_reason = match status_lower.as_str() {
                "" | "completed" => Some("stop".to_string()),
                "incomplete" | "budget_exceeded" | "requires_continuation" => {
                    Some("max_tokens".to_string())
                }
                "failed" | "cancelled" => Some("refusal".to_string()),
                other => Some(other.to_string()),
            };
            return SummaryCompletionEnvelope {
                http_status: status,
                finish_reason,
                has_tool_calls: false,
                text: extract_interactions_text(&val),
            };
        }
        let legacy_reason = val
            .pointer("/candidates/0/finishReason")
            .and_then(|v| v.as_str())
            .map(|r| if r.eq_ignore_ascii_case("stop") { "stop" } else { r }.to_string())
            .or_else(|| Some("stop".to_string()));
        return SummaryCompletionEnvelope {
            http_status: status,
            finish_reason: legacy_reason,
            has_tool_calls: false,
            text: extract_legacy_candidates_text(&val),
        };
    }
    SummaryCompletionEnvelope {
        http_status: status,
        finish_reason: val.pointer("/choices/0/finish_reason").and_then(|v| v.as_str()).map(str::to_string),
        has_tool_calls: val
            .pointer("/choices/0/message/tool_calls")
            .and_then(|v| v.as_array())
            .is_some_and(|a| !a.is_empty()),
        text: val.pointer("/choices/0/message/content").and_then(|v| v.as_str()).map(str::to_string),
    }
}
