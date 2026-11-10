use crate::dsh::extract_dsh_transcript_turn_digest;
use crate::types::{
    has_symlink_component, parse_iso8601_secs, DecodeDecision, IngestError, PlatformId,
    MAX_DSH_FRAME_BYTES, MAX_SESSION_ID_BYTES, MAX_TEXT_BYTES, MAX_TURN_ID_BYTES,
};
use crate::webhooks::{
    build_ingest_event, format_turn_task_context, valid_non_empty_bounded, HookDecodeContext,
};
use serde_json::{Map, Value};
use sonori_contract::SpeakerIdentity;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

const MAX_CODEX_ROLLOUT_TAIL_BYTES: usize = 256 * 1024;

fn validate_platform_transcript_path(
    raw_path: &str,
    platform: PlatformId,
    ctx: &HookDecodeContext,
) -> Option<PathBuf> {
    if !raw_path.starts_with('/') {
        return None;
    }
    let path = Path::new(raw_path);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir | Component::CurDir) {
            return None;
        }
    }
    let root_subdir = match platform {
        PlatformId::Codex => ".codex",
        PlatformId::DeepSeekHarness => ".dsh",
        _ => return None,
    };
    let expected_root = ctx.home_dir.join(root_subdir);
    let under_root = path.starts_with(&expected_root)
        || ctx
            .home_dir
            .canonicalize()
            .ok()
            .map(|c| path.starts_with(c.join(root_subdir)))
            .unwrap_or(false);
    if !under_root {
        return None;
    }
    if ctx.symlink_paths.contains(path) {
        return None;
    }
    let mut cur = PathBuf::new();
    for comp in path.components() {
        cur.push(comp.as_os_str());
        if ctx.symlink_paths.contains(&cur) {
            return None;
        }
    }
    if (path.exists() || fs::symlink_metadata(path).is_ok())
        && has_symlink_component(&ctx.home_dir, path)
    {
        return None;
    }
    Some(path.to_path_buf())
}

fn read_bounded_transcript_bytes(
    path: &Path,
    max_bytes: usize,
    tail_only: bool,
    ctx: &HookDecodeContext,
) -> Option<(Vec<u8>, bool)> {
    if let Some(mem) = ctx.in_memory_transcripts.get(path) {
        if mem.len() > max_bytes {
            if tail_only {
                let offset = mem.len() - max_bytes;
                return Some((mem[offset..].to_vec(), true));
            }
            return None;
        }
        return Some((mem.clone(), false));
    }
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return None;
    }
    let len = meta.len() as usize;
    if !tail_only && len > max_bytes {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let partial = tail_only && len > max_bytes;
    let offset = if partial { len - max_bytes } else { 0 };
    file.seek(SeekFrom::Start(offset as u64)).ok()?;
    let mut buf = Vec::with_capacity(len - offset);
    file.read_to_end(&mut buf).ok()?;
    Some((buf, partial))
}

struct CodexRolloutDigest {
    cwd: Option<String>,
    body_text: Option<String>,
    task_context: Option<String>,
}

