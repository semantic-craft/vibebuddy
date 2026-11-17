//! Boundary adapters for 5 agent platforms (`/hook` HTTP, DSH V4 zstd, Grok Bot cache, Herdr socket).
//! Parses untrusted bytes into `sonori_contract::IngestEvent`.

pub mod arc;
pub mod dsh;
pub mod dsh_stream;
pub mod dsh_zstd_helper;
pub mod feeds;
pub mod http;
pub mod installer;
pub mod types;
pub mod webhooks;
pub mod zstd;

#[cfg(test)]
mod tests_decoders;
#[cfg(test)]
mod tests_dsh_stream;
#[cfg(test)]
mod tests_installer;

pub use arc::{
    clean_user_prompt, extract_workspace_from_user_info, read_bounded_jsonl_line,
    scan_antigravity_transcript, scan_codex_rollout, ConversationArc,
};
pub use dsh::{DeepSeekHarnessDecoder, DshSessionFeed};
pub use dsh_stream::scan_zstd_frame_end_from_reader;
pub use dsh_zstd_helper::{DshNodeZstdHelper, DEFAULT_DSH_NODE_BIN};
pub use feeds::{
    classify_grok_bot_blob, encode_grok_bot_blob_filename, GrokBotBlobKind, GrokBotDecoder,
    GrokBotFeed, HerdrDecoder, HerdrFeed, HerdrPaneStatus,
};
pub use http::{
    parse_and_authenticate_http_request, HookEndpoint, ParsedHttpRequest, WireParseOutcome,
};
pub use installer::{HookInstallError, HookInstaller};
pub use types::{
    base32_decode_utf8, base32_encode_lower, constant_time_eq, has_symlink_component,
    parse_iso8601_ms, parse_iso8601_secs, sha256_digest, sha256_hex, AntigravityRejection,
    DecodeDecision, HookStatus, IngestError, PlatformId, SourceDecoder, MAX_ANTIGRAVITY_TAIL_BYTES,
    MAX_DSH_FRAME_BYTES, MAX_GROK_BOT_BLOB_BYTES, MAX_HERDR_LINE_BYTES, MAX_HOOK_HEADER_BYTES,
    MAX_HOOK_PAYLOAD_BYTES, MAX_HOOK_WIRE_BYTES, MAX_SESSION_ID_BYTES, MAX_TEXT_BYTES,
    MAX_TURN_ID_BYTES,
};
pub use webhooks::{
    decode_hook_payload, AntigravityDecoder, CodexDecoder, HookDecodeContext,
};
pub use zstd::{
    decompress_zstd_frame, decompress_zstd_frame_with, encode_zstd_raw_frame,
    encode_zstd_rle_frame, scan_zstd_frame_end,
};
