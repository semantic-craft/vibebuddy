use crate::types::{
    default_opening_line, parse_iso8601_secs, sha256_hex, DecodeDecision, IngestError, PlatformId,
    MAX_SESSION_ID_BYTES, MAX_TEXT_BYTES, MAX_TURN_ID_BYTES,
};
use crate::webhooks::{build_ingest_event, valid_non_empty_bounded, HookDecodeContext};
use serde_json::{Map, Value};
use sonori_contract::SpeakerIdentity;

pub(crate) fn is_native_grok_build_payload(obj: &Map<String, Value>) -> bool {
    obj.get("hookEventName").and_then(Value::as_str).is_some()
        && obj.get("sessionId").and_then(Value::as_str).is_some()
        && obj.get("workspaceRoot").and_then(Value::as_str).is_some()
}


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

pub(crate) fn decode_claude_or_codex_object(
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
    if event != "Stop" && event != "UserPromptSubmit" {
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

    let speaker = SpeakerIdentity {
        source: platform.as_str().to_string(),
        session_id: session.to_string(),
    };

    if event == "UserPromptSubmit" {
        let prompt = obj
            .get("prompt")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty());
        if prompt.map(|p| p.len()).unwrap_or(0) > MAX_TEXT_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let native = if platform == PlatformId::ClaudeCode {
            let prompt_id = obj.get("prompt_id").and_then(Value::as_str).unwrap_or("");
            Some(sha256_hex(
                format!("{prompt_id}\0{}", prompt.unwrap_or("")).as_bytes(),
            ))
        } else {
            obj.get("turn_id")
                .and_then(Value::as_str)
                .or_else(|| obj.get("completion_id").and_then(Value::as_str))
                .map(ToString::to_string)
        };
        let native = native
            .filter(|n| !n.is_empty() && n.len() <= MAX_TURN_ID_BYTES)
            .ok_or(IngestError::MissingCompletion)?;
        let native_id = format!("start:{native}");
        let body = default_opening_line(&native_id);
        return Ok(DecodeDecision::Emitted(vec![build_ingest_event(
            platform,
            speaker,
            session,
            native_id,
            true,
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
    let native = if platform == PlatformId::ClaudeCode {
        let prompt_id = obj.get("prompt_id").and_then(Value::as_str).unwrap_or("");
        Some(sha256_hex(format!("{prompt_id}\0{text}").as_bytes()))
    } else {
        obj.get("turn_id")
            .and_then(Value::as_str)
            .or_else(|| obj.get("completion_id").and_then(Value::as_str))
            .map(ToString::to_string)
    };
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

pub(crate) fn decode_grok_build_object(
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = obj
        .get("hookEventName")
        .and_then(Value::as_str)
        .or_else(|| obj.get("hook_event_name").and_then(Value::as_str))
        .unwrap_or("");
    let started = event == "user_prompt_submit" || event == "UserPromptSubmit";
    if !started && event != "stop" && event != "Stop" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    let has_subagent = obj
        .get("subagentType")
        .or_else(|| obj.get("subagent_type"))
        .map(|v| !v.is_null() && v.as_str().map(|s| !s.is_empty()).unwrap_or(true))
        .unwrap_or(false)
        || obj
            .get("subagentId")
            .or_else(|| obj.get("subagent_id"))
            .map(|v| !v.is_null() && v.as_str().map(|s| !s.is_empty()).unwrap_or(true))
            .unwrap_or(false);
    if has_subagent {
        return Ok(DecodeDecision::Ignored("subagent"));
    }
    if !started {
        if let Some(reason) = obj.get("reason").and_then(Value::as_str) {
            if reason != "end_turn" {
                return Ok(DecodeDecision::Ignored("non_end_turn"));
            }
        }
    }
    let session = obj
        .get("sessionId")
        .and_then(Value::as_str)
        .or_else(|| obj.get("session_id").and_then(Value::as_str))
        .ok_or(IngestError::InvalidSchema("grok_session_id"))?;
    if session.is_empty() || session.len() > MAX_SESSION_ID_BYTES {
        return Err(IngestError::InvalidSchema("grok_session_bounds"));
    }
    let text = if started {
        ""
    } else {
        obj.get("lastAssistantMessage")
            .and_then(Value::as_str)
            .or_else(|| obj.get("last_assistant_message").and_then(Value::as_str))
            .unwrap_or("")
    };
    if !started && text.trim().is_empty() {
        return Ok(DecodeDecision::Ignored("empty_assistant_message"));
    }
    let prompt_len = obj.get("prompt").and_then(Value::as_str).map(str::len).unwrap_or(0);
    if text.len() > MAX_TEXT_BYTES || prompt_len > MAX_TEXT_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let timestamp = obj.get("timestamp").and_then(Value::as_str);
    let occurred_at = timestamp.and_then(parse_iso8601_secs);
    let prompt_id = obj
        .get("promptId")
        .and_then(Value::as_str)
        .or_else(|| obj.get("prompt_id").and_then(Value::as_str));
    let turn = prompt_id
        .or_else(|| if occurred_at.is_some() { timestamp } else { None })
        .filter(|t| !t.is_empty() && t.len() <= MAX_TURN_ID_BYTES)
        .ok_or(IngestError::MissingCompletion)?;
    let digest = sha256_hex(format!("{turn}\0{text}").as_bytes());
    let native_id = format!("{}:{digest}", if started { "start" } else { "hook" });
    let body = if started {
        default_opening_line(&native_id)
    } else {
        text.to_string()
    };
    let speaker = SpeakerIdentity {
        source: PlatformId::GrokBuild.as_str().to_string(),
        session_id: session.to_string(),
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::GrokBuild,
        speaker,
        session,
        native_id,
        started,
        body,
        occurred_at,
        received_at_secs,
        ctx,
    )]))
}

pub(crate) fn decode_zcode_object(
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = obj
        .get("hook_event_name")
        .and_then(Value::as_str)
        .or_else(|| obj.get("hookEventName").and_then(Value::as_str))
        .unwrap_or("");
    let started = event == "UserPromptSubmit";
    if !started && event != "Stop" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    if let Some(agent_name) = obj.get("agentName").and_then(Value::as_str) {
        if !agent_name.is_empty() && agent_name != "zcode-agent" {
            return Ok(DecodeDecision::Ignored("subagent"));
        }
    }
    if !started {
        let stop_active = obj
            .get("stop_hook_active")
            .and_then(Value::as_bool)
            .or_else(|| obj.get("stopHookActive").and_then(Value::as_bool))
            .unwrap_or(false);
        if stop_active {
            return Ok(DecodeDecision::Ignored("stop_hook_active"));
        }
    }
    let session = obj
        .get("session_id")
        .and_then(Value::as_str)
        .or_else(|| obj.get("sessionId").and_then(Value::as_str))
        .ok_or(IngestError::InvalidSchema("zcode_session_id"))?;
    if session.is_empty() || session.len() > MAX_SESSION_ID_BYTES {
        return Err(IngestError::InvalidSchema("zcode_session_bounds"));
    }
    let text = if started {
        ""
    } else {
        obj.get("last_assistant_message")
            .and_then(Value::as_str)
            .or_else(|| obj.get("responseText").and_then(Value::as_str))
            .or_else(|| obj.get("responsePreview").and_then(Value::as_str))
            .unwrap_or("")
    };
    if !started && text.trim().is_empty() {
        return Ok(DecodeDecision::Ignored("empty_assistant_message"));
    }
    let prompt_len = obj.get("prompt").and_then(Value::as_str).map(str::len).unwrap_or(0);
    if text.len() > MAX_TEXT_BYTES || prompt_len > MAX_TEXT_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let turn = obj
        .get("turn_id")
        .and_then(Value::as_str)
        .or_else(|| obj.get("turnId").and_then(Value::as_str))
        .filter(|t| !t.is_empty() && t.len() <= MAX_TURN_ID_BYTES)
        .ok_or(IngestError::MissingCompletion)?;
    let occurred_at = obj
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_iso8601_secs);
    let native_id = format!("{}:{turn}", if started { "start" } else { "hook" });
    let body = if started {
        default_opening_line(&native_id)
    } else {
        text.to_string()
    };
    let speaker = SpeakerIdentity {
        source: PlatformId::ZCode.as_str().to_string(),
        session_id: session.to_string(),
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::ZCode,
        speaker,
        session,
        native_id,
        started,
        body,
        occurred_at,
        received_at_secs,
        ctx,
    )]))
}

