#![cfg(target_os = "macos")]

use sonori_app::{CliArgs, RuntimeEvent, SourceRootsOverride, SourceRunState};
use sonori_contract::{IngestEvent, OnboardingHookState, PlatformLink, SpeakerIdentity, UserIntent};
use sonori_host_api::{apply_host_intent, project_workbench, HostIntentEnvelope, HostRuntimeCore};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;
use std::os::fd::AsRawFd;
use sonori_macos_sys::{poll_fds, PollInterest, WakePipe, WakeSender};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(1);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sonori-{prefix}-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn poll_until(
    host: &mut HostRuntimeCore,
    timeout: Duration,
    mut pred: impl FnMut(&HostRuntimeCore) -> bool,
) -> bool {
    let fd = host.session.runtime.event_wakeup_fd().expect("runtime wake pipe");
    sonori_macos_sys::poll::poll_until(fd, timeout, || {
        let _ = host.poll_and_advance();
        pred(host)
    })
}

#[test]
fn host_projection_truthfully_tracks_missing_ready_and_disabled_sources() {
    let temp = TempDirGuard::new("host-source-proj");
    let dsh_dir = temp.path.join("dsh-sessions");
    let state_dir = temp.path.join("state");

    let args = CliArgs {
        ui_smoke_test: true,
        hook_preview: true,
        data_directory: Some(state_dir),
        ..Default::default()
    };
    let mut host = HostRuntimeCore::from_cli_args_with_roots(
        args,
        SourceRootsOverride {
            dsh_sessions_dir: Some(dsh_dir.clone()),
            ..Default::default()
        },
    )
    .expect("create host runtime with roots");

    host.session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "deepseek-harness".to_string(),
        enabled: true,
    });

    let starting_snap = project_workbench(&host);
    let starting_setting = starting_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh starting setting");
    let starting_lineup = starting_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh starting lineup");
    let starting_evidence = starting_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "deepseek-harness")
        .expect("dsh starting evidence");
    assert_eq!(starting_setting.link, PlatformLink::Unlinked);
    assert_eq!(starting_lineup.link, PlatformLink::Unlinked);
    assert_eq!(starting_setting.link_label, "正在启动本机监听 · 等待首条回报");
    assert_eq!(starting_lineup.link_label, starting_setting.link_label);
    assert_eq!(starting_evidence.health_status, "正在启动");

    assert!(
        poll_until(&mut host, Duration::from_secs(3), |h| {
            matches!(
                h.session.source_state("deepseek-harness"),
                Some(SourceRunState::MissingSource { .. })
            )
        }),
        "expected MissingSource state"
    );

    let missing_snap = project_workbench(&host);
    let missing_setting = missing_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh setting row");
    let missing_lineup = missing_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh lineup row");
    let missing_evidence = missing_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "deepseek-harness")
        .expect("dsh evidence row");
    let missing_onboarding = missing_snap
        .onboarding
        .sources
        .iter()
        .find(|p| p.platform_id == "deepseek-harness")
        .expect("dsh onboarding row");

    assert_eq!(missing_setting.link, PlatformLink::Unlinked);
    assert_eq!(missing_lineup.link, PlatformLink::Unlinked);
    assert_eq!(missing_setting.link_label, missing_lineup.link_label);
    assert_eq!(missing_evidence.link, PlatformLink::Unlinked);
    assert_eq!(missing_evidence.health_status, "会话目录不存在");
    assert_eq!(missing_onboarding.hook_state, OnboardingHookState::Missing);
    assert_eq!(
        missing_snap.settings.status.last_error.as_deref(),
        Some("会话目录不存在")
    );

    apply_host_intent(
        &mut host,
        HostIntentEnvelope::Contract(UserIntent::SetPlatformEnabled {
            platform_id: "deepseek-harness".to_string(),
            enabled: true,
        }),
    );
    assert!(matches!(
        host.session.source_state("deepseek-harness"),
        Some(SourceRunState::MissingSource { .. })
    ));
    assert_eq!(
        project_workbench(&host).settings.status.last_error.as_deref(),
        Some("会话目录不存在")
    );

    fs::create_dir_all(&dsh_dir).expect("create dsh dir");
    assert!(
        poll_until(&mut host, Duration::from_secs(3), |h| {
            h.session.source_state("deepseek-harness") == Some(&SourceRunState::Ready)
        }),
        "expected Ready state once dir exists"
    );

    let ready_snap = project_workbench(&host);
    let ready_setting = ready_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh setting row");
    let ready_lineup = ready_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh lineup row");
    let ready_evidence = ready_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "deepseek-harness")
        .expect("dsh evidence row");

    assert_eq!(ready_setting.link, PlatformLink::Watching);
    assert_eq!(ready_lineup.link, PlatformLink::Watching);
    assert_eq!(ready_setting.link_label, ready_lineup.link_label);
    assert_eq!(ready_evidence.link, PlatformLink::Watching);
    assert_eq!(ready_evidence.health_status, "正常");
    assert_eq!(ready_snap.settings.status.last_error, None);

    let ready_epoch = host.session.runtime.source_epoch("deepseek-harness");
    host.session.apply_runtime_event(
        RuntimeEvent::SourceStatusUpdated {
            platform_id: "deepseek-harness".to_string(),
            epoch: ready_epoch.saturating_sub(1),
            state: SourceRunState::Failed {
                detail: "stale failure".to_string(),
            },
        },
        0,
    );
    host.session.apply_runtime_event(
        RuntimeEvent::SourceIngest {
            platform_id: "deepseek-harness".to_string(),
            epoch: ready_epoch.saturating_sub(1),
            events: vec![IngestEvent {
                report_id: "deepseek-harness:stale-proj".to_string(),
                agent: SpeakerIdentity {
                    source: "deepseek-harness".to_string(),
                    session_id: "project:/tmp/stale".to_string(),
                },
                is_opening: false,
                body_text: "stale".to_string(),
                task_context: None,
                locator: None,
                occurred_at_secs: 1,
                received_at_secs: 1,
                source_time_unknown: false,
                prepared_status: false,
            }],
        },
        1,
    );
    let after_stale = project_workbench(&host);
    let after_stale_setting = after_stale
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh row");
    assert_eq!(after_stale_setting.link, PlatformLink::Watching);
    assert_eq!(after_stale.settings.status.last_error, None);
    assert!(host.session.core.ephemeral.reports.is_empty());

    apply_host_intent(
        &mut host,
        HostIntentEnvelope::Contract(UserIntent::SetPlatformEnabled {
            platform_id: "deepseek-harness".to_string(),
            enabled: false,
        }),
    );
    let disabled_snap = project_workbench(&host);
    let disabled_setting = disabled_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh setting row");
    let disabled_lineup = disabled_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh lineup row");
    let disabled_evidence = disabled_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "deepseek-harness")
        .expect("dsh evidence row");

    assert_eq!(disabled_setting.link, PlatformLink::TurnedOff);
    assert_eq!(disabled_lineup.link, PlatformLink::TurnedOff);
    assert_eq!(disabled_evidence.health_status, "待接入");
    assert_eq!(disabled_snap.settings.status.last_error, None);

    host.session.shutdown();
}

