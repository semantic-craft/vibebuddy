//! Speech synthesis, LLM summary/rewrite pipeline, and continuous PCM playback queue.

pub use summary::briefing;
pub mod bulletin;
pub mod codec;
pub mod notices;
pub mod providers;
pub mod queue;
pub mod style_specs;
pub mod summary;
pub mod tiers;
pub mod triage;

#[cfg(test)]
mod test_playback;
#[cfg(test)]
mod test_providers;
#[cfg(test)]
mod test_queue;
#[cfg(test)]
mod test_summary;

pub use briefing::{
    build_broadcast_briefing_prompt, sanitize_spoken_briefing, split_editorial_prompt,
    EDITORIAL_PAYLOAD_MARKER,
};
pub use bulletin::{BulletinCacheKey, BulletinJob, BulletinPipeline};
pub use codec::{
    base64_decode, base64_encode, checked_text, decode_audio_to_pcm24k_mono, drop_id3v2,
    hex_decode, hex_encode_upper, pcm16_from_wav, sha256_hex_lower, sha256_hex_upper,
    split_speech_chunks, wrap_pcm16_as_wav, SpeechSynthesisError, JOINED_MAX_AUDIO_BYTES,
    MAX_CHUNK_CHARS, MAX_UTTERANCE_CHARS, NORMAL_SYNTHESIS_MAX_CONCURRENCY,
    SINGLE_CHUNK_MAX_AUDIO_BYTES,
};
pub use notices::spoken_failure_notice;
pub use providers::{
    build_edge_ssml, build_provider_request, default_http_200, default_speed, default_volume,
    extract_edge_ws_audio_payload, parse_provider_response, parse_provider_response_owned,
    resolve_voice_language, EdgeSecMsGecClock, ProviderSynthesisConfig, ProviderWireResponse,
    ProviderWireSpec, QwenEndpointMode,
};
pub use queue::{ContinuousPcmQueue, PlaybackGateState, QueuePlaybackState};
pub use style_specs::{explicit_style_spec, xinwen_lianbo_spec, StyleSpec};
pub use summary::{
    build_japanese_rewrite_prompt, build_summary_http_request,
    build_summary_http_request_with_model, extract_valid_text, format_news_broadcast,
    parse_summary_http_response, resolve_project_name, summary_provider_voice_slot, SummaryCache,
    SummaryCacheKey, SummaryCompletionEnvelope, SummaryError, SummaryJob, SummaryLengthValidator,
    SummaryOutcome, SummaryPipeline, SummaryTransport,
};
pub use tiers::{
    effective_cache_tier, is_auto_news_desk_persona, pinned_tier_for_persona,
    spoken_sanitize_limits, BroadcastTier,
};
pub use triage::{
    build_decision_triage_request, detect_breakthrough_turnaround, detect_pass_signal,
    measure_substantive_prose, parse_decision_triage_response, plan_locally, prune_task_context,
    resolve_editorial_plan, resolve_editorial_plan_with_endpoint, EditorialPlan, LeadAngle,
    NarrativePace, TriageEndpoint, DECISION_TRIAGE_TIMEOUT_SECS, GEMINI_DECISIONS_URL,
    GEMINI_DECISION_MODEL,
};
