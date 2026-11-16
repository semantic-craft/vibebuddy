use crate::arc::scan_antigravity_transcript;
use crate::types::{
    sha256_hex, AntigravityRejection, DecodeDecision, IngestError, PlatformId,
    MAX_SESSION_ID_BYTES, MAX_TEXT_BYTES,
};
use crate::webhooks::{build_ingest_event, HookDecodeContext, IngestPayload};
use serde_json::{Map, Value};
use sonori_contract::SpeakerIdentity;
use std::path::{Component, Path, PathBuf};

fn is_valid_antigravity_conversation_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b == b'-' || b.is_ascii_digit() || b.is_ascii_alphabetic())
}

fn antigravity_ended_with_reply(obj: &Map<String, Value>) -> bool {
    if let Some(err) = obj.get("error").and_then(Value::as_str) {
        if !err.is_empty() {
            return false;
        }
    }
    if let Some(reason) = obj.get("terminationReason").and_then(Value::as_str) {
        let upper = reason.to_ascii_uppercase();
        if upper.starts_with("MAX_")
            || upper.contains("CANCEL")
            || upper.contains("HALT")
            || upper.contains("ERROR")
        {
            return false;
        }
    }
    true
}

fn validate_antigravity_transcript_path(
    raw_path: &str,
    conversation_id: &str,
    ctx: &HookDecodeContext,
) -> Result<(PathBuf, PathBuf), AntigravityRejection> {
    if !raw_path.starts_with('/') {
        return Err(AntigravityRejection::TranscriptNotAbsolute);
    }
    let path = Path::new(raw_path);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir | Component::CurDir) {
            return Err(AntigravityRejection::TranscriptOutsideGemini);
        }
    }
    let gemini_dir = ctx.home_dir.join(".gemini");
    let rel = path
        .strip_prefix(&gemini_dir)
        .or_else(|_| {
            ctx.home_dir
                .canonicalize()
                .map_err(|_| AntigravityRejection::TranscriptOutsideGemini)
                .and_then(|canon| {
                    path.strip_prefix(canon.join(".gemini"))
                        .map_err(|_| AntigravityRejection::TranscriptOutsideGemini)
                })
        })
        .map_err(|_| AntigravityRejection::TranscriptOutsideGemini)?;
    let parts: Vec<&str> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect();
    if parts.is_empty() || !parts[0].starts_with("antigravity") {
        return Err(AntigravityRejection::TranscriptOutsideAntigravity);
    }
    if parts.len() < 6 {
        return Err(AntigravityRejection::TranscriptNotLog);
    }
    let tail = &parts[parts.len() - 5..];
    if tail[0] != "brain"
        || tail[2] != ".system_generated"
        || tail[3] != "logs"
        || (tail[4] != "transcript.jsonl" && tail[4] != "transcript_full.jsonl")
    {
        return Err(AntigravityRejection::TranscriptNotLog);
    }
    if tail[1] != conversation_id {
        return Err(AntigravityRejection::TranscriptOtherConversation);
    }
    let parent = path
        .parent()
        .ok_or(AntigravityRejection::TranscriptNotLog)?;
    let compact = parent.join("transcript.jsonl");
    let full = parent.join("transcript_full.jsonl");
    Ok((compact, full))
}

