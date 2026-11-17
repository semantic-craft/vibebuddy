use crate::types::{
    constant_time_eq, DecodeDecision, HookStatus, IngestError, PlatformId,
    MAX_HOOK_HEADER_BYTES, MAX_HOOK_PAYLOAD_BYTES, MAX_HOOK_WIRE_BYTES,
};
use crate::webhooks::{decode_hook_payload, HookDecodeContext};
use sonori_contract::{canonical_platforms, HookClientEnv, IngestEvent, SourcePreferences};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHttpRequest {
    pub agent: String,
    pub event: String,
    pub path: String,
    pub client_env: HookClientEnv,
    pub body: Vec<u8>,
}

fn clean_header_token(headers: &BTreeMap<String, String>, key: &str, max_len: usize) -> Option<String> {
    let raw = headers.get(key)?.trim();
    if raw.is_empty()
        || raw.len() > max_len
        || raw.starts_with('-')
        || raw.chars().any(|c| c.is_control())
    {
        return None;
    }
    Some(raw.to_string())
}

fn parse_hook_client_env(headers: &BTreeMap<String, String>) -> HookClientEnv {
    let client_pid = clean_header_token(headers, "x-sonori-client-pid", 16)
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&pid| pid > 1);
    let tty_device = clean_header_token(headers, "x-sonori-tty", 64).filter(|p| {
        p.strip_prefix("/dev/tty")
            .is_some_and(|rest| !rest.is_empty() && rest.len() <= 32 && rest.bytes().all(|b| b.is_ascii_alphanumeric()))
    });
    let herdr_socket_path = clean_header_token(headers, "x-sonori-herdr-socket", 256)
        .filter(|p| p.starts_with('/') && !p.contains(".."));
    HookClientEnv {
        client_pid,
        tty_device,
        term_program: clean_header_token(headers, "x-sonori-term-program", 128),
        host_bundle_id: clean_header_token(headers, "x-sonori-bundle-id", 128),
        herdr_pane_id: clean_header_token(headers, "x-sonori-herdr-pane", 128),
        herdr_socket_path,
        tmux_pane_id: clean_header_token(headers, "x-sonori-tmux-pane", 64),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireParseOutcome {
    Incomplete,
    Rejected(HookStatus),
    Authenticated(Box<ParsedHttpRequest>),
}

pub fn parse_and_authenticate_http_request(
    raw_wire: &[u8],
    tokens: &[String],
) -> WireParseOutcome {
    if raw_wire.len() > MAX_HOOK_WIRE_BYTES {
        return WireParseOutcome::Rejected(HookStatus::PayloadTooLarge);
    }
    let Some(header_end) = raw_wire.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if raw_wire.len() > MAX_HOOK_HEADER_BYTES {
            WireParseOutcome::Rejected(HookStatus::RequestHeaderFieldsTooLarge)
        } else {
            WireParseOutcome::Incomplete
        };
    };
    let body_start = header_end + 4;
    if body_start > MAX_HOOK_HEADER_BYTES {
        return WireParseOutcome::Rejected(HookStatus::RequestHeaderFieldsTooLarge);
    }
    let Ok(header_str) = std::str::from_utf8(&raw_wire[..header_end]) else {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    };
    let mut lines = header_str.split("\r\n");
    let Some(request_line) = lines.next() else {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    };
    let parts: Vec<&str> = request_line.split(' ').collect();
    if parts.len() != 3 || parts[2] != "HTTP/1.1" {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }
    if parts[0] != "POST" {
        return WireParseOutcome::Rejected(HookStatus::MethodNotAllowed);
    }
    let target = parts[1];
    if !target.starts_with('/') || target.starts_with("//") {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }

    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    for line in lines {
        let Some(colon) = line.find(':') else {
            return WireParseOutcome::Rejected(HookStatus::BadRequest);
        };
        let key = line[..colon].to_ascii_lowercase();
        if key.is_empty()
            || key.contains(' ')
            || key.contains('\t')
            || headers.contains_key(&key)
        {
            return WireParseOutcome::Rejected(HookStatus::BadRequest);
        }
        let val = line[colon + 1..].trim_matches(|c| c == ' ' || c == '\t');
        headers.insert(key, val.to_string());
    }

    if headers.contains_key("origin") || headers.contains_key("transfer-encoding") {
        return WireParseOutcome::Rejected(HookStatus::Forbidden);
    }

    let auth = headers
        .get("authorization")
        .map(String::as_bytes)
        .unwrap_or(&[]);
    let is_auth = tokens.iter().any(|t| {
        let expected = format!("Bearer {t}");
        constant_time_eq(expected.as_bytes(), auth)
    });
    if !is_auth {
        return WireParseOutcome::Rejected(HookStatus::Unauthorized);
    }

    let Some(cl_text) = headers.get("content-length") else {
        return WireParseOutcome::Rejected(HookStatus::LengthRequired);
    };
    if cl_text.is_empty() || !cl_text.bytes().all(|b| b.is_ascii_digit()) {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }
    let Ok(content_length) = cl_text.parse::<usize>() else {
        return WireParseOutcome::Rejected(HookStatus::PayloadTooLarge);
    };
    if content_length > MAX_HOOK_PAYLOAD_BYTES {
        return WireParseOutcome::Rejected(HookStatus::PayloadTooLarge);
    }

    let available = raw_wire.len() - body_start;
    if available < content_length {
        return WireParseOutcome::Incomplete;
    }
    if available != content_length {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    if path != "/hook" {
        return WireParseOutcome::Rejected(HookStatus::NotFound);
    }

    let mut agent_val: Option<String> = None;
    let mut event_val: Option<String> = None;
    if let Some(q) = query {
        for pair in q.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            match k {
                "agent" => {
                    if agent_val.is_some() {
                        return WireParseOutcome::Rejected(HookStatus::BadRequest);
                    }
                    agent_val = Some(v.to_string());
                }
                "event" => {
                    if event_val.is_some() {
                        return WireParseOutcome::Rejected(HookStatus::BadRequest);
                    }
                    event_val = Some(v.to_string());
                }
                _ => {}
            }
        }
    }

    WireParseOutcome::Authenticated(Box::new(ParsedHttpRequest {
        agent: agent_val.unwrap_or_default(),
        event: event_val.unwrap_or_default(),
        path: path.to_string(),
        client_env: parse_hook_client_env(&headers),
        body: raw_wire[body_start..].to_vec(),
    }))
}

