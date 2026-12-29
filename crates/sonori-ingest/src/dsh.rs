//! Accept either a binary session stream or a JSON hook for DeepSeek Harness.
pub use crate::dsh_stream::DshSessionFeed;
use crate::types::{DecodeDecision, PlatformId, SourceDecoder};
use crate::webhooks::{decode_hook_payload, HookDecodeContext};
use sonori_contract::IngestEvent;

#[derive(Debug, Clone, Default)]
pub struct DeepSeekHarnessDecoder {
    pub context: HookDecodeContext,
}

impl SourceDecoder for DeepSeekHarnessDecoder {
    fn platform_id(&self) -> &'static str {
        PlatformId::DeepSeekHarness.as_str()
    }

    fn decode_payload(
        &self,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, String> {
        if raw_json.len() >= 4
            && u32::from_le_bytes([raw_json[0], raw_json[1], raw_json[2], raw_json[3]])
                == 0xFD2F_B528
        {
            let mut feed = DshSessionFeed::new(0, self.context.local_scope.clone());
            return feed
                .ingest_zstd_bytes("stream", raw_json, received_at_secs)
                .map_err(|e| e.as_message());
        }
        match decode_hook_payload(
            raw_json,
            PlatformId::DeepSeekHarness.as_str(),
            "",
            &self.context,
            received_at_secs,
        ) {
            Ok(DecodeDecision::Emitted(events)) => Ok(events),
            Ok(DecodeDecision::Ignored(_)) => Ok(Vec::new()),
            Err(err) => Err(err.as_message()),
        }
    }
}