#[test]
fn host_projection_truthfully_tracks_dsh_missing_invalid_dir_and_disabled() {
    let temp = TempDirGuard::new("host-dsh-proj");
    let dsh_dir = temp.path.join("dsh-sessions");
    let state_dir = temp.path.join("state");

    let args = CliArgs {
        ui_smoke_test: true,
        hook_preview: true,
        data_directory: Some(state_dir),
        ..Default::default()
    };
    let mut host = HostRuntimeCore::from_cli_args_with_roots(
        args,
        SourceRootsOverride {
            dsh_sessions_dir: Some(dsh_dir.clone()),
            ..Default::default()
        },
    )
    .expect("create host runtime with dsh roots");

    let init_snap = project_workbench(&host);
    let init_setting = init_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh setting row");
    assert_eq!(init_setting.link, PlatformLink::AwaitingOptIn);

    host.session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "deepseek-harness".to_string(),
        enabled: true,
    });
    assert!(
        poll_until(&mut host, Duration::from_secs(3), |h| matches!(
            h.session.source_state("deepseek-harness"),
            Some(SourceRunState::MissingSource { .. })
        )),
        "expected MissingSource for absent dsh dir, got {:?}",
        host.session.source_state("deepseek-harness")
    );
    let missing_snap = project_workbench(&host);
    let missing_setting = missing_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh setting row");
    assert_eq!(missing_setting.link, PlatformLink::Unlinked);
    assert_eq!(missing_setting.link_label, "会话目录不存在");
    assert_eq!(
        missing_snap.settings.status.last_error.as_deref(),
        Some("会话目录不存在")
    );

    fs::write(&dsh_dir, b"not-a-directory").expect("write blocking file at dsh dir");
    assert!(
        poll_until(&mut host, Duration::from_secs(5), |h| matches!(
            h.session.source_state("deepseek-harness"),
            Some(SourceRunState::Failed { .. })
        )),
        "expected Failed when dsh_dir is not a directory, got {:?}",
        host.session.source_state("deepseek-harness")
    );
    let failed_snap = project_workbench(&host);
    let failed_setting = failed_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh failed row");
    let failed_lineup = failed_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh lineup failed row");
    assert_eq!(failed_setting.link, PlatformLink::Unlinked);
    assert_eq!(failed_lineup.link, PlatformLink::Unlinked);
    assert_eq!(failed_setting.link_label, failed_lineup.link_label);
    assert!(failed_snap
        .settings
        .status
        .last_error
        .as_deref()
        .is_some_and(|e| e.contains("会话目录无效")));

    apply_host_intent(
        &mut host,
        HostIntentEnvelope::Contract(UserIntent::SetPlatformEnabled {
            platform_id: "deepseek-harness".to_string(),
            enabled: false,
        }),
    );
    let disabled_snap = project_workbench(&host);
    let disabled_setting = disabled_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("dsh disabled row");
    assert_eq!(disabled_setting.link, PlatformLink::TurnedOff);
    assert_eq!(disabled_snap.settings.status.last_error, None);

    host.session.shutdown();
}

