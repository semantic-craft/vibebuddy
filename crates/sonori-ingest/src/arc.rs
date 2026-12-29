use crate::types::{has_symlink_component, MAX_SESSION_ID_BYTES};
use crate::event::HookDecodeContext;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{self, BufRead, BufReader, Cursor};
use std::path::{Path, PathBuf};

pub const MAX_RECORD_LINE_BYTES: usize = 256 * 1024;
const MAX_FULL_RECORD_LINE_BYTES: usize = 1024 * 1024;
const STREAM_BUF_CAPACITY: usize = 64 * 1024;
const MAX_MISSION_CHARS: usize = 220;
const MAX_MILESTONE_CHARS: usize = 90;
const MAX_MILESTONES: usize = 3;
const MAX_TURN_TOOLS: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConversationArc {
    pub workspace_cwd: Option<String>,
    pub total_turns: usize,
    pub initial_mission: Option<String>,
    pub prior_milestones: VecDeque<String>,
    pub current_step_index: Option<i64>,
    pub current_prompt: Option<String>,
    pub current_tools: Vec<String>,
    pub final_reply: Option<String>,
    pub action_needed_prompt: Option<String>,
}

fn format_turn_task_context(prompt: Option<&str>, tools: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(p) = prompt.map(str::trim).filter(|s| !s.is_empty()) {
        let single_line = p.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        let bounded: String = single_line.chars().take(180).collect();
        parts.push(format!("本轮指令={bounded}"));
    }
    if !tools.is_empty() {
        let mut unique = Vec::new();
        for t in tools {
            let trimmed = t.trim();
            if !trimmed.is_empty() && !unique.iter().any(|u: &String| u == trimmed) {
                unique.push(trimmed.to_string());
                if unique.len() >= 8 {
                    break;
                }
            }
        }
        if !unique.is_empty() {
            parts.push(format!("执行动作={}", unique.join(",")));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" | "))
    }
}

fn non_empty(opt: Option<&str>) -> Option<&str> {
    opt.map(str::trim).filter(|s| !s.is_empty())
}

impl ConversationArc {
    pub fn format_task_context(&self) -> Option<String> {
        if self.total_turns <= 1 && self.prior_milestones.is_empty() && self.action_needed_prompt.is_none() {
            return format_turn_task_context(self.current_prompt.as_deref(), &self.current_tools);
        }
        let mut parts = vec![format!("会话轮次=第{}轮", self.total_turns.max(1))];
        if let Some(m) = non_empty(self.initial_mission.as_deref()) { parts.push(format!("立项初衷={m}")); }
        let ms: Vec<&str> = self.prior_milestones.iter().filter_map(|s| non_empty(Some(s))).collect();
        if !ms.is_empty() { parts.push(format!("已完成脉络={}", ms.join("；"))); }
        if let Some(p) = non_empty(self.current_prompt.as_deref()) { parts.push(format!("本轮指令={p}")); }
        if !self.current_tools.is_empty() { parts.push(format!("执行动作={}", self.current_tools.join(","))); }
        if let Some(a) = non_empty(self.action_needed_prompt.as_deref()) { parts.push(format!("待确认事项={a}")); }
        Some(parts.join(" | "))
    }

    fn advance_turn(&mut self, prev_reply: Option<&str>, prompt: Option<String>, step_index: Option<i64>) {
        if self.total_turns >= 1 {
            push_turn_milestone(&mut self.prior_milestones, self.total_turns, prev_reply, self.current_prompt.as_deref());
        }
        self.total_turns += 1;
        if self.initial_mission.is_none() && prompt.is_some() {
            self.initial_mission = prompt.clone();
        }
        self.current_step_index = step_index;
        self.current_prompt = prompt;
        self.current_tools.clear();
        self.final_reply = None;
        self.action_needed_prompt = None;
    }
}

pub(crate) fn clamp_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

pub(crate) fn push_unique_tool(tools: &mut Vec<String>, raw_name: &str) {
    let name = raw_name.trim();
    if !name.is_empty() && tools.len() < MAX_TURN_TOOLS && !tools.iter().any(|t| t == name) {
        tools.push(name.to_string());
    }
}

