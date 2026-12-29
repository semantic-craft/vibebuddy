#![cfg(target_os = "macos")]

#[path = "../../../Tests/support/deadline.rs"]
mod deadline;

use deadline::Deadline;
use serde_json::{json, Value};
use sonori_app::audio_worker::{AudioWorkerCommand, BoundedCancelledReports, PlaybackCancellation};
use sonori_app::editorial::{prepare_news_broadcast_text, spawn_editorial_worker};
use sonori_app::{
    AsyncResidentRuntime, AsyncResidentRuntimeConfig, EditorialCommand, LiveHostSession,
    NewsBroadcastInput, RuntimeEvent, SourceRootsOverride, SourceRunState, VoiceDispatchTarget,
};
use sonori_audio::SummaryPipeline;
use sonori_contract::{
    BroadcastMode, ConversationKey, CoreReducer, DomainCommand, DomainEffect, EditorialRequest,
    GenerationId, IngestEvent, SpeakerIdentity, SummaryForm, SummaryProvider, UserIntent,
    VoiceProvider,
};
use sonori_domain::CoreState;
use sonori_macos_sys::{poll_fds, PollInterest, WakePipe, WakeSender};
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::symlink;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(1);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("sonori-{prefix}-{}-{seq}", std::process::id()));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

enum ConnRole {
    Unknown,
    Lifecycle,
    Status(String),
}

struct ServerConn {
    stream: UnixStream,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    write_pos: usize,
    role: ConnRole,
}

impl ServerConn {
    fn new(stream: UnixStream) -> Self {
        Self {
            stream,
            read_buf: Vec::new(),
            write_buf: Vec::new(),
            write_pos: 0,
            role: ConnRole::Unknown,
        }
    }

    fn queue_json(&mut self, value: &Value) {
        let bytes = serde_json::to_vec(value).expect("serialize mock json");
        self.write_buf.extend_from_slice(&bytes);
        self.write_buf.push(b'\n');
    }

    fn queue_raw(&mut self, bytes: &[u8]) {
        self.write_buf.extend_from_slice(bytes);
    }

    fn flush(&mut self) -> bool {
        while self.write_pos < self.write_buf.len() {
            match self.stream.write(&self.write_buf[self.write_pos..]) {
                Ok(0) => return false,
                Ok(n) => self.write_pos += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return false,
            }
        }
        if self.write_pos == self.write_buf.len() {
            self.write_buf.clear();
            self.write_pos = 0;
        }
        true
    }
}

#[derive(Default)]
struct MockServerState {
    agents: Vec<Value>,
    agent_list_requests: usize,
    lifecycle_subscribes: usize,
    status_subscribes: Vec<String>,
    pending_lifecycle: Vec<Vec<u8>>,
    pending_status: BTreeMap<String, Vec<Vec<u8>>>,
}

struct MockHerdrServer {
    requests: WakePipe,
    sock_path: PathBuf,
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<MockServerState>>,
    wake: WakeSender,
    handle: Option<JoinHandle<()>>,
}

impl MockHerdrServer {
    fn start(sock_path: PathBuf, initial_agents: Vec<Value>) -> Self {
        if let Some(parent) = sock_path.parent() {
            fs::create_dir_all(parent).expect("create socket parent");
        }
        let listener = UnixListener::bind(&sock_path).expect("bind mock herdr socket");
        listener.set_nonblocking(true).expect("nonblocking listener");

        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(MockServerState {
            agents: initial_agents,
            ..Default::default()
        }));

