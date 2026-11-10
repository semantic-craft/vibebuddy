pub mod antigravity;
pub mod hooks;

use crate::types::{
    DecodeDecision, IngestError, PlatformId, SourceDecoder, MAX_HOOK_PAYLOAD_BYTES,
    };
use antigravity::decode_antigravity_object;
use hooks::{decode_cindy_object, decode_codex_object};
use serde_json::Value;
use sonori_contract::{ConversationKey, HookClientEnv, IngestEvent, SessionLocator, SpeakerIdentity};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct HookDecodeContext {
    pub local_scope: String,
    pub home_dir: PathBuf,
    pub in_memory_transcripts: BTreeMap<PathBuf, Vec<u8>>,
    pub symlink_paths: BTreeSet<PathBuf>,
    pub client_env: HookClientEnv,
}

impl Default for HookDecodeContext {
    fn default() -> Self {
        Self {
            local_scope: "local:default".to_string(),
            home_dir: PathBuf::from("/Users/test"),
            in_memory_transcripts: BTreeMap::new(),
            symlink_paths: BTreeSet::new(),
            client_env: HookClientEnv::default(),
        }
    }
}

pub(crate) fn build_session_locator(
    platform: PlatformId,
    speaker: &SpeakerIdentity,
    session_for_id: &str,
    env: &HookClientEnv,
) -> SessionLocator {
    let session_key = if platform == PlatformId::Herdr {
        env.herdr_pane_id
            .as_deref()
            .unwrap_or(session_for_id)
            .to_string()
    } else {
        session_for_id.to_string()
    };
    let cwd = speaker
        .session_id
        .strip_prefix("project:")
        .map(str::to_string)
        .or_else(|| {
            speaker
                .session_id
                .split_once("|path:")
                .map(|(_, p)| p.to_string())
        });
    let default_bundle = match platform {
        PlatformId::Antigravity => Some("com.google.antigravity".to_string()),
        PlatformId::GrokBot => Some("com.anysphere.sand".to_string()),
        _ => None,
    };
    SessionLocator {
        conversation_key: ConversationKey::new(platform.as_str(), session_key),
        cwd,
        thread_id: Some(session_for_id.to_string()),
        herdr_pane_id: env.herdr_pane_id.clone(),
        herdr_socket_path: env.herdr_socket_path.clone(),
        tmux_pane_id: env.tmux_pane_id.clone(),
        tty_device: env.tty_device.clone(),
        client_pid: env.client_pid,
        host_bundle_id: env.host_bundle_id.clone().or(default_bundle),
        term_program: env.term_program.clone(),
    }
}


pub fn decode_hook_payload(
    raw_json: &[u8],
    agent_query: &str,
    event_query: &str,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    if raw_json.len() > MAX_HOOK_PAYLOAD_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let val: Value = serde_json::from_slice(raw_json).map_err(|_| IngestError::InvalidJson)?;
    let obj = val.as_object().ok_or(IngestError::InvalidJson)?;

    let platform = PlatformId::from_slug(agent_query).ok_or(IngestError::UnsupportedPlatform)?;
    match platform {
        PlatformId::Cindy => decode_cindy_object(obj, ctx, received_at_secs),
        PlatformId::Codex => decode_codex_object(PlatformId::Codex, obj, ctx, received_at_secs),
        PlatformId::DeepSeekHarness => {
            decode_codex_object(PlatformId::DeepSeekHarness, obj, ctx, received_at_secs)
        }
        PlatformId::Antigravity => {
            decode_antigravity_object(obj, event_query, ctx, received_at_secs)
        }
        PlatformId::GrokBot | PlatformId::Herdr => Err(IngestError::UnsupportedPlatform),
    }
}


#[allow(clippy::too_many_arguments)]
pub(crate) fn build_ingest_event(
    platform: PlatformId,
    speaker: SpeakerIdentity,
    session_for_id: &str,
    native_id: String,
    is_opening: bool,
    body_text: String,
    task_context: Option<String>,
    occurred_at_secs: Option<i64>,
    received_at_secs: i64,
    ctx: &HookDecodeContext,
) -> IngestEvent {
    let scope = platform.account_scope(&ctx.local_scope);
    let report_id =
        IngestEvent::canonical_report_id(platform.as_str(), &scope, session_for_id, &native_id);
    let locator = Some(build_session_locator(
        platform,
        &speaker,
        session_for_id,
        &ctx.client_env,
    ));
    IngestEvent {
        report_id,
        agent: speaker,
        is_opening,
        body_text,
        task_context,
        locator,
        occurred_at_secs: occurred_at_secs.unwrap_or(received_at_secs),
        received_at_secs,
        source_time_unknown: occurred_at_secs.is_none(),
    }
}

pub(crate) fn format_turn_task_context(prompt: Option<&str>, tools: &[String]) -> Option<String> {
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

pub(crate) fn valid_non_empty_bounded(text: &str, max_bytes: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_bytes
}


macro_rules! impl_webhook_decoder {
    ($name:ident, $platform:expr, $default_event:expr) => {
        #[derive(Debug, Clone, Default)]
        pub struct $name {
            pub context: HookDecodeContext,
        }

        impl SourceDecoder for $name {
            fn platform_id(&self) -> &'static str {
                $platform.as_str()
            }

            fn decode_payload(
                &self,
                raw_json: &[u8],
                received_at_secs: i64,
            ) -> Result<Vec<IngestEvent>, String> {
                match decode_hook_payload(
                    raw_json,
                    $platform.as_str(),
                    $default_event,
                    &self.context,
                    received_at_secs,
                ) {
                    Ok(DecodeDecision::Emitted(events)) => Ok(events),
                    Ok(DecodeDecision::Ignored(_)) => Ok(Vec::new()),
                    Err(err) => Err(err.as_message()),
                }
            }
        }
    };
}

impl_webhook_decoder!(CindyDecoder, PlatformId::Cindy, "");
impl_webhook_decoder!(CodexDecoder, PlatformId::Codex, "");
impl_webhook_decoder!(AntigravityDecoder, PlatformId::Antigravity, "Stop");
