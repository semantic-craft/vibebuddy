use sonori_contract::{BroadcastStyle, SpeakerIdentity, SummaryForm, SummaryProvider, VoiceProvider};
use sonori_macos_sys::TextLanguageCheck;

use crate::notices::spoken_failure_notice;
use crate::tiers::effective_cache_tier;

use super::types::{
    build_japanese_rewrite_prompt, extract_valid_text, SummaryCache, SummaryCacheKey,
    SummaryError, SummaryJob, SummaryLengthValidator, SummaryOutcome, SummaryTransport,
};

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