fn first_meaningful_sentence(raw: &str) -> Option<String> {
    let mut in_fence = false;
    for line in raw.lines().map(str::trim) {
        if line.starts_with("```") { in_fence = !in_fence; continue; }
        if in_fence || line.is_empty() { continue; }
        let stripped = line.trim_start_matches(['#', '-', '*', '>', ' ']).replace("**", "").replace('`', "");
        let collapsed = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() { continue; }
        let end_byte = collapsed
            .char_indices()
            .find_map(|(idx, ch)| match ch {
                '。' | '！' | '？' | '!' | '?' => Some(idx),
                '.' => {
                    let after = &collapsed[idx + 1..];
                    (after.is_empty() || after.starts_with(char::is_whitespace)).then_some(idx)
                }
                _ => None,
            })
            .unwrap_or(collapsed.len());
        if let Some(s) = non_empty(Some(&collapsed[..end_byte])) {
            return Some(s.to_string());
        }
    }
    None
}

pub(crate) fn push_turn_milestone(milestones: &mut VecDeque<String>, turn_num: usize, reply_text: Option<&str>, prompt_text: Option<&str>) {
    let Some(summary) = reply_text.and_then(first_meaningful_sentence).or_else(|| prompt_text.and_then(first_meaningful_sentence)) else { return };
    if milestones.len() >= MAX_MILESTONES { milestones.pop_front(); }
    milestones.push_back(clamp_chars(&format!("第{turn_num}轮:{summary}"), MAX_MILESTONE_CHARS));
}

pub fn read_bounded_jsonl_line<R: BufRead>(reader: &mut R, buf: &mut Vec<u8>, max_bytes: usize) -> io::Result<Option<bool>> {
    buf.clear();
    let (mut saw_any, mut oversized) = (false, false);
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return if saw_any { Ok(Some(oversized)) } else { Ok(None) };
        }
        saw_any = true;
        let (slice, consume_len, done) = match available.iter().position(|&b| b == b'\n') {
            Some(nl) => (&available[..if nl > 0 && available[nl - 1] == b'\r' { nl - 1 } else { nl }], nl + 1, true),
            None => (available, available.len(), false),
        };
        if !oversized {
            if buf.len() + slice.len() <= max_bytes {
                buf.extend_from_slice(slice);
            } else {
                buf.extend_from_slice(&slice[..max_bytes.saturating_sub(buf.len())]);
                oversized = true;
            }
        }
        reader.consume(consume_len);
        if done { break; }
    }
    if !oversized && buf.last() == Some(&b'\r') { buf.pop(); }
    Ok(Some(oversized))
}

pub fn extract_workspace_from_user_info(raw: &str) -> Option<String> {
    let start = raw.find("<user_information>")? + "<user_information>".len();
    let block = &raw[start..start + raw[start..].find("</user_information>")?];
    let (mut first_ws, mut in_ws) = (None, false);
    for line in block.lines().map(str::trim) {
        if let Some(p) = line.strip_prefix("Command Working Directory:").map(str::trim) {
            if p.starts_with('/') && p.len() <= MAX_SESSION_ID_BYTES { return Some(p.to_string()); }
        } else if line == "Active Workspaces:" {
            in_ws = true;
        } else if in_ws {
            if let Some(p) = line.strip_prefix('-').map(str::trim) {
                if p.starts_with('/') && p.len() <= MAX_SESSION_ID_BYTES && first_ws.is_none() {
                    first_ws = Some(p.to_string());
                }
            } else if !line.is_empty() {
                in_ws = false;
            }
        }
    }
    first_ws
}

fn strip_tag_blocks(mut out: String, open: &str, close: &str) -> String {
    while let Some(start) = out.find(open) {
        let after = start + open.len();
        let Some(rel_end) = out[after..].find(close) else { break };
        out.replace_range(start..after + rel_end + close.len(), " ");
    }
    out
}

pub fn clean_user_prompt(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || ((t.starts_with("<environment_context") || t.starts_with("<permissions instructions")) && !t.contains("## My request")) {
        return None;
    }
    let mut cleaned = raw.to_string();
    for (open, close) in [
        ("<user_information>", "</user_information>"), ("<ADDITIONAL_METADATA>", "</ADDITIONAL_METADATA>"),
        ("<USER_SETTINGS_CHANGE>", "</USER_SETTINGS_CHANGE>"), ("<SYSTEM_MESSAGE>", "</SYSTEM_MESSAGE>"),
        ("<CONTEXT_SUMMARY>", "</CONTEXT_SUMMARY>"), ("<environment_context>", "</environment_context>"),
        ("<permissions instructions>", "</permissions instructions>"), ("<INSTRUCTIONS>", "</INSTRUCTIONS>"),
    ] {
        cleaned = strip_tag_blocks(cleaned, open, close);
    }
    if let Some(s) = cleaned.find("<USER_REQUEST>") {
        let inner = &cleaned[s + "<USER_REQUEST>".len()..];
        if let Some(e) = inner.find("</USER_REQUEST>") { cleaned = inner[..e].to_string(); }
    }
    for marker in ["## My request for Codex:", "## My request:"] {
        if let Some(idx) = cleaned.rfind(marker) {
            cleaned = cleaned[idx + marker.len()..].to_string();
            break;
        }
    }
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    (!collapsed.is_empty() && !collapsed.starts_with("# AGENTS.md instructions for ")).then_some(collapsed)
}

