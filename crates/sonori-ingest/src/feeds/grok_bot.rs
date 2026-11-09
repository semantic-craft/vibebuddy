use crate::types::{
    base32_decode_utf8, base32_encode_lower, default_opening_line, IngestError,
    PlatformId, SourceDecoder, MAX_GROK_BOT_BLOB_BYTES, MAX_TEXT_BYTES,
};
use crate::webhooks::{build_ingest_event, HookDecodeContext};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sonori_contract::{IngestEvent, SpeakerIdentity};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GrokBotBlobKind {
    Roster { account: String },
    Transcript { account: String, bot: String },
}

const GROK_BOT_KEY_PREFIX: &str = "sand.client.slice.account.";
const GROK_BOT_TRANSCRIPT_MARKER: &str = ".transcript.replicas.";
const GROK_BOT_ROSTER_SUFFIX: &str = ".roster.last-roster";

pub fn classify_grok_bot_blob(filename: &str) -> Option<GrokBotBlobKind> {
    let stem = filename.strip_suffix(".blob")?;
    let key = base32_decode_utf8(stem)?;
    if !key.starts_with(GROK_BOT_KEY_PREFIX) {
        return None;
    }
    if let Some(pos) = key.find(GROK_BOT_TRANSCRIPT_MARKER) {
        let account = &key[..pos];
        let bot = &key[pos + GROK_BOT_TRANSCRIPT_MARKER.len()..];
        if account.len() <= GROK_BOT_KEY_PREFIX.len() || bot.is_empty() {
            return None;
        }
        return Some(GrokBotBlobKind::Transcript {
            account: account.to_string(),
            bot: bot.to_string(),
        });
    }
    if let Some(account) = key.strip_suffix(GROK_BOT_ROSTER_SUFFIX) {
        if account.len() > GROK_BOT_KEY_PREFIX.len() {
            return Some(GrokBotBlobKind::Roster {
                account: account.to_string(),
            });
        }
    }
    None
}

pub fn encode_grok_bot_blob_filename(blob: &GrokBotBlobKind) -> String {
    let key = match blob {
        GrokBotBlobKind::Roster { account } => format!("{account}{GROK_BOT_ROSTER_SUFFIX}"),
        GrokBotBlobKind::Transcript { account, bot } => {
            format!("{account}{GROK_BOT_TRANSCRIPT_MARKER}{bot}")
        }
    };
    format!("{}.blob", base32_encode_lower(&key))
}

