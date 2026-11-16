use crate::types::{
    IngestError, PlatformId, SourceDecoder,
    MAX_HERDR_LINE_BYTES,
};
use crate::webhooks::{build_ingest_event, HookDecodeContext, IngestPayload};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sonori_contract::{IngestEvent, SpeakerIdentity};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HerdrPaneStatus {
    Idle,
    Working,
    Blocked,
    Done,
    Unknown,
}

impl HerdrPaneStatus {
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "idle" => Self::Idle,
            "working" => Self::Working,
            "blocked" => Self::Blocked,
            "done" => Self::Done,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone)]
struct HerdrPaneState {
    agent: String,
    project_key: String,
    terminal: String,
    status: HerdrPaneStatus,
    in_turn: bool,
}

#[derive(Debug, Clone, Default)]
pub struct HerdrFeed {
    pub local_scope: String,
    pub socket_path: Option<String>,
    panes: BTreeMap<String, HerdrPaneState>,
}

impl HerdrFeed {
    pub const NATIVE_HOOKED_AGENTS: [&'static str; 5] = [
        "codex",
        "agy",
        "antigravity",
        "dsh",
        "deepseek",
    ];

    pub fn new(local_scope: impl Into<String>) -> Self {
        Self::with_socket_path(local_scope, None)
    }

    pub fn with_socket_path(local_scope: impl Into<String>, socket_path: Option<String>) -> Self {
        Self {
            local_scope: local_scope.into(),
            socket_path,
            panes: BTreeMap::new(),
        }
    }

    pub fn active_pane_ids(&self) -> Vec<String> {
        self.panes.keys().cloned().collect()
    }

    pub fn contains_pane(&self, pane_id: &str) -> bool {
        self.panes.contains_key(pane_id)
    }

    pub fn remove_pane(&mut self, pane_id: &str) {
        self.panes.remove(pane_id);
    }

    pub fn speaks_for_agent(agent: Option<&str>) -> bool {
        let Some(raw) = agent else {
            return false;
        };
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        !Self::NATIVE_HOOKED_AGENTS.iter().any(|&nat| {
            lower == nat || lower.starts_with(&format!("{nat}-"))
        })
    }

    pub fn is_subagent_record(obj: &Map<String, Value>) -> bool {
        obj.get("subagent").and_then(Value::as_bool) == Some(true)
            || obj.get("is_subagent").and_then(Value::as_bool) == Some(true)
            || obj
                .get("parent_pane_id")
                .and_then(Value::as_str)
                .map(|s| !s.is_empty())
                .unwrap_or(false)
    }

    pub fn resolve_project_key(cwd: Option<&str>) -> String {
        match cwd.filter(|c| c.starts_with('/')) {
            Some(c) => format!("path:{c}"),
            None => "none".to_string(),
        }
    }

    pub fn seed_pane(
        &mut self,
        pane_id: &str,
        agent: Option<&str>,
        status: HerdrPaneStatus,
        cwd: Option<&str>,
        terminal: &str,
        is_subagent: bool,
    ) {
        if is_subagent || !Self::speaks_for_agent(agent) {
            self.panes.remove(pane_id);
            return;
        }
        let agent_lower = agent.unwrap_or("").trim().to_ascii_lowercase();
        let project_key = Self::resolve_project_key(cwd);
        self.panes.insert(
            pane_id.to_string(),
            HerdrPaneState {
                agent: agent_lower,
                project_key,
                terminal: terminal.to_string(),
                status,
                in_turn: matches!(status, HerdrPaneStatus::Working | HerdrPaneStatus::Blocked),
            },
        );
    }

