pub mod antigravity;
pub mod hooks;

pub use crate::event::HookDecodeContext;
use crate::types::{
    DecodeDecision, IngestError, PlatformId, SourceDecoder, MAX_HOOK_PAYLOAD_BYTES,
};
use antigravity::decode_antigravity_object;
use hooks::decode_codex_object;
use serde_json::Value;
use sonori_contract::IngestEvent;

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

    let platform = PlatformId::from_slug(agent_query).ok_or(IngestError::UnsupportedPlatform)?;
    match platform {
        PlatformId::Codex => decode_codex_object(PlatformId::Codex, obj, ctx, received_at_secs),
        PlatformId::DeepSeekHarness => {
            decode_codex_object(PlatformId::DeepSeekHarness, obj, ctx, received_at_secs)
        }
        PlatformId::Antigravity => {
            decode_antigravity_object(obj, event_query, ctx, received_at_secs)
        }
        PlatformId::Herdr => Err(IngestError::UnsupportedPlatform),
    }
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

impl_webhook_decoder!(CodexDecoder, PlatformId::Codex, "");
impl_webhook_decoder!(AntigravityDecoder, PlatformId::Antigravity, "Stop");
