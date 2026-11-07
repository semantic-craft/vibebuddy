//! Boundary adapters for 9 agent platforms (`/hook` HTTP, DSH V4 zstd, Grok Bot cache, Herdr socket).
//! Parses untrusted bytes into `sonori_contract::IngestEvent`. Populated in Slice F.

use sonori_contract::IngestEvent;

pub trait SourceDecoder {
    fn platform_id(&self) -> &'static str;
    fn decode_payload(&self, raw_json: &[u8], received_at_secs: i64) -> Result<Vec<IngestEvent>, String>;
}