pub(crate) fn is_path_symlink_in_context(path: &Path, ctx: &HookDecodeContext) -> bool {
    if ctx.symlink_paths.contains(path) { return true; }
    let mut cur = PathBuf::new();
    for comp in path.components() {
        cur.push(comp.as_os_str());
        if ctx.symlink_paths.contains(&cur) { return true; }
    }
    (path.exists() || fs::symlink_metadata(path).is_ok()) && has_symlink_component(&ctx.home_dir, path)
}

fn for_each_jsonl_object_bounded(
    path: &Path,
    ctx: &HookDecodeContext,
    max_line_bytes: usize,
    mut on_obj: impl FnMut(&Map<String, Value>),
) -> bool {
    if is_path_symlink_in_context(path, ctx) { return false; }
    let mut reader: Box<dyn BufRead + '_> = if let Some(mem) = ctx.in_memory_transcripts.get(path) {
        Box::new(Cursor::new(mem.as_slice()))
    } else {
        let Ok(meta) = fs::symlink_metadata(path) else { return false };
        if !meta.file_type().is_file() || meta.file_type().is_symlink() { return false; }
        let Ok(file) = fs::File::open(path) else { return false };
        Box::new(BufReader::with_capacity(STREAM_BUF_CAPACITY, file))
    };
    let mut line_buf = Vec::with_capacity(8 * 1024);
    while let Ok(Some(oversized)) = read_bounded_jsonl_line(&mut reader, &mut line_buf, max_line_bytes) {
        if !oversized && !line_buf.is_empty() {
            if let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(&line_buf) {
                on_obj(&obj);
            }
        }
    }
    true
}

fn for_each_jsonl_object(path: &Path, ctx: &HookDecodeContext, on_obj: impl FnMut(&Map<String, Value>)) -> bool {
    for_each_jsonl_object_bounded(path, ctx, MAX_RECORD_LINE_BYTES, on_obj)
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

pub fn scan_antigravity_transcript(compact_path: &Path, full_path: &Path, ctx: &HookDecodeContext) -> Option<ConversationArc> {
    let mut arc = ConversationArc::default();
    let mut turn_reply_segments: Vec<(Option<i64>, String, bool)> = Vec::new();
    let mut saw_non_planner_since_reply = false;

    let opened = for_each_jsonl_object(compact_path, ctx, |obj| {
        let Some(record_type) = obj.get("type").and_then(Value::as_str) else { return };
        if arc.workspace_cwd.is_none() && matches!(record_type, "USER_INPUT" | "SYSTEM") {
            if let Some(raw) = obj.get("content").and_then(Value::as_str) {
                arc.workspace_cwd = extract_workspace_from_user_info(raw);
            }
        }
        let source = obj.get("source").and_then(Value::as_str).unwrap_or("");
        if record_type == "USER_INPUT" && source == "USER_EXPLICIT" {
            let raw = obj.get("content").and_then(Value::as_str).unwrap_or("");
            let prev = (!turn_reply_segments.is_empty())
                .then(|| turn_reply_segments.iter().map(|(_, c, _)| c.as_str()).collect::<Vec<_>>().join("\n"));
            let cleaned = clean_user_prompt(raw).map(|s| clamp_chars(&s, MAX_MISSION_CHARS));
            arc.advance_turn(prev.as_deref(), cleaned, obj.get("step_index").and_then(Value::as_i64));
            turn_reply_segments.clear();
            saw_non_planner_since_reply = false;
        } else if arc.total_turns > 0 && record_type != "PLANNER_RESPONSE" {
            if !turn_reply_segments.is_empty() { saw_non_planner_since_reply = true; }
        } else if arc.total_turns > 0 {
            let trunc: Vec<&str> = obj.get("truncated_fields").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            let called_tools = obj.get("calledTools").and_then(Value::as_bool).unwrap_or(false)
                || trunc.contains(&"tool_calls")
                || obj.get("tool_calls").is_some_and(|tc| tc.as_array().is_some_and(|a| !a.is_empty()) || tc.as_str().is_some_and(|s| !s.is_empty()));
            if let Some(arr) = obj.get("tool_calls").and_then(Value::as_array) {
                for name in arr.iter().filter_map(|c| c.as_object()?.get("name").or_else(|| c.as_object()?.get("tool_name"))?.as_str()) {
                    push_unique_tool(&mut arc.current_tools, name);
                }
            }
            if let Some(ask) = extract_ask_question_from_tool_calls(obj.get("tool_calls")) {
                arc.action_needed_prompt = Some(ask);
            }
            if called_tools {
                turn_reply_segments.clear();
                saw_non_planner_since_reply = false;
            } else if let Some(c) = obj.get("content").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                if saw_non_planner_since_reply {
                    turn_reply_segments.clear();
                    saw_non_planner_since_reply = false;
                }
                turn_reply_segments.push((obj.get("step_index").and_then(Value::as_i64), c.to_string(), trunc.contains(&"content")));
            }
        }
    });
    if !opened || arc.total_turns == 0 { return None; }

    let truncated_steps: BTreeSet<i64> = turn_reply_segments.iter().filter(|(_, _, t)| *t).filter_map(|(s, _, _)| *s).collect();
    let mut full_by_step: BTreeMap<i64, String> = BTreeMap::new();
    if !truncated_steps.is_empty() || arc.workspace_cwd.is_none() {
        for_each_jsonl_object_bounded(full_path, ctx, MAX_FULL_RECORD_LINE_BYTES, |o| {
            if let (Some(s), Some(c)) = (o.get("step_index").and_then(Value::as_i64), o.get("content").and_then(Value::as_str)) {
                if truncated_steps.contains(&s) { full_by_step.insert(s, c.to_string()); }
            }
            if arc.workspace_cwd.is_none()
                && o.get("type").and_then(Value::as_str).is_some_and(|t| matches!(t, "USER_INPUT" | "SYSTEM"))
            {
                if let Some(c) = o.get("content").and_then(Value::as_str) {
                    arc.workspace_cwd = extract_workspace_from_user_info(c);
                }
            }
        });
    }
    let joined = turn_reply_segments
        .into_iter()
        .map(|(step, compact, _)| step.and_then(|s| full_by_step.get(&s).cloned()).unwrap_or(compact))
        .collect::<Vec<_>>()
        .join("\n");
    arc.final_reply = non_empty(Some(&joined)).map(ToString::to_string);
    Some(arc)
}