#[derive(Debug, Clone)]
pub struct HookEndpoint {
    pub tokens: Vec<String>,
    pub context: HookDecodeContext,
    pub preview_mode: bool,
    pub announces_turn_finish: bool,
}

impl Default for HookEndpoint {
    fn default() -> Self {
        Self {
            tokens: Vec::new(),
            context: HookDecodeContext::default(),
            preview_mode: false,
            announces_turn_finish: true,
        }
    }
}

fn is_platform_enabled_in_prefs(platform_id: &str, prefs: &SourcePreferences) -> bool {
    let Some(desc) = canonical_platforms().into_iter().find(|p| p.id == platform_id) else {
        return false;
    };
    !prefs.hook_disabled_sources.contains(platform_id)
        && (!desc.requires_opt_in || prefs.hook_enabled_sources.contains(platform_id))
}

impl HookEndpoint {
    pub fn process_wire_request(
        &self,
        raw_wire: &[u8],
        prefs: &SourcePreferences,
        known_report_ids: &mut BTreeSet<String>,
        received_at_secs: i64,
    ) -> (HookStatus, Vec<IngestEvent>) {
        let req = match parse_and_authenticate_http_request(raw_wire, &self.tokens) {
            WireParseOutcome::Incomplete => return (HookStatus::BadRequest, Vec::new()),
            WireParseOutcome::Rejected(status) => return (status, Vec::new()),
            WireParseOutcome::Authenticated(req) => *req,
        };

        if req.agent == PlatformId::DeepSeekHarness.as_str() && !self.preview_mode {
            let has_transcript_path = serde_json::from_slice::<serde_json::Value>(&req.body)
                .ok()
                .and_then(|v| {
                    v.get("transcript_path")
                        .or_else(|| v.get("transcriptPath"))
                        .and_then(serde_json::Value::as_str)
                        .map(|s| !s.trim().is_empty())
                })
                .unwrap_or(false);
            if !has_transcript_path {
                return (HookStatus::Gone, Vec::new());
            }
        }

        let mut ctx_with_env = self.context.clone();
        ctx_with_env.client_env = req.client_env;
        let decision = match decode_hook_payload(
            &req.body,
            &req.agent,
            &req.event,
            &ctx_with_env,
            received_at_secs,
        ) {
            Ok(d) => d,
            Err(IngestError::Conflict) => return (HookStatus::Conflict, Vec::new()),
            Err(_) => return (HookStatus::UnprocessableContent, Vec::new()),
        };

        let events = match decision {
            DecodeDecision::Ignored(_) => return (HookStatus::Accepted, Vec::new()),
            DecodeDecision::Emitted(ev) if ev.is_empty() => {
                return (HookStatus::Accepted, Vec::new());
            }
            DecodeDecision::Emitted(ev) => ev,
        };

        let mut admitted = Vec::new();
        for ev in events {
            if !is_platform_enabled_in_prefs(&ev.agent.source, prefs) {
                return (HookStatus::Forbidden, Vec::new());
            }
            if ev.is_opening {
                return (HookStatus::Accepted, Vec::new());
            }
            if !ev.is_opening && !self.announces_turn_finish {
                return (HookStatus::Accepted, Vec::new());
            }
            if !known_report_ids.insert(ev.report_id.clone()) {
                return (HookStatus::Ok, Vec::new());
            }
            admitted.push(ev);
        }

        (HookStatus::Created, admitted)
    }

