use crate::types::{
    parse_iso8601_secs, DecodeDecision, IngestError, PlatformId,
    MAX_SESSION_ID_BYTES, MAX_TEXT_BYTES, MAX_TURN_ID_BYTES,
};
use crate::webhooks::{build_ingest_event, valid_non_empty_bounded, HookDecodeContext};
use serde_json::{Map, Value};
use sonori_contract::SpeakerIdentity;

pub(crate) fn decode_cindy_object(
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let version = obj
        .get("version")
        .and_then(|v| if v.is_boolean() { None } else { v.as_i64() })
        .ok_or(IngestError::InvalidSchema("cindy_version"))?;
    if version != 1 {
        return Err(IngestError::InvalidSchema("cindy_version"));
    }
    let session_id = obj
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_session_id"))?;
    let delivery_id = obj
        .get("delivery_id")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_delivery_id"))?;
    let text = obj
        .get("text")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_text"))?;
    let timestamp = obj
        .get("timestamp")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_timestamp"))?;

    if !valid_non_empty_bounded(session_id, MAX_SESSION_ID_BYTES)
        || !valid_non_empty_bounded(delivery_id, MAX_TURN_ID_BYTES)
        || !valid_non_empty_bounded(text, MAX_TEXT_BYTES)
    {
        return Err(IngestError::InvalidSchema("cindy_bounds"));
    }
    let occurred_at =
        parse_iso8601_secs(timestamp).ok_or(IngestError::InvalidSchema("cindy_timestamp"))?;
    let native_id = format!("delivery:{delivery_id}");
    let speaker = SpeakerIdentity {
        source: PlatformId::Cindy.as_str().to_string(),
        session_id: session_id.to_string(),
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::Cindy,
        speaker,
        session_id,
        native_id,
        false,
        text.to_string(),
        Some(occurred_at),
        received_at_secs,
        ctx,
    )]))
}

pub(crate) fn decode_codex_object(
    platform: PlatformId,
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = obj
        .get("hook_event_name")
        .and_then(Value::as_str)
        .or_else(|| obj.get("event").and_then(Value::as_str))
        .unwrap_or("");
    if event != "Stop" && event != "PermissionRequest" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    if obj
        .get("subagent")
        .and_then(Value::as_str)
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    let session = obj
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("missing_session_id"))?;
    if session.is_empty() || session.len() > MAX_SESSION_ID_BYTES {
        return Err(IngestError::InvalidSchema("session_id_bounds"));
    }
    let occurred_at = obj
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_iso8601_secs);

    let cwd_project = obj
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|c| c.starts_with('/') && c.len() <= MAX_SESSION_ID_BYTES);
    let speaker_session = match cwd_project {
        Some(cwd) => format!("project:{cwd}"),
        None => session.to_string(),
    };
    let speaker = SpeakerIdentity {
        source: platform.as_str().to_string(),
        session_id: speaker_session,
    };

    if event == "PermissionRequest" {
        let tool_name = obj
            .get("tool_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("操作");
        let native = obj
            .get("turn_id")
            .and_then(Value::as_str)
            .or_else(|| obj.get("completion_id").and_then(Value::as_str))
            .filter(|n| !n.is_empty() && n.len() <= MAX_TURN_ID_BYTES)
            .unwrap_or(session);
        let native_id = format!("perm:{native}:{tool_name}");
        let body = format!("需要你确认：{tool_name}");
        return Ok(DecodeDecision::Emitted(vec![build_ingest_event(
            platform,
            speaker,
            session,
            native_id,
            false,
            body,
            occurred_at,
            received_at_secs,
            ctx,
        )]));
    }

    let text = match obj.get("last_assistant_message").and_then(Value::as_str) {
        Some(t) if !t.trim().is_empty() => t,
        _ => return Ok(DecodeDecision::Ignored("empty_assistant_message")),
    };
    if text.len() > MAX_TEXT_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let native = obj
        .get("turn_id")
        .and_then(Value::as_str)
        .or_else(|| obj.get("completion_id").and_then(Value::as_str))
        .map(ToString::to_string);
    let native = native
        .filter(|n| !n.is_empty() && n.len() <= MAX_TURN_ID_BYTES)
        .ok_or(IngestError::MissingCompletion)?;
    let native_id = if platform == PlatformId::Codex {
        native
    } else {
        format!("hook:{native}")
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        platform,
        speaker,
        session,
        native_id,
        false,
        text.to_string(),
        occurred_at,
        received_at_secs,
        ctx,
    )]))
}