fn extract_codex_message_content(payload: &Map<String, Value>) -> Option<String> {
    if let Some(s) = payload
        .get("message")
        .or_else(|| payload.get("text"))
        .and_then(Value::as_str)
    {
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

pub fn scan_codex_rollout(path: &Path, ctx: &HookDecodeContext) -> Option<ConversationArc> {
    let mut arc = ConversationArc::default();
    let opened = for_each_jsonl_object(path, ctx, |obj| {
        if arc.workspace_cwd.is_none() {
            arc.workspace_cwd = obj
                .get("cwd")
                .or_else(|| obj.get("payload").and_then(|p| p.get("cwd")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| c.starts_with('/') && c.len() <= MAX_SESSION_ID_BYTES)
                .map(ToString::to_string);
        }
        let top_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = obj.get("payload").and_then(Value::as_object).unwrap_or(obj);
        let item_type = payload.get("type").and_then(Value::as_str).unwrap_or(top_type);
        let role = payload.get("role").and_then(Value::as_str).unwrap_or("");

        if item_type == "user_message" || (item_type == "message" && role == "user") {
            if let Some(cleaned) = extract_codex_message_content(payload).and_then(|s| clean_user_prompt(&s)) {
                let bounded = clamp_chars(&cleaned, MAX_MISSION_CHARS);
                let mirrored = arc.total_turns >= 1
                    && arc.current_tools.is_empty()
                    && arc.final_reply.is_none()
                    && arc.current_prompt.as_deref() == Some(bounded.as_str());
                if !mirrored {
                    let prev_reply = arc.final_reply.clone();
                    arc.advance_turn(prev_reply.as_deref(), Some(bounded), None);
                }
            }
        } else if matches!(item_type, "function_call" | "custom_tool_call" | "tool_call") {
            if let Some(n) = payload.get("name").or_else(|| payload.get("tool_name")).and_then(Value::as_str) {
                push_unique_tool(&mut arc.current_tools, n);
            }
        } else if item_type == "local_shell_call" {
            push_unique_tool(&mut arc.current_tools, "shell");
        } else if item_type == "agent_message" || (item_type == "message" && role == "assistant") {
            if let Some(text) = extract_codex_message_content(payload) {
                arc.final_reply = Some(text);
            }
        }
    });
    opened.then_some(arc)
}