fn extract_grok_bot_prompt_text(content: &Value) -> Option<String> {
    if let Some(s) = content.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() && trimmed.len() <= MAX_TEXT_BYTES {
            return Some(trimmed.to_string());
        }
        return None;
    }
    if let Some(arr) = content.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(s) = item.as_str() {
                if !s.trim().is_empty() {
                    parts.push(s.trim().to_string());
                }
            } else if let Some(obj) = item.as_object() {
                if let Some(t) = obj.get("text").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        parts.push(t.trim().to_string());
                    }
                }
            }
        }
        let joined = parts.join("\n");
        if !joined.is_empty() && joined.len() <= MAX_TEXT_BYTES {
            return Some(joined);
        }
    }
    if let Some(obj) = content.as_object() {
        if let Some(t) = obj.get("text").and_then(Value::as_str) {
            let trimmed = t.trim();
            if !trimmed.is_empty() && trimmed.len() <= MAX_TEXT_BYTES {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct GrokBotFeed {
    pub since_ms: i64,
    pub local_scope: String,
    pub rosters: BTreeMap<String, BTreeMap<String, String>>,
    pub last_seq: BTreeMap<String, i64>,
}

impl GrokBotFeed {
    pub fn new(since_ms: i64, local_scope: impl Into<String>) -> Self {
        Self {
            since_ms,
            local_scope: local_scope.into(),
            rosters: BTreeMap::new(),
            last_seq: BTreeMap::new(),
        }
    }

    pub fn ingest_roster_blob(
        &mut self,
        account: &str,
        raw_json: &[u8],
    ) -> Result<BTreeMap<String, String>, IngestError> {
        if raw_json.len() > MAX_GROK_BOT_BLOB_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let val: Value = serde_json::from_slice(raw_json).map_err(|_| IngestError::InvalidJson)?;
        let rows = val
            .as_object()
            .and_then(|o| o.get("value"))
            .and_then(Value::as_object)
            .and_then(|v| v.get("rows"))
            .and_then(Value::as_array)
            .ok_or(IngestError::InvalidSchema("grok_bot_roster_rows"))?;
        let mut bots = BTreeMap::new();
        for row in rows {
            let Some(obj) = row.as_object() else {
                continue;
            };
            if obj.get("isGroup").and_then(Value::as_bool) != Some(false) {
                continue;
            }
            let Some(id) = obj.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let name = obj
                .get("name")
                .and_then(Value::as_str)
                .map(|n| n.chars().take(120).collect::<String>())
                .unwrap_or_default();
            bots.insert(id.to_string(), name);
        }
        self.rosters.insert(account.to_string(), bots.clone());
        Ok(bots)
    }

    pub fn ingest_transcript_blob(
        &mut self,
        account: &str,
        bot: &str,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if raw_json.len() > MAX_GROK_BOT_BLOB_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let is_direct_bot = self
            .rosters
            .get(account)
            .map(|r| r.contains_key(bot))
            .unwrap_or(false);
        if !is_direct_bot {
            return Ok(Vec::new());
        }
        let val: Value = serde_json::from_slice(raw_json).map_err(|_| IngestError::InvalidJson)?;
        let entries = val
            .as_object()
            .and_then(|o| o.get("value"))
            .and_then(Value::as_object)
            .and_then(|v| v.get("entries"))
            .and_then(Value::as_array)
            .ok_or(IngestError::InvalidSchema("grok_bot_entries"))?;

        let floor = self.last_seq.get(bot).copied().unwrap_or(i64::MIN);
        let mut max_seq = floor;
        let mut emitted = Vec::new();
        let ctx = HookDecodeContext {
            local_scope: self.local_scope.clone(),
            ..Default::default()
        };
        let speaker = SpeakerIdentity {
            source: PlatformId::GrokBot.as_str().to_string(),
            session_id: format!("bot:{bot}"),
        };

        for row in entries {
            let Some(obj) = row.as_object() else {
                continue;
            };
            let Some(id) = obj.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let Some(seq) = obj.get("seq").and_then(Value::as_i64) else {
                continue;
            };
            let Some(ts_ms) = obj
                .get("timestampMs")
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
                .filter(|&t| t > 0)
            else {
                continue;
            };

            let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
            let extracted: Option<(bool, String)> = match kind {
                "message" => {
                    let is_user = obj.get("role").and_then(Value::as_str) == Some("user");
                    let no_from_agent =
                        obj.get("fromAgent").map(Value::is_null).unwrap_or(true);
                    let not_streaming =
                        obj.get("isStreaming").and_then(Value::as_bool) != Some(true);
                    let text = obj
                        .get("content")
                        .and_then(extract_grok_bot_prompt_text);
                    if is_user && no_from_agent && not_streaming && text.is_some() {
                        let native_id = format!("start:{id}");
                        Some((true, default_opening_line(&native_id)))
                    } else {
                        None
                    }
                }
                "send-message" => {
                    let no_deliver_to =
                        obj.get("deliverTo").map(Value::is_null).unwrap_or(true);
                    let valid_author = match obj.get("author").and_then(Value::as_object) {
                        None => true,
                        Some(a) => a.get("id").and_then(Value::as_str) == Some(bot),
                    };
                    let msg = obj.get("message").and_then(Value::as_object);
                    let is_text =
                        msg.and_then(|m| m.get("type")).and_then(Value::as_str) == Some("text");
                    let content = msg.and_then(|m| m.get("content")).and_then(Value::as_str);
                    if no_deliver_to && valid_author && is_text {
                        if let Some(c) = content {
                            if !c.trim().is_empty() && c.len() <= MAX_TEXT_BYTES {
                                Some((false, c.to_string()))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };

            let Some((is_opening, body)) = extracted else {
                continue;
            };
            if seq > max_seq {
                max_seq = seq;
            }
            if seq <= floor || ts_ms < self.since_ms {
                continue;
            }
            let native_id = format!("{}:{id}", if is_opening { "start" } else { "bot" });
            emitted.push(build_ingest_event(
                PlatformId::GrokBot,
                speaker.clone(),
                bot,
                native_id,
                is_opening,
                body,
                Some(ts_ms.div_euclid(1000)),
                received_at_secs,
                &ctx,
            ));
        }

        if max_seq > floor {
            self.last_seq.insert(bot.to_string(), max_seq);
        }
        Ok(emitted)
    }
}

#[derive(Debug, Clone, Default)]
pub struct GrokBotDecoder {
    pub local_scope: String,
}

impl SourceDecoder for GrokBotDecoder {
    fn platform_id(&self) -> &'static str {
        PlatformId::GrokBot.as_str()
    }

    fn decode_payload(
        &self,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, String> {
        let scope = if self.local_scope.is_empty() {
            "local:default"
        } else {
            &self.local_scope
        };
        let mut feed = GrokBotFeed::new(0, scope);
        feed.rosters.insert(
            "sand.client.slice.account.default".to_string(),
            BTreeMap::from([("bot-default".to_string(), "Bot".to_string())]),
        );
        feed.ingest_transcript_blob(
            "sand.client.slice.account.default",
            "bot-default",
            raw_json,
            received_at_secs,
        )
        .map_err(|e| e.as_message())
    }
}