        let requests = WakePipe::new().unwrap();
        let requested = requests.sender();
        let control = WakePipe::new().unwrap();
        let wake = control.sender();
        let t_stop = Arc::clone(&stop);
        let t_state = Arc::clone(&state);
        let handle = thread::Builder::new()
            .name("mock-herdr-server".to_string())
            .spawn(move || {
                let mut conns: Vec<ServerConn> = Vec::new();
                while !t_stop.load(Ordering::SeqCst) {
                    loop {
                        match listener.accept() {
                            Ok((stream, _)) => {
                                if stream.set_nonblocking(true).is_ok() {
                                    conns.push(ServerConn::new(stream));
                                }
                            }
                            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }

                    let mut i = 0;
                    while i < conns.len() {
                        let mut alive = true;
                        let mut buf = [0u8; 4096];
                        loop {
                            match conns[i].stream.read(&mut buf) {
                                Ok(0) => {
                                    alive = false;
                                    break;
                                }
                                Ok(n) => {
                                    conns[i].read_buf.extend_from_slice(&buf[..n]);
                                    while let Some(pos) =
                                        conns[i].read_buf.iter().position(|&b| b == b'\n')
                                    {
                                        let line = conns[i].read_buf[..pos].to_vec();
                                        conns[i].read_buf.drain(..=pos);
                                        if let Ok(req) = serde_json::from_slice::<Value>(&line) {
                                            Self::handle_request(&mut conns[i], &req, &t_state);
                                            requested.wake();
                                        }
                                    }
                                }
                                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                                Err(_) => {
                                    alive = false;
                                    break;
                                }
                            }
                        }

                        if alive {
                            if let Ok(mut guard) = t_state.lock() {
                                match &conns[i].role {
                                    ConnRole::Lifecycle => {
                                        for payload in guard.pending_lifecycle.drain(..) {
                                            conns[i].queue_raw(&payload);
                                        }
                                    }
                                    ConnRole::Status(pane_id) => {
                                        if let Some(items) = guard.pending_status.remove(pane_id) {
                                            for payload in items {
                                                conns[i].queue_raw(&payload);
                                            }
                                        }
                                    }
                                    ConnRole::Unknown => {}
                                }
                            }
                            alive = conns[i].flush();
                        }

                        if alive {
                            i += 1;
                        } else {
                            conns.swap_remove(i);
                        }
                    }
                    let mut interests = vec![
                        PollInterest { fd: listener.as_raw_fd(), read: true, write: false },
                        PollInterest { fd: control.read_raw_fd(), read: true, write: false },
                    ];
                    interests.extend(conns.iter().map(|conn| PollInterest {
                        fd: conn.stream.as_raw_fd(),
                        read: true,
                        write: !conn.write_buf.is_empty(),
                    }));
                    if poll_fds(&interests, -1).unwrap()[1].readable {
                        control.drain();
                    }
                }
            })
            .expect("spawn mock herdr server");

        Self {
            sock_path,
            wake,
            requests,
            stop,
            state,
            handle: Some(handle),
        }
    }

    fn handle_request(conn: &mut ServerConn, req: &Value, state: &Arc<Mutex<MockServerState>>) {
        let id = req.get("id").cloned().unwrap_or_else(|| json!("req-1"));
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        match method {
            "events.subscribe" => {
                let first = req
                    .get("params")
                    .and_then(|p| p.get("subscriptions"))
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_object);
                let sub_type = first
                    .and_then(|s| s.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if sub_type == "pane.agent_status_changed" {
                    if let Some(pane_id) = first.and_then(|s| s.get("pane_id")).and_then(Value::as_str)
                    {
                        conn.role = ConnRole::Status(pane_id.to_string());
                        if let Ok(mut guard) = state.lock() {
                            guard.status_subscribes.push(pane_id.to_string());
                        }
                    }
                } else {
                    conn.role = ConnRole::Lifecycle;
                    if let Ok(mut guard) = state.lock() {
                        guard.lifecycle_subscribes += 1;
                    }
                }
                conn.queue_json(&json!({ "id": id, "result": { "subscribed": true } }));
            }
            "agent.list" => {
                let agents = if let Ok(mut guard) = state.lock() {
                    guard.agent_list_requests += 1;
                    guard.agents.clone()
                } else {
                    Vec::new()
                };
                conn.queue_json(&json!({ "id": id, "result": { "agents": agents } }));
            }
            _ => {}
        }
    }

