use crate::arc::{
    clamp_chars, clean_user_prompt, push_turn_milestone, push_unique_tool, ConversationArc,
};
use crate::types::{
    DecodeDecision, IngestError, PlatformId, SourceDecoder, MAX_DSH_FRAME_BYTES, MAX_TEXT_BYTES,
};
use crate::webhooks::{build_ingest_event, decode_hook_payload, HookDecodeContext, IngestPayload};
use crate::zstd::{decompress_zstd_frame, scan_zstd_frame_end};
use serde_json::Value;
use sonori_contract::{IngestEvent, SpeakerIdentity};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Default)]
pub(crate) struct DshFileState {
    pub(crate) baseline_offset: usize,
    pub(crate) offset: usize,
    pub(crate) file_id: Option<(u64, u64)>,
    pub(crate) session_id: Option<String>,
    pub(crate) cwd: Option<String>,
    pub(crate) blocked_subagent: bool,
    pub(crate) inherited_seed: bool,
    pub(crate) initial_mission: Option<String>,
    pub(crate) completed_turns: usize,
    pub(crate) prior_milestones: VecDeque<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct DshActiveTurn {
    turn: i64,
    prompt: Option<String>,
    tools: Vec<String>,
    text: String,
    action_needed_prompt: Option<String>,
}

fn extract_dsh_message_text(data: &serde_json::Map<String, Value>) -> String {
    data.get("message")
        .and_then(Value::as_object)
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|b| {
                    let bobj = b.as_object()?;
                    if bobj.get("type").and_then(Value::as_str) == Some("text") {
                        bobj.get("text").and_then(Value::as_str)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
pub struct DshSessionFeed {
    pub since_ms: i64,
    pub local_scope: String,
    high_water: BTreeMap<String, i64>,
    pub(crate) active_turns: VecDeque<(String, DshActiveTurn)>,
    pub(crate) files: BTreeMap<String, DshFileState>,
}

impl DshSessionFeed {
    pub fn new(since_ms: i64, local_scope: impl Into<String>) -> Self {
        Self {
            since_ms,
            local_scope: local_scope.into(),
            high_water: BTreeMap::new(),
            active_turns: VecDeque::new(),
            files: BTreeMap::new(),
        }
    }

    pub fn record_baseline(&mut self, file_key: &str, baseline_offset: usize) -> Result<(), IngestError> {
        if self.files.len() >= 8192 && !self.files.contains_key(file_key) {
            return Err(IngestError::DshTooManySessions);
        }
        self.files.insert(
            file_key.to_string(),
            DshFileState {
                baseline_offset,
                ..Default::default()
            },
        );
        Ok(())
    }

    pub fn ingest_zstd_bytes(
        &mut self,
        file_key: &str,
        file_bytes: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if self.files.len() >= 8192 && !self.files.contains_key(file_key) {
            return Err(IngestError::DshTooManySessions);
        }
        let mut st = self.files.remove(file_key).unwrap_or_default();
        if file_bytes.len() < st.offset {
            if let Some(sid) = &st.session_id {
                self.active_turns.retain(|(id, _)| id != sid);
            }
            st = DshFileState {
                baseline_offset: file_bytes.len(),
                offset: 0,
                ..Default::default()
            };
        }
        let mut emitted = Vec::new();
        while st.offset < file_bytes.len() {
            let at = st.offset;
            let Some(end) = scan_zstd_frame_end(file_bytes, at)? else {
                break;
            };
            let crosses_baseline = end > st.baseline_offset;
            if at == 0 || st.inherited_seed || crosses_baseline {
                let decompressed = decompress_zstd_frame(&file_bytes[at..end])?;
                let text = String::from_utf8(decompressed)
                    .map_err(|_| IngestError::ZstdInvalidFrame("invalid_utf8"))?;
                let events = self.process_jsonl_text(&text, &mut st, crosses_baseline, received_at_secs)?;
                emitted.extend(events);
            }
            st.offset = end;
        }
        self.files.insert(file_key.to_string(), st);
        Ok(emitted)
    }

    pub fn ingest_raw_jsonl_bytes(
        &mut self,
        file_key: &str,
        file_bytes: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if self.files.len() >= 8192 && !self.files.contains_key(file_key) {
            return Err(IngestError::DshTooManySessions);
        }
        let mut st = self.files.remove(file_key).unwrap_or_default();
        if file_bytes.len() < st.offset {
            st = DshFileState {
                baseline_offset: file_bytes.len(),
                offset: 0,
                ..Default::default()
            };
        }
        let mut emitted = Vec::new();
        while st.offset < file_bytes.len() {
            let take = (file_bytes.len() - st.offset).min(MAX_DSH_FRAME_BYTES);
            let chunk = &file_bytes[st.offset..st.offset + take];
            let Some(last_nl) = chunk.iter().rposition(|&b| b == b'\n') else {
                if chunk.len() == MAX_DSH_FRAME_BYTES {
                    return Err(IngestError::DshLineTooLarge);
                }
                break;
            };
            let end = st.offset + last_nl + 1;
            let crosses_baseline = end > st.baseline_offset;
            let text = std::str::from_utf8(&chunk[..=last_nl])
                .map_err(|_| IngestError::InvalidJson)?;
            let events =
                self.process_jsonl_text(text, &mut st, crosses_baseline, received_at_secs)?;
            emitted.extend(events);
            st.offset = end;
        }
        self.files.insert(file_key.to_string(), st);
        Ok(emitted)
    }

    pub(crate) fn process_jsonl_text(
        &mut self,
        text: &str,
        st: &mut DshFileState,
        live: bool,
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        let mut emitted = Vec::new();
        let ctx = HookDecodeContext {
            local_scope: self.local_scope.clone(),
            ..Default::default()
        };
        for line in text.split('\n') {
            if line.trim().is_empty() {
                continue;
            }
            let val: Value = serde_json::from_str(line).map_err(|_| IngestError::InvalidJson)?;
            let obj = val.as_object().ok_or(IngestError::InvalidJson)?;
            let record_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
            if record_type == "session" {
                let version = obj.get("version").and_then(Value::as_i64);
                let sid = obj.get("id").and_then(Value::as_str);
                if version != Some(4) || sid.map(str::is_empty).unwrap_or(true) {
                    return Err(IngestError::DshUnsupportedVersion);
                }
                st.session_id = sid.map(ToString::to_string);
                st.cwd = obj.get("cwd").and_then(Value::as_str).map(ToString::to_string);
                st.inherited_seed = obj.get("isSeeded").and_then(Value::as_bool).unwrap_or(false);
                let is_subagent = obj.get("origin").and_then(Value::as_str) == Some("subagent")
                    || obj.get("delegationDepth").and_then(Value::as_i64).unwrap_or(0) > 0;
                st.blocked_subagent = is_subagent;
                continue;
            }
            if record_type == "session/end-seed" {
                st.inherited_seed = false;
                continue;
            }
            let Some(session_id) = st.session_id.clone() else {
                continue;
            };
            if st.inherited_seed || st.blocked_subagent || !live {
                continue;
            }
            let Some(time_ms) = obj.get("time").and_then(Value::as_i64) else {
                continue;
            };
            if time_ms < self.since_ms {
                continue;
            }
            let Some(data) = obj.get("data").and_then(Value::as_object) else {
                continue;
            };
            let occurred_secs = Some(time_ms.div_euclid(1000));
            let speaker_session = st
                .cwd
                .as_deref()
                .map(str::trim)
                .filter(|c| c.starts_with('/'))
                .map(|c| format!("project:{c}"))
                .unwrap_or_else(|| session_id.clone());
            let speaker = SpeakerIdentity {
                source: PlatformId::DeepSeekHarness.as_str().to_string(),
                session_id: speaker_session,
            };

            if record_type == "approval/asked" {
                let approval_id = data
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("approval");
                let label = data
                    .get("reason")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        data.get("toolName")
                            .and_then(Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                    })
                    .unwrap_or("操作授权");
                let native_id = format!("approval:{approval_id}");
                let payload = IngestPayload {
                    native_id,
                    is_opening: false,
                    body_text: format!("需要你确认：{label}"),
                    task_context: None,
                    occurred_at_secs: occurred_secs,
                };
                emitted.push(build_ingest_event(
                    PlatformId::DeepSeekHarness,
                    speaker,
                    &session_id,
                    payload,
                    received_at_secs,
                    &ctx,
                ));
                continue;
            }

            let Some(turn) = data.get("turn").and_then(Value::as_i64) else {
                continue;
            };

            if record_type == "turn/start" {
                let hw = self.high_water.get(&session_id).copied().unwrap_or(-1);
                let already_active = self
                    .active_turns
                    .iter()
                    .any(|(id, a)| id == &session_id && a.turn == turn);
                if turn <= hw || already_active {
                    continue;
                }
                self.active_turns.retain(|(id, _)| id != &session_id);
                if self.active_turns.len() >= 32 {
                    self.active_turns.pop_front();
                }
                self.active_turns.push_back((
                    session_id.clone(),
                    DshActiveTurn {
                        turn,
                        prompt: None,
                        tools: Vec::new(),
                        text: String::new(),
                        action_needed_prompt: None,
                    },
                ));
                continue;
            }

            let Some(pos) = self
                .active_turns
                .iter()
                .position(|(id, a)| id == &session_id && a.turn == turn)
            else {
                continue;
            };

            if record_type == "user/message" {
                let user_text = extract_dsh_message_text(data);
                if let Some(cleaned) = clean_user_prompt(&user_text).map(|s| clamp_chars(&s, 220)) {
                    if st.initial_mission.is_none() {
                        st.initial_mission = Some(cleaned.clone());
                    }
                    self.active_turns[pos].1.prompt = Some(cleaned);
                }
                continue;
            }

            if record_type == "tool/call" {
                if let Some(call_obj) = data.get("call").and_then(Value::as_object) {
                    if let Some(name) = call_obj
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        push_unique_tool(&mut self.active_turns[pos].1.tools, name);
                        if name == "ask_user_question" || name.ends_with(":ask_user_question") {
                            if let Some(q) = call_obj
                                .get("input")
                                .or_else(|| call_obj.get("arguments"))
                                .and_then(Value::as_object)
                                .and_then(|inp| {
                                    inp.get("question")
                                        .and_then(Value::as_str)
                                        .or_else(|| {
                                            inp.get("questions")
                                                .and_then(Value::as_array)
                                                .and_then(|qs| qs.first())
                                                .and_then(|q0| q0.get("question"))
                                                .and_then(Value::as_str)
                                        })
                                })
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            {
                                let ask_text = format!("需要你确认：{q}");
                                self.active_turns[pos].1.text = ask_text.clone();
                                self.active_turns[pos].1.action_needed_prompt = Some(ask_text);
                            }
                        }
                    }
                }
                continue;
            }

            if record_type == "assistant/message" {
                let interrupted = data
                    .get("interrupted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let joined = extract_dsh_message_text(data);
                self.active_turns[pos].1.text =
                    if interrupted || joined.len() > MAX_TEXT_BYTES {
                        String::new()
                    } else {
                        joined
                    };
                continue;
            }

            if record_type == "turn/end" {
                let (_, finished) = self.active_turns.remove(pos).expect("active turn exists");
                self.high_water.insert(session_id.clone(), turn);
                if self.high_water.len() > 8192 {
                    return Err(IngestError::DshTooManySessions);
                }
                let completed = data
                    .get("reason")
                    .and_then(Value::as_object)
                    .and_then(|r| r.get("kind"))
                    .and_then(Value::as_str)
                    == Some("completed");
                if completed {
                    let arc = ConversationArc {
                        workspace_cwd: st.cwd.clone(),
                        total_turns: st.completed_turns + 1,
                        initial_mission: st.initial_mission.clone(),
                        prior_milestones: st.prior_milestones.clone(),
                        current_step_index: Some(turn),
                        current_prompt: finished.prompt.clone(),
                        current_tools: finished.tools.clone(),
                        final_reply: Some(finished.text.clone()),
                        action_needed_prompt: finished.action_needed_prompt.clone(),
                    };
                    let task_context = arc.format_task_context();
                    st.completed_turns += 1;
                    push_turn_milestone(
                        &mut st.prior_milestones,
                        st.completed_turns,
                        (!finished.text.trim().is_empty()).then_some(finished.text.as_str()),
                        finished.prompt.as_deref(),
                    );
                    if !finished.text.trim().is_empty() {
                        let native_id = format!("hook:turn:{turn}");
                        let payload = IngestPayload {
                            native_id,
                            is_opening: false,
                            body_text: finished.text,
                            task_context,
                            occurred_at_secs: occurred_secs,
                        };
                        emitted.push(build_ingest_event(
                            PlatformId::DeepSeekHarness,
                            speaker,
                            &session_id,
                            payload,
                            received_at_secs,
                            &ctx,
                        ));
                    }
                }
            }
        }
        Ok(emitted)
    }
}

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

pub(crate) struct DshTranscriptTurnDigest {
    pub cwd: Option<String>,
    pub turn_id: Option<String>,
    pub body_text: Option<String>,
    pub task_context: Option<String>,
}

pub(crate) fn extract_dsh_transcript_turn_digest(
    file_bytes: &[u8],
    received_at_secs: i64,
    local_scope: &str,
) -> Option<DshTranscriptTurnDigest> {
    let mut feed = DshSessionFeed::new(0, local_scope.to_string());
    let is_zstd = file_bytes.len() >= 4
        && u32::from_le_bytes([file_bytes[0], file_bytes[1], file_bytes[2], file_bytes[3]])
            == 0xFD2F_B528;
    let events = if is_zstd {
        feed.ingest_zstd_bytes("stop-transcript", file_bytes, received_at_secs)
            .ok()?
    } else {
        feed.ingest_raw_jsonl_bytes("stop-transcript", file_bytes, received_at_secs)
            .ok()?
    };
    let st = feed.files.get("stop-transcript");
    let cwd = st.and_then(|s| s.cwd.clone());
    if let Some(last_ev) = events.last() {
        let turn_id = feed
            .high_water
            .values()
            .next()
            .map(|t| t.to_string());
        return Some(DshTranscriptTurnDigest {
            cwd,
            turn_id,
            body_text: Some(last_ev.body_text.clone()),
            task_context: last_ev.task_context.clone(),
        });
    }
    if let Some((_, active)) = feed.active_turns.back() {
        let arc = ConversationArc {
            workspace_cwd: cwd.clone(),
            total_turns: st.map(|s| s.completed_turns).unwrap_or(0) + 1,
            initial_mission: st.and_then(|s| s.initial_mission.clone()),
            prior_milestones: st.map(|s| s.prior_milestones.clone()).unwrap_or_default(),
            current_step_index: Some(active.turn),
            current_prompt: active.prompt.clone(),
            current_tools: active.tools.clone(),
            final_reply: None,
            action_needed_prompt: active.action_needed_prompt.clone(),
        };
        let task_context = arc.format_task_context();
        let body_text = if active.text.trim().is_empty() {
            None
        } else {
            Some(active.text.clone())
        };
        return Some(DshTranscriptTurnDigest {
            cwd,
            turn_id: Some(active.turn.to_string()),
            body_text,
            task_context,
        });
    }
    None
}
