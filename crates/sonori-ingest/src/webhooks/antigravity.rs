use crate::types::{
    has_symlink_component, sha256_hex, AntigravityRejection, DecodeDecision,
    IngestError, PlatformId, MAX_ANTIGRAVITY_TAIL_BYTES, MAX_SESSION_ID_BYTES, MAX_TEXT_BYTES,
};
use crate::webhooks::{build_ingest_event, format_turn_task_context, HookDecodeContext};
use serde_json::{Map, Value};
use sonori_contract::SpeakerIdentity;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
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

fn is_path_symlink_in_context(path: &Path, ctx: &HookDecodeContext) -> bool {
    if ctx.symlink_paths.contains(path) {
        return true;
    }
    let mut cur = PathBuf::new();
    for comp in path.components() {
        cur.push(comp.as_os_str());
        if ctx.symlink_paths.contains(&cur) {
            return true;
        }
    }
    if path.exists() || fs::symlink_metadata(path).is_ok() {
        if has_symlink_component(&ctx.home_dir, path) {
            return true;
        }
    }
    false
}

fn read_tail_bytes(path: &Path, ctx: &HookDecodeContext) -> Option<(Vec<u8>, bool)> {
    if is_path_symlink_in_context(path, ctx) {
        return None;
    }
    if let Some(mem) = ctx.in_memory_transcripts.get(path) {
        if mem.len() > MAX_ANTIGRAVITY_TAIL_BYTES {
            let offset = mem.len() - MAX_ANTIGRAVITY_TAIL_BYTES;
            return Some((mem[offset..].to_vec(), true));
        }
        return Some((mem.clone(), false));
    }
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let len = meta.len() as usize;
    let partial = len > MAX_ANTIGRAVITY_TAIL_BYTES;
    let offset = if partial {
        len - MAX_ANTIGRAVITY_TAIL_BYTES
    } else {
        0
    };
    file.seek(SeekFrom::Start(offset as u64)).ok()?;
    let mut buf = Vec::with_capacity(len - offset);
    file.read_to_end(&mut buf).ok()?;
    Some((buf, partial))
}

#[derive(Debug, Clone)]
struct AgyRecord {
    record_type: String,
    source: String,
    content: Option<String>,
    step_index: Option<i64>,
    truncated_content: bool,
    called_tools: bool,
    tool_names: Vec<String>,
    action_needed_prompt: Option<String>,
}