    fn set_agents(&self, agents: Vec<Value>) {
        self.state.lock().expect("lock state").agents = agents;
    }

    fn push_lifecycle(&self, val: &Value) {
        let mut bytes = serde_json::to_vec(val).expect("serialize lifecycle");
        bytes.push(b'\n');
        self.state
            .lock()
            .expect("lock state")
            .pending_lifecycle
            .push(bytes);
        self.wake.wake();
    }

    fn push_status(&self, pane_id: &str, val: &Value) {
        let mut bytes = serde_json::to_vec(val).expect("serialize status");
        bytes.push(b'\n');
        self.state
            .lock()
            .expect("lock state")
            .pending_status
            .entry(pane_id.to_string())
            .or_default()
            .push(bytes);
        self.wake.wake();
    }

    fn push_raw_status(&self, pane_id: &str, raw: Vec<u8>) {
        self.state
            .lock()
            .expect("lock state")
            .pending_status
            .entry(pane_id.to_string())
            .or_default()
            .push(raw);
        self.wake.wake();
    }

    fn status_subscribes(&self) -> Vec<String> {
        self.state.lock().expect("lock state").status_subscribes.clone()
    }

    fn agent_list_requests(&self) -> usize {
        self.state.lock().expect("lock state").agent_list_requests
    }

    fn lifecycle_subscribes(&self) -> usize {
        self.state.lock().expect("lock state").lifecycle_subscribes
    }

    fn stop_listening(&mut self, remove_socket: bool) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake.wake();
        if let Some(handle) = self.handle.take() {
            handle.join().expect("join mock herdr server");
        }
        if remove_socket {
            let _ = fs::remove_file(&self.sock_path);
        }
    }
}

impl Drop for MockHerdrServer {
    fn drop(&mut self) {
        self.stop_listening(false);
    }
}

fn agent_json(pane_id: &str, terminal_id: &str, agent: &str, status: &str, cwd: &str, is_subagent: bool) -> Value {
    let mut obj = json!({
        "pane_id": pane_id,
        "terminal_id": terminal_id,
        "agent": agent,
        "agent_status": status,
        "foreground_cwd": cwd
    });
    if is_subagent {
        obj["is_subagent"] = json!(true);
    }
    obj
}

fn status_event(pane_id: &str, status: &str, ts_ms: i64) -> Value {
    json!({
        "event": "pane.agent_status_changed",
        "data": { "pane_id": pane_id, "agent_status": status, "timestamp_ms": ts_ms }
    })
}

fn wait_until_session(
    session: &mut LiveHostSession,
    timeout: Duration,
    mut pred: impl FnMut(&LiveHostSession) -> bool,
) -> bool {
    let fd = session.runtime.event_wakeup_fd().expect("runtime wake pipe");
    sonori_macos_sys::poll::poll_until(fd, timeout, || {
        let _ = session.drain_runtime_events();
        pred(session)
    })
}

fn wait_until_cond(server: &MockHerdrServer, timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    sonori_macos_sys::poll::poll_until(server.requests.read_raw_fd(), timeout, || {
        server.requests.drain();
        pred()
    })
}

fn start_isolated_herdr_session(sock_path: &Path) -> LiveHostSession {
    let runtime = AsyncResidentRuntime::start_with_roots(
        AsyncResidentRuntimeConfig {
            is_isolated: true,
            hook_port: None,
            hook_token_file: None,
            data_directory: None,
            preview_mode: false,
            source_preferences: Default::default(),
            auto_check_updates: true,
        },
        SourceRootsOverride {
            herdr_socket_path: Some(sock_path.to_path_buf()),
            ..Default::default()
        },
    );
    LiveHostSession::new(CoreState::default(), runtime, None)
}

