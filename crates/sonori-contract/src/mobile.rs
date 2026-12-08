use serde::{Deserialize, Serialize};

pub const MOBILE_BROADCAST_SCHEMA_VERSION: u32 = 2;
pub const MOBILE_BROADCAST_MAX_RAW_AUDIO_BYTES: usize = 2_000_000;
pub const MOBILE_BROADCAST_MAX_QUEUE_LEN: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileBroadcastEvent {
    pub schema_version: u32,
    pub id: String,
    pub created_at_secs: i64,
    pub platform: String,
    pub platform_name: String,
    pub speaker_label: String,
    pub headline: String,
    pub lead: String,
    pub highlights: Vec<String>,
    pub spoken_script: String,
    pub style_title: String,
    pub needs_attention: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_raw_base64: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_broadcast_event_serializes_exact_camel_case_wire_contract() {
        let ev = MobileBroadcastEvent {
            schema_version: MOBILE_BROADCAST_SCHEMA_VERSION,
            id: "rep-1".to_string(),
            created_at_secs: 1_760_000_000,
            platform: "codex".to_string(),
            platform_name: "Codex".to_string(),
            speaker_label: "vibebuddy".to_string(),
            headline: "Build green".to_string(),
            lead: "All unit tests passed.".to_string(),
            highlights: vec!["202+ Rust tests".to_string()],
            spoken_script: "Build is green.".to_string(),
            style_title: "标准".to_string(),
            needs_attention: true,
            audio_raw_base64: Some("UklGRg==".to_string()),
        };

        let val = serde_json::to_value(&ev).expect("serialize MobileBroadcastEvent");
        assert_eq!(val["schemaVersion"], 2);
        assert_eq!(val["id"], "rep-1");
        assert_eq!(val["createdAtSecs"], 1_760_000_000);
        assert_eq!(val["platform"], "codex");
        assert_eq!(val["platformName"], "Codex");
        assert_eq!(val["speakerLabel"], "vibebuddy");
        assert_eq!(val["headline"], "Build green");
        assert_eq!(val["lead"], "All unit tests passed.");
        assert_eq!(val["highlights"], serde_json::json!(["202+ Rust tests"]));
        assert_eq!(val["spokenScript"], "Build is green.");
        assert_eq!(val["styleTitle"], "标准");
        assert_eq!(val["needsAttention"], true);
        assert_eq!(val["audioRawBase64"], "UklGRg==");

        let roundtrip: MobileBroadcastEvent =
            serde_json::from_value(val).expect("deserialize MobileBroadcastEvent");
        assert_eq!(roundtrip, ev);

        let no_audio = MobileBroadcastEvent {
            audio_raw_base64: None,
            ..ev
        };
        let no_audio_val = serde_json::to_value(&no_audio).unwrap();
        assert!(no_audio_val.get("audioRawBase64").is_none());
    }
}
