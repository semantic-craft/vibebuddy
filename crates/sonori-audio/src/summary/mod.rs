pub mod briefing;
mod http;
mod pipeline;
mod types;

pub use http::{
    build_summary_http_request, build_summary_http_request_with_model, parse_summary_http_response,
};
pub use pipeline::{
    format_news_broadcast, resolve_project_name, summary_provider_voice_slot, SummaryPipeline,
};
pub use types::{
    build_japanese_rewrite_prompt, extract_valid_text, SummaryCache, SummaryCacheKey,
    SummaryCompletionEnvelope, SummaryError, SummaryJob, SummaryLengthValidator, SummaryOutcome,
    SummaryTransport,
};