#[test]
fn herdr_watcher_handles_missing_connect_events_lost_and_rebind() {
    let temp = TempDirGuard::new("hw");
    let sock_path = temp.path.join("herdr.sock");
    let sock_str = sock_path.to_string_lossy().into_owned();

    let mut session = start_isolated_herdr_session(&sock_path);
    assert_eq!(session.source_states.get("herdr"), Some(&SourceRunState::Disabled));

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "herdr".to_string(),
        enabled: true,
    });
    assert!(
        wait_until_session(&mut session, Duration::from_secs(5), |s| matches!(
            s.source_states.get("herdr"),
            Some(SourceRunState::MissingSource { .. })
        )),
        "expected MissingSource, got {:?}",
        session.source_states.get("herdr")
    );

    let initial_agents = vec![
        agent_json("%1", "term-1", "opencode", "working", "/tmp/work/herdr-proj", false),
        agent_json("%sub", "term-sub", "opencode", "working", "/tmp/work/herdr-proj", true),
        agent_json("%codex", "term-codex", "codex", "working", "/tmp/work/herdr-proj", false),
    ];
    let mut server = MockHerdrServer::start(sock_path.clone(), initial_agents);

    assert!(
        wait_until_session(&mut session, Duration::from_secs(5), |s| {
            s.source_states.get("herdr") == Some(&SourceRunState::Ready)
        }),
        "expected Ready after socket appeared, got {:?}",
        session.source_states.get("herdr")
    );
    assert!(wait_until_cond(&server, Duration::from_secs(3), || {
        server.status_subscribes().iter().any(|p| p == "%1")
    }));
    assert!(!server.status_subscribes().iter().any(|p| p == "%sub" || p == "%codex"));

    server.push_status("%1", &status_event("%1", "done", 20000));
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| {
        s.core.ephemeral.reports.len() == 1
    }));
    let first = &session.core.ephemeral.reports[0];
    assert_eq!(first.agent.source, "herdr");
    assert_eq!(first.body_text, "完成了。");
    assert_eq!(first.locator.as_ref().and_then(|l| l.herdr_pane_id.as_deref()), Some("%1"));
    assert_eq!(
        first.locator.as_ref().and_then(|l| l.herdr_socket_path.as_deref()),
        Some(sock_str.as_str())
    );

    let prior_list_reqs = server.agent_list_requests();
    server.push_status("%1", &json!({ "error": { "code": "events_lost", "message": "lagged" } }));
    assert!(wait_until_cond(&server, Duration::from_secs(3), || {
        server.agent_list_requests() > prior_list_reqs
            && server.status_subscribes().iter().filter(|p| *p == "%1").count() >= 2
    }));
    server.push_status("%1", &status_event("%1", "blocked", 21000));
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| {
        s.core.ephemeral.reports.len() == 2
    }));
    assert_eq!(session.core.ephemeral.reports[1].body_text, "在等你确认。");

    server.set_agents(vec![agent_json("%2", "term-2", "kimi", "working", "/tmp/work/herdr-proj-2", false)]);
    server.push_lifecycle(&json!({ "event": "pane.created", "data": { "pane_id": "%2" } }));
    assert!(wait_until_cond(&server, Duration::from_secs(3), || {
        server.status_subscribes().iter().any(|p| p == "%2")
    }));
    server.push_status("%2", &status_event("%2", "done", 22000));
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| {
        s.core.ephemeral.reports.len() == 3
    }));
    assert_eq!(session.core.ephemeral.reports[2].agent.session_id, "kimi|path:/tmp/work/herdr-proj-2");

    server.stop_listening(false);
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| matches!(
        s.source_states.get("herdr"),
        Some(SourceRunState::Disconnected { .. })
    )));

    fs::remove_file(&sock_path).expect("remove stale socket file");
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| matches!(
        s.source_states.get("herdr"),
        Some(SourceRunState::MissingSource { .. })
    )));

    let rebound = MockHerdrServer::start(
        sock_path.clone(),
        vec![agent_json("%3", "term-3", "kimi", "working", "/tmp/work/rebound", false)],
    );
    assert!(wait_until_session(&mut session, Duration::from_secs(5), |s| {
        s.source_states.get("herdr") == Some(&SourceRunState::Ready)
    }));
    assert!(wait_until_cond(&rebound, Duration::from_secs(3), || {
        rebound.status_subscribes().iter().any(|p| p == "%3")
    }));
    rebound.push_status("%3", &status_event("%3", "done", 23000));
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| {
        s.core.ephemeral.reports.len() == 4
    }));

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "herdr".to_string(),
        enabled: false,
    });
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| {
        s.source_states.get("herdr") == Some(&SourceRunState::Disabled)
    }));

    let stop_budget = Deadline::start(Duration::from_millis(500));
    session.shutdown();
    stop_budget.finish();
}