pub(crate) fn extract_ask_question_from_tool_calls(tool_calls: Option<&Value>) -> Option<String> {
    let arr = tool_calls?.as_array()?;
    for call in arr {
        let obj = call.as_object()?;
        let name = obj
            .get("name")
            .or_else(|| obj.get("tool_name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if name == "ask_question" || name.ends_with(":ask_question") {
            let args = obj.get("arguments").or_else(|| obj.get("args"));
            let parsed_args: Option<Value> = match args {
                Some(Value::Object(_)) => args.cloned(),
                Some(Value::String(s)) => serde_json::from_str(s).ok(),
                _ => None,
            };
            if let Some(q) = parsed_args
                .as_ref()
                .and_then(|a| a.get("questions"))
                .and_then(Value::as_array)
                .and_then(|qs| qs.first())
                .and_then(|q0| q0.get("question"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(format!("需要你确认：{q}"));
            }
            return Some("需要你确认问题。".to_string());
        }
    }
    None
}

fn extract_waiting_step_prompt(obj: &Map<String, Value>) -> Option<String> {
    let steps = obj.get("waitingSteps").and_then(Value::as_array)?;
    for item in steps {
        let step_obj = item
            .get("step")
            .and_then(Value::as_object)
            .or_else(|| item.as_object())?;
        if let Some(q) = step_obj
            .get("askQuestion")
            .and_then(|aq| aq.get("questions"))
            .and_then(Value::as_array)
            .and_then(|qs| qs.first())
            .and_then(|q0| q0.get("question"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(format!("需要你确认：{q}"));
        }
        if let Some(cmd) = step_obj
            .get("runCommand")
            .and_then(|rc| rc.get("commandLine").or_else(|| rc.get("proposedCommandLine")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(format!("请求终端命令授权：{cmd}"));
        }
        if let Some(url) = step_obj
            .get("openBrowserUrl")
            .and_then(|ob| ob.get("url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(format!("请求打开网页授权：{url}"));
        }
        if let Some(target) = step_obj
            .get("requestedInteraction")
            .and_then(|ri| ri.get("permission"))
            .and_then(|p| p.get("resource"))
            .and_then(|r| r.get("target"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(format!("请求资源权限：{target}"));
        }
    }
    if !steps.is_empty() {
        return Some("智能体正在等待你的输入确认。".to_string());
    }
    None
}

fn has_parent_conversation_id(obj: &Map<String, Value>) -> bool {
    let direct = obj
        .get("parentConversationId")
        .or_else(|| obj.get("parent_conversation_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some();
    let nested = obj
        .get("trajectoryMetadata")
        .and_then(Value::as_object)
        .and_then(|m| {
            m.get("parentConversationId")
                .or_else(|| m.get("parent_conversation_id"))
        })
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some();
    direct || nested
}

fn valid_workspace_path(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let path = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    (path.starts_with('/') && path.len() <= MAX_SESSION_ID_BYTES).then_some(path)
}

fn extract_antigravity_cwd(obj: &Map<String, Value>) -> Option<&str> {
    let containers = [
        Some(obj),
        obj.get("trajectoryMetadata").and_then(Value::as_object),
        obj.get("metadata").and_then(Value::as_object),
    ];
    for container in containers.into_iter().flatten() {
        for key in ["cwd", "workspace", "workspacePath"] {
            if let Some(path) = container
                .get(key)
                .and_then(Value::as_str)
                .and_then(valid_workspace_path)
            {
                return Some(path);
            }
        }
    }
    None
}

pub(crate) fn decode_antigravity_object(
    obj: &Map<String, Value>,
    event_query: &str,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = if !event_query.is_empty() {
        event_query
    } else {
        obj.get("event").and_then(Value::as_str).unwrap_or("")
    };
    if event != "Stop" && event != "ActionRequired" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    if has_parent_conversation_id(obj) {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    let conversation_id = obj
        .get("conversationId")
        .and_then(Value::as_str)
        .ok_or(IngestError::Antigravity(
            AntigravityRejection::ConversationMissing,
        ))?;
    if !is_valid_antigravity_conversation_id(conversation_id) {
        return Err(IngestError::Antigravity(
            AntigravityRejection::ConversationMalformed,
        ));
    }
    let transcript_path = obj
        .get("transcriptPath")
        .and_then(Value::as_str)
        .ok_or(IngestError::Antigravity(
            AntigravityRejection::TranscriptMissing,
        ))?;
    let (compact_path, full_path) =
        validate_antigravity_transcript_path(transcript_path, conversation_id, ctx)
            .map_err(IngestError::Antigravity)?;

    if event == "Stop" && !antigravity_ended_with_reply(obj) {
        return Ok(DecodeDecision::Ignored("terminated_without_reply"));
    }
    let Some(mut arc) = scan_antigravity_transcript(&compact_path, &full_path, ctx) else {
        return Ok(DecodeDecision::Ignored("no_user_input"));
    };

    let turn_key = match (arc.current_step_index, arc.current_prompt.as_deref()) {
        (Some(s), Some(p)) => format!("{s}\0{p}"),
        (Some(s), None) => format!("{s}\0"),
        (None, Some(p)) => p.to_string(),
        (None, None) => String::new(),
    };

    let cwd_project = extract_antigravity_cwd(obj).or(arc.workspace_cwd.as_deref());
    let speaker_session = match cwd_project {
        Some(cwd) => format!("project:{cwd}"),
        None => conversation_id.to_string(),
    };
    let speaker = SpeakerIdentity {
        source: PlatformId::Antigravity.as_str().to_string(),
        session_id: speaker_session,
    };

    let waiting_step_prompt = extract_waiting_step_prompt(obj);
    if arc.action_needed_prompt.is_none() {
        arc.action_needed_prompt = waiting_step_prompt.clone();
    }
    let task_context = arc.format_task_context();

    let mut joined = arc.final_reply.unwrap_or_default();
    if joined.is_empty() || event == "ActionRequired" {
        if let Some(waiting_text) = waiting_step_prompt.or(arc.action_needed_prompt) {
            joined = waiting_text;
        }
    }

    if joined.is_empty() || joined.len() > MAX_TEXT_BYTES {
        return Ok(DecodeDecision::Ignored("empty_or_oversized_reply"));
    }

    let native_id = format!(
        "hook:{}",
        sha256_hex(format!("{turn_key}\0{joined}").as_bytes())
    );
    let payload = IngestPayload {
        native_id,
        is_opening: false,
        body_text: joined,
        task_context,
        occurred_at_secs: None,
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::Antigravity,
        speaker,
        conversation_id,
        payload,
        received_at_secs,
        ctx,
    )]))
}