    pub fn update_pane(
        &mut self,
        pane_id: &str,
        status: HerdrPaneStatus,
        occurred_at_ms: i64,
        received_at_secs: i64,
    ) -> Option<IngestEvent> {
        let pane = self.panes.get_mut(pane_id)?;
        if pane.status == status {
            return None;
        }
        let previous = pane.status;
        pane.status = status;
        let (kind, body_text) = match status {
            HerdrPaneStatus::Working => {
                pane.in_turn = true;
                return None;
            }
            HerdrPaneStatus::Blocked => {
                if previous == HerdrPaneStatus::Blocked {
                    return None;
                }
                pane.in_turn = true;
                ("blocked", "在等你确认。".to_string())
            }
            HerdrPaneStatus::Idle | HerdrPaneStatus::Done => {
                if !pane.in_turn {
                    return None;
                }
                pane.in_turn = false;
                ("done", "完成了。".to_string())
            }
            HerdrPaneStatus::Unknown => return None,
        };

        let native_id = format!("{kind}:{}:{occurred_at_ms}", pane.terminal);
        let speaker = SpeakerIdentity {
            source: PlatformId::Herdr.as_str().to_string(),
            session_id: format!("{}|{}", pane.agent, pane.project_key),
        };
        let scope = if self.local_scope.is_empty() {
            "local:default"
        } else {
            &self.local_scope
        };
        let mut ctx = HookDecodeContext {
            local_scope: scope.to_string(),
            ..Default::default()
        };
        if !pane_id.is_empty() && !pane_id.starts_with('-') && !pane_id.chars().any(|c| c.is_control()) {
            ctx.client_env.herdr_pane_id = Some(pane_id.to_string());
        }
        if let Some(sock) = self
            .socket_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.chars().any(|c| c.is_control()))
        {
            ctx.client_env.herdr_socket_path = Some(sock.to_string());
        }
        let payload = IngestPayload {
            native_id,
            is_opening: false,
            body_text,
            task_context: None,
            occurred_at_secs: Some(occurred_at_ms.div_euclid(1000)),
        };
        let mut ev = build_ingest_event(
            PlatformId::Herdr,
            speaker,
            &pane.terminal,
            payload,
            received_at_secs,
            &ctx,
        );
        ev.prepared_status = true;
        Some(ev)
    }

    pub fn ingest_ndjson_line(
        &mut self,
        raw_line: &[u8],
        default_ts_ms: i64,
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if raw_line.len() > MAX_HERDR_LINE_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let val: Value = serde_json::from_slice(raw_line).map_err(|_| IngestError::InvalidJson)?;
        let obj = val.as_object().ok_or(IngestError::InvalidJson)?;

        if let Some(agents) = obj
            .get("result")
            .and_then(Value::as_object)
            .and_then(|r| r.get("agents"))
            .and_then(Value::as_array)
        {
            for item in agents {
                let Some(aobj) = item.as_object() else {
                    continue;
                };
                let Some(pane_id) = aobj.get("pane_id").and_then(Value::as_str) else {
                    continue;
                };
                let agent = aobj.get("agent").and_then(Value::as_str);
                let status = aobj
                    .get("agent_status")
                    .and_then(Value::as_str)
                    .map(HerdrPaneStatus::from_raw)
                    .unwrap_or(HerdrPaneStatus::Unknown);
                let cwd = aobj
                    .get("foreground_cwd")
                    .and_then(Value::as_str)
                    .or_else(|| aobj.get("cwd").and_then(Value::as_str));
                let terminal = aobj
                    .get("terminal_id")
                    .and_then(Value::as_str)
                    .unwrap_or(pane_id);
                let is_sub = Self::is_subagent_record(aobj);
                self.seed_pane(pane_id, agent, status, cwd, terminal, is_sub);
            }
            return Ok(Vec::new());
        }

        if obj.get("event").and_then(Value::as_str) == Some("pane.agent_status_changed") {
            let Some(data) = obj.get("data").and_then(Value::as_object) else {
                return Ok(Vec::new());
            };
            let Some(pane_id) = data.get("pane_id").and_then(Value::as_str) else {
                return Ok(Vec::new());
            };
            if Self::is_subagent_record(data) {
                self.panes.remove(pane_id);
                return Ok(Vec::new());
            }
            if let Some(agent_label) = data.get("agent").and_then(Value::as_str) {
                if !Self::speaks_for_agent(Some(agent_label)) {
                    self.panes.remove(pane_id);
                    return Ok(Vec::new());
                }
                if !self.panes.contains_key(pane_id) {
                    let cwd = data
                        .get("foreground_cwd")
                        .and_then(Value::as_str)
                        .or_else(|| data.get("cwd").and_then(Value::as_str));
                    let terminal = data
                        .get("terminal_id")
                        .and_then(Value::as_str)
                        .unwrap_or(pane_id);
                    self.seed_pane(
                        pane_id,
                        Some(agent_label),
                        HerdrPaneStatus::Idle,
                        cwd,
                        terminal,
                        false,
                    );
                }
            }
            let Some(status_str) = data.get("agent_status").and_then(Value::as_str) else {
                return Ok(Vec::new());
            };
            let ts_ms = data
                .get("timestamp_ms")
                .and_then(Value::as_i64)
                .unwrap_or(default_ts_ms);
            let status = HerdrPaneStatus::from_raw(status_str);
            return Ok(self
                .update_pane(pane_id, status, ts_ms, received_at_secs)
                .into_iter()
                .collect());
        }

        Ok(Vec::new())
    }
}

#[derive(Debug, Clone, Default)]
pub struct HerdrDecoder {
    pub local_scope: String,
}

impl SourceDecoder for HerdrDecoder {
    fn platform_id(&self) -> &'static str {
        PlatformId::Herdr.as_str()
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
        let mut feed = HerdrFeed::new(scope);
        let mut out = Vec::new();
        for line in raw_json.split(|&b| b == b'\n') {
            if line.iter().all(|b| b.is_ascii_whitespace()) {
                continue;
            }
            let events = feed
                .ingest_ndjson_line(line, received_at_secs * 1000, received_at_secs)
                .map_err(|e| e.as_message())?;
            out.extend(events);
        }
        Ok(out)
    }
}