#[test]
fn herdr_watcher_rejects_symlink_socket_and_recovers_from_oversized_line() {
    let symlink_temp = TempDirGuard::new("hw-sym");
    let target_file = symlink_temp.path.join("target");
    fs::write(&target_file, b"").expect("write dummy target");
    let symlink_sock = symlink_temp.path.join("herdr.sock");
    symlink(&target_file, &symlink_sock).expect("create symlink socket");

    let mut sym_session = start_isolated_herdr_session(&symlink_sock);
    sym_session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "herdr".to_string(),
        enabled: true,
    });
    assert!(wait_until_session(&mut sym_session, Duration::from_secs(3), |s| matches!(
        s.source_states.get("herdr"),
        Some(SourceRunState::Failed { .. })
    )));
    sym_session.shutdown();

    let oversized_temp = TempDirGuard::new("hw-big");
    let sock_path = oversized_temp.path.join("herdr.sock");
    let server = MockHerdrServer::start(
        sock_path.clone(),
        vec![agent_json("%9", "term-9", "opencode", "working", "/tmp/work/big-line", false)],
    );

    let mut session = start_isolated_herdr_session(&sock_path);
    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "herdr".to_string(),
        enabled: true,
    });
    assert!(wait_until_session(&mut session, Duration::from_secs(5), |s| {
        s.source_states.get("herdr") == Some(&SourceRunState::Ready)
    }));
    assert!(wait_until_cond(&server, Duration::from_secs(3), || {
        server.status_subscribes().iter().any(|p| p == "%9")
    }));

    server.push_raw_status("%9", vec![b'x'; 1_048_600]);
    assert!(wait_until_cond(&server, Duration::from_secs(5), || {
        server.lifecycle_subscribes() >= 2
            && server.status_subscribes().iter().filter(|p| *p == "%9").count() >= 2
    }));

    server.push_status("%9", &status_event("%9", "done", 25000));
    assert!(wait_until_session(&mut session, Duration::from_secs(3), |s| {
        s.core.ephemeral.reports.len() == 1
    }));
    session.shutdown();
}