struct MockProjectionHerdr {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pending_status: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    wake: WakeSender,
    handle: Option<thread::JoinHandle<()>>,
}

impl MockProjectionHerdr {
    fn start(sock_path: &std::path::Path) -> Self {
        use serde_json::{json, Value};
        use std::io::{ErrorKind, Read, Write};
        use std::os::unix::net::{UnixListener, UnixStream};
        use std::sync::{atomic::AtomicBool, Arc, Mutex};

        if let Some(parent) = sock_path.parent() {
            fs::create_dir_all(parent).expect("create mock herdr parent");
        }
        let listener = UnixListener::bind(sock_path).expect("bind mock herdr projection sock");
        listener.set_nonblocking(true).expect("nonblocking");
        let stop = Arc::new(AtomicBool::new(false));
        let pending_status = Arc::new(Mutex::new(Vec::new()));
        let control = WakePipe::new().unwrap();
        let wake = control.sender();
        let t_stop = Arc::clone(&stop);
        let t_pending = Arc::clone(&pending_status);

        let handle = thread::Builder::new()
            .name("mock-host-herdr".to_string())
            .spawn(move || {
                struct Conn {
                    stream: UnixStream,
                    read_buf: Vec<u8>,
                    is_status: bool,
                }
                let mut conns: Vec<Conn> = Vec::new();
                while !t_stop.load(Ordering::SeqCst) {
                    loop {
                        match listener.accept() {
                            Ok((stream, _)) => {
                                if stream.set_nonblocking(true).is_ok() {
                                    conns.push(Conn {
                                        stream,
                                        read_buf: Vec::new(),
                                        is_status: false,
                                    });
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
                        let mut buf = [0u8; 2048];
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
                                            let id = req.get("id").cloned().unwrap_or_else(|| json!("1"));
                                            let method = req.get("method").and_then(Value::as_str).unwrap_or("");
                                            let resp = if method == "agent.list" {
                                                json!({
                                                    "id": id,
                                                    "result": {
                                                        "agents": [{
                                                            "pane_id": "%1",
                                                            "terminal_id": "term-1",
                                                            "agent": "opencode",
                                                            "agent_status": "working",
                                                            "foreground_cwd": "/tmp/work/host-herdr"
                                                        }]
                                                    }
                                                })
                                            } else {
                                                if req["params"]["subscriptions"][0]["type"] == "pane.agent_status_changed" {
                                                    conns[i].is_status = true;
                                                }
                                                json!({ "id": id, "result": { "subscribed": true } })
                                            };
                                            let mut bytes = serde_json::to_vec(&resp).expect("serialize");
                                            bytes.push(b'\n');
                                            if conns[i].stream.write_all(&bytes).is_err() {
                                                alive = false;
                                            }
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
                        if alive && conns[i].is_status {
                            let items: Vec<Vec<u8>> = t_pending.lock().expect("lock").drain(..).collect();
                            for item in items {
                                if conns[i].stream.write_all(&item).is_err() {
                                    alive = false;
                                    break;
                                }
                            }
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
                        write: false,
                    }));
                    if poll_fds(&interests, -1).unwrap()[1].readable {
                        control.drain();
                    }
                }
            })
            .expect("spawn mock host herdr");
        Self { stop, pending_status, wake, handle: Some(handle) }
    }

    fn emit_done(&self) {
        let mut bytes = serde_json::to_vec(&serde_json::json!({
            "event": "pane.agent_status_changed",
            "data": { "pane_id": "%1", "agent_status": "done", "timestamp_ms": 30000 }
        }))
        .expect("serialize done");
        bytes.push(b'\n');
        self.pending_status.lock().expect("lock").push(bytes);
        self.wake.wake();
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake.wake();
        if let Some(h) = self.handle.take() {
            h.join().expect("join mock host herdr");
        }
    }
}

impl Drop for MockProjectionHerdr {
    fn drop(&mut self) {
        self.stop();
    }
}

#[test]
fn host_projection_truthfully_tracks_herdr_missing_ready_watching_disconnected_and_disabled() {
    let temp = TempDirGuard::new("host-herdr-proj");
    let sock_path = temp.path.join("herdr.sock");
    let state_dir = temp.path.join("state");

    let args = CliArgs {
        ui_smoke_test: true,
        hook_preview: true,
        data_directory: Some(state_dir),
        ..Default::default()
    };
    let mut host = HostRuntimeCore::from_cli_args_with_roots(
        args,
        SourceRootsOverride {
            herdr_socket_path: Some(sock_path.clone()),
            ..Default::default()
        },
    )
    .expect("create host runtime with herdr root");

    let find_link = |h: &HostRuntimeCore| {
        let snap = project_workbench(h);
        let setting = snap
            .settings
            .platforms
            .items
            .iter()
            .find(|p| p.id == "herdr")
            .expect("herdr setting row")
            .link;
        let lineup = snap
            .lineup_wall
            .platforms
            .iter()
            .find(|p| p.id == "herdr")
            .expect("herdr lineup row")
            .link;
        (snap, setting, lineup)
    };

    let (_, init_setting, _) = find_link(&host);
    assert_eq!(init_setting, PlatformLink::AwaitingOptIn);

    apply_host_intent(
        &mut host,
        HostIntentEnvelope::Contract(UserIntent::SetPlatformEnabled {
            platform_id: "herdr".to_string(),
            enabled: true,
        }),
    );
    assert!(poll_until(&mut host, Duration::from_secs(3), |h| matches!(
        h.session.source_state("herdr"),
        Some(SourceRunState::MissingSource { .. })
    )));
    let (missing_snap, missing_setting, missing_lineup) = find_link(&host);
    assert_eq!(missing_setting, PlatformLink::Unlinked);
    assert_eq!(missing_lineup, PlatformLink::Unlinked);
    assert!(missing_snap.settings.status.last_error.as_deref().is_some_and(|e| e.contains("Herdr")));

    let mut mock = MockProjectionHerdr::start(&sock_path);
    assert!(poll_until(&mut host, Duration::from_secs(5), |h| {
        h.session.source_state("herdr") == Some(&SourceRunState::Ready)
    }));
    let (ready_snap, ready_setting, ready_lineup) = find_link(&host);
    assert_eq!(ready_setting, PlatformLink::Watching);
    assert_eq!(ready_lineup, PlatformLink::Watching);
    assert_eq!(ready_snap.settings.status.last_error, None);

    mock.emit_done();
    assert!(poll_until(&mut host, Duration::from_secs(3), |h| {
        !h.session.core.ephemeral.reports.is_empty()
    }));
    let (_, received_setting, received_lineup) = find_link(&host);
    assert_eq!(received_setting, PlatformLink::HookReceived { count: 1 });
    assert_eq!(received_lineup, PlatformLink::HookReceived { count: 1 });

    mock.stop();
    assert!(poll_until(&mut host, Duration::from_secs(3), |h| matches!(
        h.session.source_state("herdr"),
        Some(SourceRunState::Disconnected { .. })
    )));
    let (disc_snap, disc_setting, disc_lineup) = find_link(&host);
    assert_eq!(disc_setting, PlatformLink::Unlinked);
    assert_eq!(disc_lineup, PlatformLink::Unlinked);
    assert!(disc_snap.settings.status.last_error.as_deref().is_some_and(|e| e.contains("Herdr")));

    apply_host_intent(
        &mut host,
        HostIntentEnvelope::Contract(UserIntent::SetPlatformEnabled {
            platform_id: "herdr".to_string(),
            enabled: false,
        }),
    );
    let (disabled_snap, disabled_setting, disabled_lineup) = find_link(&host);
    assert_eq!(disabled_setting, PlatformLink::TurnedOff);
    assert_eq!(disabled_lineup, PlatformLink::TurnedOff);
    assert_eq!(disabled_snap.settings.status.last_error, None);

    host.session.shutdown();
}
