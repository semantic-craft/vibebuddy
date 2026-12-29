use crate::types::PlatformId;
use sonori_contract::{
    ConversationKey, HookClientEnv, IngestEvent, SessionLocator, SpeakerIdentity,
};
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

pub(crate) struct IngestPayload {
    pub(crate) native_id: String,
    pub(crate) is_opening: bool,
    pub(crate) body_text: String,
    pub(crate) task_context: Option<String>,
    pub(crate) occurred_at_secs: Option<i64>,
}

pub(crate) fn build_ingest_event(
    platform: PlatformId,
    speaker: SpeakerIdentity,
    session_for_id: &str,
    payload: IngestPayload,
    received_at_secs: i64,
    ctx: &HookDecodeContext,
) -> IngestEvent {
    let scope = platform.account_scope(&ctx.local_scope);
    let report_id = IngestEvent::canonical_report_id(
        platform.as_str(),
        &scope,
        session_for_id,
        &payload.native_id,
    );
    let locator = Some(build_session_locator(
        platform,
        &speaker,
        session_for_id,
        &ctx.client_env,
    ));
    IngestEvent {
        report_id,
        agent: speaker,
        is_opening: payload.is_opening,
        body_text: payload.body_text,
        task_context: payload.task_context,
        locator,
        occurred_at_secs: payload.occurred_at_secs.unwrap_or(received_at_secs),
        received_at_secs,
        source_time_unknown: payload.occurred_at_secs.is_none(),
        prepared_status: false,
    }
}