#[test]
fn prepared_status_bypasses_editorial_and_summary_llm_calls_even_when_non_isolated() {
    let mut state = CoreState::default();
    let noon = 1_700_049_600;
    state.apply(
        DomainCommand::Intent(UserIntent::SetPlatformEnabled {
            platform_id: "herdr".to_string(),
            enabled: true,
        }),
        noon,
    );
    state.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::VoiceAndBulletin,
        }),
        noon,
    );

    let event = IngestEvent {
        report_id: "herdr-prep-1".to_string(),
        agent: SpeakerIdentity {
            source: "herdr".to_string(),
            session_id: "opencode|path:/tmp/work/sonori".to_string(),
        },
        is_opening: false,
        body_text: "完成了。".to_string(),
        task_context: Some("任务完成".to_string()),
        locator: None,
        occurred_at_secs: noon,
        received_at_secs: noon,
        source_time_unknown: false,
        prepared_status: true,
    };
    let effects = state.apply(DomainCommand::ingest(event.clone()), noon);
    assert!(effects.iter().any(|e| matches!(
        e,
        DomainEffect::PrepareEditorial(req) if req.prepared_status && !req.refine_bulletin && req.speak_audio
    )));

    state.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::Voice,
        }),
        noon + 1,
    );
    let voice_effects = state.apply(
        DomainCommand::ingest(IngestEvent {
            report_id: "herdr-prep-voice".to_string(),
            body_text: "在等你确认。".to_string(),
            occurred_at_secs: noon + 1,
            received_at_secs: noon + 1,
            ..event
        }),
        noon + 1,
    );
    assert!(voice_effects.iter().any(|e| matches!(
        e,
        DomainEffect::SynthesizeAndSpeak { prepared_status: true, .. }
    )));

    let mut summary_pipeline = SummaryPipeline::default();
    let news_budget = Deadline::start(Duration::from_millis(50));
    let news_text = prepare_news_broadcast_text(
        &mut summary_pipeline,
        &NewsBroadcastInput {
            report_id: "herdr-prep-1",
            project_name: "sonori",
            raw_text: "完成了。",
            turn_context: Some("任务完成"),
            persona_id: None,
            custom_style_hint: "",
            triage_plan: None,
            summary_provider: SummaryProvider::Openai,
            summary_form: SummaryForm::Short,
            summary_key: Some("invalid-non-isolated-key"),
            voice_locale: None,
            is_isolated: false,
            prepared_status: true,
        },
    );
    news_budget.finish();
    assert_eq!(news_text, "完成了。");

    let (ed_tx, ed_rx) = mpsc::channel();
    let (audio_tx, audio_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let cancel = PlaybackCancellation {
        shutdown: Arc::new(AtomicBool::new(false)),
        audio_cancel_epoch: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        cancelled_reports: BoundedCancelledReports::default(),
    };
    let mut keys = BTreeMap::new();
    keys.insert(VoiceProvider::Openai, "invalid-non-isolated-key".to_string());
    let key_cache = Arc::new(Mutex::new(keys));

    let worker = spawn_editorial_worker(
        cancel.clone(),
        ed_rx,
        audio_tx,
        event_tx,
        key_cache,
        Arc::new(AtomicBool::new(false)),
        false,
    )
    .expect("spawn editorial worker");

    let worker_budget = Deadline::start(Duration::from_millis(100));
    ed_tx
        .send(EditorialCommand::Process {
            request: Box::new(EditorialRequest {
                report_id: "herdr-prep-2".to_string(),
                conversation_key: ConversationKey::new("herdr", "opencode|path:/tmp/work/sonori"),
                speaker: SpeakerIdentity {
                    source: "herdr".to_string(),
                    session_id: "opencode|path:/tmp/work/sonori".to_string(),
                },
                raw_text: "完成了。".to_string(),
                task_context: Some("任务完成".to_string()),
                persona_id: None,
                style_prompt: String::new(),
                custom_delivery_cue: String::new(),
                generation: GenerationId(1),
                refine_bulletin: true,
                speak_audio: true,
                prepared_status: true,
            }),
            summary_provider: SummaryProvider::Openai,
            summary_form: SummaryForm::Short,
            voice_target: Some(VoiceDispatchTarget {
                provider: None,
                voice_id: "Tingting".to_string(),
                instructions: None,
                rate: 1.0,
                volume: 1.0,
            }),
            cancel_epoch: 1,
        })
        .expect("send editorial command");

    let audio_cmd = audio_rx
        .recv_timeout(Duration::from_millis(100))
        .expect("expected prompt PlayPrepared without network delay");
    worker_budget.finish();
    match audio_cmd {
        AudioWorkerCommand::PlayPrepared {
            report_id,
            spoken_text,
            ..
        } => {
            assert_eq!(report_id, "herdr-prep-2");
            assert_eq!(spoken_text, "完成了。");
        }
        other => panic!("unexpected audio command: {other:?}"),
    }

    cancel.shutdown.store(true, Ordering::SeqCst);
    let _ = ed_tx.send(EditorialCommand::Shutdown);
    worker.join().expect("join editorial worker");

    while let Ok(ev) = event_rx.try_recv() {
        assert!(
            !matches!(ev, RuntimeEvent::BulletinRefined { .. }),
            "prepared_status must emit zero BulletinRefined events"
        );
    }
}
