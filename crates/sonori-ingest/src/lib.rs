//! Boundary adapters for 6 agent platforms (`/hook` HTTP, DSH V4 zstd, Grok Bot cache, Herdr socket).
//! Parses untrusted bytes into `sonori_contract::IngestEvent`.

pub mod arc;
pub mod dsh;
pub mod feeds;
pub mod http;
pub mod installer;
pub mod types;
pub mod webhooks;
pub mod zstd;

#[cfg(test)]
mod tests_decoders;
#[cfg(test)]
mod tests_installer;

pub use arc::{
    clean_user_prompt, extract_workspace_from_user_info, read_bounded_jsonl_line,
    scan_antigravity_transcript, scan_codex_rollout, ConversationArc,
};
pub use dsh::{DeepSeekHarnessDecoder, DshSessionFeed};
pub use feeds::{
    classify_grok_bot_blob, encode_grok_bot_blob_filename, GrokBotBlobKind, GrokBotDecoder,
    GrokBotFeed, HerdrDecoder, HerdrFeed, HerdrPaneStatus,
};
pub use http::{
    parse_and_authenticate_http_request, HookEndpoint, ParsedHttpRequest, WireParseOutcome,
};
pub use installer::{HookInstallError, HookInstaller};
pub use types::*;
pub use webhooks::{
    decode_hook_payload, AntigravityDecoder, CindyDecoder, CodexDecoder, HookDecodeContext,
};
pub use zstd::{
    decompress_zstd_frame, encode_zstd_raw_frame, encode_zstd_rle_frame, scan_zstd_frame_end,
};
