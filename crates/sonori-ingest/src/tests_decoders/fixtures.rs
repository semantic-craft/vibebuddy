use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GoldenIngestFile {
    pub webhook_vectors: Vec<WebhookVector>,
    pub antigravity_vectors: Vec<AntigravityVector>,
    pub dsh_vectors: Vec<DshVector>,
    pub grok_bot_vectors: Vec<GrokBotVector>,
    pub herdr_vectors: Vec<HerdrVector>,
    pub http_wire_vectors: Vec<HttpWireVector>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WebhookVector {
    pub id: String,
    pub agent: String,
    pub event: String,
    pub received_at_secs: i64,
    pub payload: Value,
    pub expect_outcome: String,
    pub expected_source: Option<String>,
    pub expected_session: Option<String>,
    pub expected_native_id: Option<String>,
    pub expected_native_id_prefix: Option<String>,
    pub expected_is_opening: Option<bool>,
    pub expected_body: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AntigravityVector {
    pub id: String,
    pub event: String,
    pub home: String,
    pub payload: Value,
    pub compact_lines: Vec<String>,
    pub full_lines: Vec<String>,
    pub symlink_paths: Vec<String>,
    pub expect_outcome: String,
    pub expected_is_opening: Option<bool>,
    pub expected_body: Option<String>,
    pub expected_rejection: Option<String>,
    pub expected_session: Option<String>,
    pub expected_cwd: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DshExpectedEvent {
    pub native_id: String,
    pub is_opening: bool,
    pub body: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DshVector {
    pub id: String,
    pub since_ms: Option<i64>,
    pub baseline_frame_count: Option<usize>,
    pub frames: Option<Vec<Vec<String>>>,
    pub expected_events: Option<Vec<DshExpectedEvent>>,
    pub raw_frame_hex: Option<String>,
    pub expect_scan_error: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GrokBotExpectedEvent {
    pub native_id: String,
    pub speaker_session: String,
    pub is_opening: bool,
    pub body: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GrokBotVector {
    pub id: String,
    pub since_ms: i64,
    pub account: String,
    pub bot: String,
    pub roster_blob: Value,
    pub transcript_blob: Value,
    pub expected_events: Vec<GrokBotExpectedEvent>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HerdrVector {
    pub id: String,
    pub ndjson_lines: Vec<String>,
    pub expected_events: Vec<GrokBotExpectedEvent>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HttpWireVector {
    pub id: String,
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    #[serde(default)]
    pub seed_duplicate: bool,
    pub disable_platform: Option<String>,
    pub expected_status: u16,
}

pub(super) fn load_golden() -> GoldenIngestFile {
    let raw = include_str!("../../../../Tests/golden/ingest_payloads.json");
    serde_json::from_str(raw).expect("parse ingest_payloads.json")
}

pub(super) fn decode_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}
