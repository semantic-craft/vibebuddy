pub mod antigravity;
pub mod hooks;

use crate::types::{
    DecodeDecision, IngestError, PlatformId, SourceDecoder, MAX_HOOK_PAYLOAD_BYTES,
    };
use antigravity::decode_antigravity_object;
use hooks::{
    decode_cindy_object, decode_claude_or_codex_object, decode_grok_build_object,
    decode_zcode_object, is_native_grok_build_payload,
};
use serde_json::Value;
use sonori_contract::{IngestEvent, SpeakerIdentity};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct HookDecodeContext {
    pub local_scope: String,
    pub home_dir: PathBuf,
    pub in_memory_transcripts: BTreeMap<PathBuf, Vec<u8>>,
    pub symlink_paths: BTreeSet<PathBuf>,
}

impl Default for HookDecodeContext {
    fn default() -> Self {
        Self {
            local_scope: "local:default".to_string(),
            home_dir: PathBuf::from("/Users/test"),
            in_memory_transcripts: BTreeMap::new(),
            symlink_paths: BTreeSet::new(),
        }
    }
}


pub fn decode_hook_payload(
    raw_json: &[u8],
    agent_query: &str,
    event_query: &str,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    if raw_json.len() > MAX_HOOK_PAYLOAD_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let val: Value = serde_json::from_slice(raw_json).map_err(|_| IngestError::InvalidJson)?;
    let obj = val.as_object().ok_or(IngestError::InvalidJson)?;

    let effective_agent = if agent_query == PlatformId::ClaudeCode.as_str()
        && is_native_grok_build_payload(obj)
    {
        PlatformId::GrokBuild.as_str()
    } else {
        agent_query
    };

    let platform = PlatformId::from_slug(effective_agent).ok_or(IngestError::UnsupportedPlatform)?;
    match platform {
        PlatformId::Cindy => decode_cindy_object(obj, ctx, received_at_secs),
        PlatformId::ClaudeCode => {
            decode_claude_or_codex_object(PlatformId::ClaudeCode, obj, ctx, received_at_secs)
        }
        PlatformId::Codex => {
            decode_claude_or_codex_object(PlatformId::Codex, obj, ctx, received_at_secs)
        }
        PlatformId::DeepSeekHarness => {
            decode_claude_or_codex_object(PlatformId::DeepSeekHarness, obj, ctx, received_at_secs)
        }
        PlatformId::Antigravity => {
            decode_antigravity_object(obj, event_query, ctx, received_at_secs)
        }
        PlatformId::GrokBuild => decode_grok_build_object(obj, ctx, received_at_secs),
        PlatformId::ZCode => decode_zcode_object(obj, ctx, received_at_secs),
        PlatformId::GrokBot | PlatformId::Herdr => Err(IngestError::UnsupportedPlatform),
    }
}


pub(crate) fn build_ingest_event(
    platform: PlatformId,
    speaker: SpeakerIdentity,
    session_for_id: &str,
    native_id: String,
    is_opening: bool,
    body_text: String,
    occurred_at_secs: Option<i64>,
    received_at_secs: i64,
    ctx: &HookDecodeContext,
) -> IngestEvent {
    let scope = platform.account_scope(&ctx.local_scope);
    let report_id =
        IngestEvent::canonical_report_id(platform.as_str(), &scope, session_for_id, &native_id);
    IngestEvent {
        report_id,
        agent: speaker,
        is_opening,
        body_text,
        occurred_at_secs: occurred_at_secs.unwrap_or(received_at_secs),
        received_at_secs,
        source_time_unknown: occurred_at_secs.is_none(),
    }
}

pub(crate) fn valid_non_empty_bounded(text: &str, max_bytes: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_bytes
}


macro_rules! impl_webhook_decoder {
    ($name:ident, $platform:expr, $default_event:expr) => {
        #[derive(Debug, Clone, Default)]
        pub struct $name {
            pub context: HookDecodeContext,
        }

        impl SourceDecoder for $name {
            fn platform_id(&self) -> &'static str {
                $platform.as_str()
            }

            fn decode_payload(
                &self,
                raw_json: &[u8],
                received_at_secs: i64,
            ) -> Result<Vec<IngestEvent>, String> {
                match decode_hook_payload(
                    raw_json,
                    $platform.as_str(),
                    $default_event,
                    &self.context,
                    received_at_secs,
                ) {
                    Ok(DecodeDecision::Emitted(events)) => Ok(events),
                    Ok(DecodeDecision::Ignored(_)) => Ok(Vec::new()),
                    Err(err) => Err(err.as_message()),
                }
            }
        }
    };
}

impl_webhook_decoder!(CindyDecoder, PlatformId::Cindy, "");
impl_webhook_decoder!(ClaudeCodeDecoder, PlatformId::ClaudeCode, "");
impl_webhook_decoder!(CodexDecoder, PlatformId::Codex, "");
impl_webhook_decoder!(AntigravityDecoder, PlatformId::Antigravity, "Stop");
impl_webhook_decoder!(GrokBuildDecoder, PlatformId::GrokBuild, "");
impl_webhook_decoder!(ZCodeDecoder, PlatformId::ZCode, "");