    pub fn bind_loopback(port: u16) -> std::io::Result<TcpListener> {
        TcpListener::bind(("127.0.0.1", port))
    }

    pub fn serve_once(
        &self,
        listener: &TcpListener,
        prefs: &SourcePreferences,
        known_report_ids: &mut BTreeSet<String>,
        received_at_secs: i64,
    ) -> std::io::Result<(HookStatus, Vec<IngestEvent>)> {
        let (mut stream, _) = listener.accept()?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let status_and_events =
            self.handle_stream(&mut stream, prefs, known_report_ids, received_at_secs)?;
        Ok(status_and_events)
    }

    pub fn handle_stream(
        &self,
        stream: &mut TcpStream,
        prefs: &SourcePreferences,
        known_report_ids: &mut BTreeSet<String>,
        received_at_secs: i64,
    ) -> std::io::Result<(HookStatus, Vec<IngestEvent>)> {
        let mut buf = Vec::with_capacity(4096);
        let mut chunk = [0u8; 8192];
        loop {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                let status = HookStatus::BadRequest;
                let _ = stream.write_all(&status.to_http_wire());
                return Ok((status, Vec::new()));
            }
            buf.extend_from_slice(&chunk[..n]);
            match parse_and_authenticate_http_request(&buf, &self.tokens) {
                WireParseOutcome::Incomplete => continue,
                WireParseOutcome::Rejected(status) => {
                    stream.write_all(&status.to_http_wire())?;
                    return Ok((status, Vec::new()));
                }
                WireParseOutcome::Authenticated(_) => {
                    let (status, events) =
                        self.process_wire_request(&buf, prefs, known_report_ids, received_at_secs);
                    stream.write_all(&status.to_http_wire())?;
                    return Ok((status, events));
                }
            }
        }
    }
}