fn extract_tool_names_from_tool_calls(tool_calls: Option<&Value>) -> Vec<String> {
    let Some(arr) = tool_calls.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|call| {
            call.as_object()
                .and_then(|o| o.get("name").or_else(|| o.get("tool_name")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
        })
        .collect()
}

fn extract_ask_question_from_tool_calls(tool_calls: Option<&Value>) -> Option<String> {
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

fn parse_agy_records(data: &[u8], partial_first_line: bool) -> Vec<AgyRecord> {
    let mut lines: Vec<&[u8]> = data
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .collect();
    if partial_first_line && !lines.is_empty() {
        lines.remove(0);
    }
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let Ok(val) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        let Some(record_type) = obj.get("type").and_then(Value::as_str) else {
            continue;
        };
        let source = obj
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let content = obj
            .get("content")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let step_index = obj.get("step_index").and_then(Value::as_i64);
        let truncated_fields: Vec<&str> = obj
            .get("truncated_fields")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let truncated_content = truncated_fields.contains(&"content");
        let has_tool_calls = obj
            .get("calledTools")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || truncated_fields.contains(&"tool_calls")
            || obj
                .get("tool_calls")
                .map(|tc| {
                    tc.as_array().map(|a| !a.is_empty()).unwrap_or(false)
                        || tc.as_str().map(|s| !s.is_empty()).unwrap_or(false)
                })
                .unwrap_or(false);
        let tool_names = extract_tool_names_from_tool_calls(obj.get("tool_calls"));
        let action_needed_prompt = extract_ask_question_from_tool_calls(obj.get("tool_calls"));
        out.push(AgyRecord {
            record_type: record_type.to_string(),
            source,
            content,
            step_index,
            truncated_content,
            called_tools: has_tool_calls,
            tool_names,
            action_needed_prompt,
        });
    }
    out
}

fn strip_user_request_tags(raw: Option<&str>) -> Option<String> {
    let mut text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(inner) = text
        .strip_prefix("<USER_REQUEST>")
        .and_then(|s| s.strip_suffix("</USER_REQUEST>"))
    {
        text = inner.trim();
    }
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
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
    let Some((compact_bytes, partial_compact)) = read_tail_bytes(&compact_path, ctx) else {
        return Ok(DecodeDecision::Ignored("missing_or_symlink_transcript"));
    };
    let records = parse_agy_records(&compact_bytes, partial_compact);
    let Some(start_idx) = records
        .iter()
        .rposition(|r| r.record_type == "USER_INPUT" && r.source == "USER_EXPLICIT")
    else {
        return Ok(DecodeDecision::Ignored("no_user_input"));
    };
    let prompt = strip_user_request_tags(records[start_idx].content.as_deref());
    let step = records[start_idx].step_index;
    let turn_key = match (step, prompt.as_deref()) {
        (Some(s), Some(p)) => format!("{s}\0{p}"),
        (Some(s), None) => format!("{s}\0"),
        (None, Some(p)) => p.to_string(),
        (None, None) => String::new(),
    };

    let cwd_project = obj
        .get("cwd")
        .or_else(|| obj.get("workspace"))
        .or_else(|| obj.get("workspacePath"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|c| c.starts_with('/') && c.len() <= MAX_SESSION_ID_BYTES);
    let speaker_session = match cwd_project {
        Some(cwd) => format!("project:{cwd}"),
        None => conversation_id.to_string(),
    };
    let speaker = SpeakerIdentity {
        source: PlatformId::Antigravity.as_str().to_string(),
        session_id: speaker_session,
    };

    let turn_tools: Vec<String> = records[start_idx + 1..]
        .iter()
        .flat_map(|r| r.tool_names.iter().cloned())
        .collect();
    let task_context = format_turn_task_context(prompt.as_deref(), &turn_tools);

    let mut reply_records: Vec<&AgyRecord> = Vec::new();
    for rec in records[start_idx + 1..].iter().rev() {
        if rec.record_type != "PLANNER_RESPONSE" {
            if reply_records.is_empty() {
                continue;
            } else {
                break;
            }
        }
        if rec.called_tools {
            break;
        }
        if let Some(c) = &rec.content {
            if !c.trim().is_empty() {
                reply_records.insert(0, rec);
            }
        }
    }

    let truncated_steps: BTreeSet<i64> = reply_records
        .iter()
        .filter(|r| r.truncated_content)
        .filter_map(|r| r.step_index)
        .collect();

    let mut full_by_step: BTreeMap<i64, String> = BTreeMap::new();
    if !truncated_steps.is_empty() {
        if let Some((full_bytes, partial_full)) = read_tail_bytes(&full_path, ctx) {
            for rec in parse_agy_records(&full_bytes, partial_full) {
                if let (Some(s), Some(c)) = (rec.step_index, rec.content) {
                    if truncated_steps.contains(&s) {
                        full_by_step.insert(s, c);
                    }
                }
            }
        }
    }

    let mut joined = reply_records
        .iter()
        .map(|rec| {
            rec.step_index
                .and_then(|s| full_by_step.get(&s))
                .cloned()
                .or_else(|| rec.content.clone())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();

    if joined.is_empty() || event == "ActionRequired" {
        if let Some(waiting_text) = extract_waiting_step_prompt(obj).or_else(|| {
            records[start_idx + 1..]
                .iter()
                .rev()
                .find_map(|r| r.action_needed_prompt.clone())
        }) {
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
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::Antigravity,
        speaker,
        conversation_id,
        native_id,
        false,
        joined,
        task_context,
        None,
        received_at_secs,
        ctx,
    )]))
}