fn extract_codex_message_content(payload: &Map<String, Value>) -> Option<String> {
    if let Some(s) = payload.get("message").or_else(|| payload.get("text")).and_then(Value::as_str) {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let arr = payload.get("content").and_then(Value::as_array)?;
    let joined = arr
        .iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let t = obj.get("type").and_then(Value::as_str).unwrap_or("");
            if matches!(t, "input_text" | "output_text" | "text") {
                obj.get("text").and_then(Value::as_str)
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if joined.trim().is_empty() {
        None
    } else {
        Some(joined.trim().to_string())
    }
}

fn parse_codex_rollout_tail(data: &[u8], partial_first_line: bool) -> CodexRolloutDigest {
    let mut lines: Vec<&[u8]> = data
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .collect();
    if partial_first_line && !lines.is_empty() {
        lines.remove(0);
    }
    let mut cwd: Option<String> = None;
    let mut last_prompt: Option<String> = None;
    let mut tools_since_prompt: Vec<String> = Vec::new();
    let mut last_assistant: Option<String> = None;

    for line in lines {
        let Ok(val) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        if cwd.is_none() {
            cwd = obj
                .get("cwd")
                .or_else(|| obj.get("payload").and_then(|p| p.get("cwd")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| c.starts_with('/'))
                .map(ToString::to_string);
        }
        let top_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = obj
            .get("payload")
            .and_then(Value::as_object)
            .unwrap_or(obj);
        let item_type = payload.get("type").and_then(Value::as_str).unwrap_or(top_type);
        let role = payload.get("role").and_then(Value::as_str).unwrap_or("");

        if item_type == "user_message" || (item_type == "message" && role == "user") {
            if let Some(text) = extract_codex_message_content(payload) {
                last_prompt = Some(text);
                tools_since_prompt.clear();
                last_assistant = None;
            }
            continue;
        }
        if matches!(item_type, "function_call" | "custom_tool_call" | "tool_call") {
            if let Some(name) = payload
                .get("name")
                .or_else(|| payload.get("tool_name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                tools_since_prompt.push(name.to_string());
            }
            continue;
        }
        if item_type == "local_shell_call" {
            tools_since_prompt.push("shell".to_string());
            continue;
        }
        if item_type == "agent_message" || (item_type == "message" && role == "assistant") {
            if let Some(text) = extract_codex_message_content(payload) {
                last_assistant = Some(text);
            }
        }
    }

    CodexRolloutDigest {
        cwd,
        body_text: last_assistant,
        task_context: format_turn_task_context(last_prompt.as_deref(), &tools_since_prompt),
    }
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
        None,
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

    let mut resolved_cwd = obj
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|c| c.starts_with('/') && c.len() <= MAX_SESSION_ID_BYTES)
        .map(ToString::to_string);

    if event == "PermissionRequest" {
        let speaker_session = match &resolved_cwd {
            Some(cwd) => format!("project:{cwd}"),
            None => session.to_string(),
        };
        let speaker = SpeakerIdentity {
            source: platform.as_str().to_string(),
            session_id: speaker_session,
        };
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
            None,
            occurred_at,
            received_at_secs,
            ctx,
        )]));
    }

    let mut transcript_body: Option<String> = None;
    let mut transcript_turn_id: Option<String> = None;
    let mut task_context: Option<String> = None;

    if let Some(raw_tp) = obj
        .get("transcript_path")
        .or_else(|| obj.get("transcriptPath"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(valid_tp) = validate_platform_transcript_path(raw_tp, platform, ctx) {
            if platform == PlatformId::DeepSeekHarness {
                if let Some((bytes, _)) =
                    read_bounded_transcript_bytes(&valid_tp, MAX_DSH_FRAME_BYTES, false, ctx)
                {
                    if let Some(digest) = extract_dsh_transcript_turn_digest(
                        &bytes,
                        received_at_secs,
                        &ctx.local_scope,
                    ) {
                        if resolved_cwd.is_none() {
                            resolved_cwd = digest
                                .cwd
                                .filter(|c| c.starts_with('/') && c.len() <= MAX_SESSION_ID_BYTES);
                        }
                        transcript_turn_id = digest.turn_id;
                        transcript_body = digest.body_text;
                        task_context = digest.task_context;
                    }
                }
            } else if platform == PlatformId::Codex {
                if let Some((bytes, partial)) = read_bounded_transcript_bytes(
                    &valid_tp,
                    MAX_CODEX_ROLLOUT_TAIL_BYTES,
                    true,
                    ctx,
                ) {
                    let digest = parse_codex_rollout_tail(&bytes, partial);
                    if resolved_cwd.is_none() {
                        resolved_cwd = digest
                            .cwd
                            .filter(|c| c.starts_with('/') && c.len() <= MAX_SESSION_ID_BYTES);
                    }
                    transcript_body = digest.body_text;
                    task_context = digest.task_context;
                }
            }
        }
    }

    let speaker_session = match resolved_cwd {
        Some(cwd) => format!("project:{cwd}"),
        None => session.to_string(),
    };
    let speaker = SpeakerIdentity {
        source: platform.as_str().to_string(),
        session_id: speaker_session,
    };

    let inline_text = obj
        .get("last_assistant_message")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string);
    let Some(text) = inline_text.or(transcript_body) else {
        return Ok(DecodeDecision::Ignored("empty_assistant_message"));
    };
    if text.len() > MAX_TEXT_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let native = obj
        .get("turn_id")
        .and_then(Value::as_str)
        .or_else(|| obj.get("completion_id").and_then(Value::as_str))
        .map(ToString::to_string)
        .or(transcript_turn_id);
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
        text,
        task_context,
        occurred_at,
        received_at_secs,
        ctx,
    )]))
}

