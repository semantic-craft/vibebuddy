#![cfg(target_os = "macos")]

use serde_json::json;
use sonori_app::{
    AsyncResidentRuntime, AsyncResidentRuntimeConfig, LiveHostSession, SourceRootsOverride,
    SourceRunState,
};
use sonori_contract::UserIntent;
use sonori_domain::CoreState;
use sonori_ingest::DEFAULT_DSH_NODE_BIN;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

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
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn wait_until(
    session: &mut LiveHostSession,
    timeout: Duration,
    mut pred: impl FnMut(&LiveHostSession) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let _ = session.drain_runtime_events();
        if pred(session) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn compress_zstd_via_node(payload: &[u8]) -> Vec<u8> {
    let script = "const z=require('node:zlib');const c=[];process.stdin.on('data',d=>c.push(d));process.stdin.on('end',()=>{process.stdout.write(z.zstdCompressSync(Buffer.concat(c)));});";
    let mut child = Command::new(DEFAULT_DSH_NODE_BIN)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("ELECTRON_RUN_AS_NODE", "1")
        .args(["-e", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn dsh node for zstd compression");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(payload)
        .expect("write raw payload");
    let out = child.wait_with_output().expect("wait node compress");
    assert!(
        out.status.success(),
        "node zstdCompressSync failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn header_frame(session_id: &str, cwd: &str) -> Vec<u8> {
    let line = json!({
        "type": "session",
        "version": 4,
        "id": session_id,
        "cwd": cwd,
        "title": "DshWatcher Test Session",
        "padding": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    });
    let mut raw = serde_json::to_vec(&line).expect("serialize header");
    raw.push(b'\n');
    compress_zstd_via_node(&raw)
}

fn turn_frame(turn: u64, time_base: i64, reply: &str) -> Vec<u8> {
    let lines = [
        json!({
            "type": "turn/start",
            "time": time_base,
            "data": { "turn": turn, "note": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" }
        }),
        json!({
            "type": "assistant/message",
            "time": time_base + 100,
            "data": {
                "turn": turn,
                "message": { "content": [{ "type": "text", "text": reply }] },
                "note": "cccccccccccccccccccccccccccccccccccccccccccccccc"
            }
        }),
        json!({
            "type": "turn/end",
            "time": time_base + 200,
            "data": {
                "turn": turn,
                "reason": { "kind": "completed" },
                "note": "dddddddddddddddddddddddddddddddddddddddddddddddd"
            }
        }),
    ];
    let mut raw = Vec::new();
    for line in lines {
        raw.extend_from_slice(&serde_json::to_vec(&line).expect("serialize turn line"));
        raw.push(b'\n');
    }
    compress_zstd_via_node(&raw)
}

#[test]
fn dsh_watcher_runtime_baselines_completes_partial_frames_and_rebaselines_on_toggle() {
    let temp = TempDirGuard::new("dsh-watch");
    let dsh_dir = temp.path.join("dsh-sessions");
    let nested_dir = dsh_dir.join("ws-a");
    fs::create_dir_all(&nested_dir).expect("create nested dsh session dir");

    let session_path = nested_dir.join("s1.v4.jsonl.zstd");
    let mut initial = header_frame("sess-dsh-watch", "/tmp/work/sonori-dsh");
    initial.extend_from_slice(&turn_frame(
        1,
        now_ms() + 1_000,
        "历史第一轮不应重复播报。",
    ));
    fs::write(&session_path, &initial).expect("write baseline session file");

    let runtime = AsyncResidentRuntime::start_with_roots(
        AsyncResidentRuntimeConfig {
            is_isolated: true,
            hook_port: None,
            hook_token_file: None,
            data_directory: None,
            preview_mode: false,
            source_preferences: Default::default(),
        },
        SourceRootsOverride {
            dsh_sessions_dir: Some(dsh_dir),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(CoreState::default(), runtime, None);
    assert_eq!(
        session.source_states.get("deepseek-harness"),
        Some(&SourceRunState::Disabled)
    );

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "deepseek-harness".to_string(),
        enabled: true,
    });
    assert!(
        wait_until(&mut session, Duration::from_secs(5), |s| {
            s.source_states.get("deepseek-harness") == Some(&SourceRunState::Ready)
        }),
        "expected dsh Ready, got {:?}",
        session.source_states.get("deepseek-harness")
    );
    thread::sleep(Duration::from_millis(120));
    let _ = session.drain_runtime_events();
    assert!(
        session.core.ephemeral.reports.is_empty(),
        "historical turn must not replay on baseline"
    );

    let turn2 = turn_frame(2, now_ms() + 2_000, "第二轮压缩帧已完成。");
    let split = turn2.len() / 2;
    assert!(split > 8 && split < turn2.len());
    {
        let mut f = OpenOptions::new()
            .append(true)
            .open(&session_path)
            .expect("open append partial");
        f.write_all(&turn2[..split]).expect("write first half");
        f.flush().expect("flush first half");
    }
    thread::sleep(Duration::from_millis(200));
    let _ = session.drain_runtime_events();
    assert!(
        session.core.ephemeral.reports.is_empty(),
        "partial compressed frame must not emit reports"
    );

    {
        let mut f = OpenOptions::new()
            .append(true)
            .open(&session_path)
            .expect("open append rest");
        f.write_all(&turn2[split..]).expect("write second half");
        f.flush().expect("flush second half");
    }
    assert!(
        wait_until(&mut session, Duration::from_secs(4), |s| {
            s.core.ephemeral.reports.len() == 1
        }),
        "completing turn 2 frame should emit exact 1 report, got {}",
        session.core.ephemeral.reports.len()
    );
    assert_eq!(
        session.core.ephemeral.reports[0].agent.source,
        "deepseek-harness"
    );
    assert!(session.core.ephemeral.reports[0]
        .body_text
        .contains("第二轮压缩帧已完成"));

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "deepseek-harness".to_string(),
        enabled: false,
    });
    assert_eq!(
        session.source_states.get("deepseek-harness"),
        Some(&SourceRunState::Disabled)
    );

    {
        let mut f = OpenOptions::new()
            .append(true)
            .open(&session_path)
            .expect("open append while disabled");
        f.write_all(&turn_frame(
            3,
            now_ms() + 3_000,
            "停用期间的第三轮不应回放。",
        ))
        .expect("write turn 3");
        f.flush().expect("flush turn 3");
    }

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "deepseek-harness".to_string(),
        enabled: true,
    });
    assert!(
        wait_until(&mut session, Duration::from_secs(5), |s| {
            s.source_states.get("deepseek-harness") == Some(&SourceRunState::Ready)
        }),
        "expected Ready after re-enable, got {:?}",
        session.source_states.get("deepseek-harness")
    );
    thread::sleep(Duration::from_millis(120));
    let _ = session.drain_runtime_events();
    assert_eq!(
        session.core.ephemeral.reports.len(),
        1,
        "turn written while disabled must not replay after re-enable"
    );

    {
        let mut f = OpenOptions::new()
            .append(true)
            .open(&session_path)
            .expect("open append turn 4");
        f.write_all(&turn_frame(
            4,
            now_ms() + 4_000,
            "重新启用后的第四轮实时播报。",
        ))
        .expect("write turn 4");
        f.flush().expect("flush turn 4");
    }
    assert!(
        wait_until(&mut session, Duration::from_secs(4), |s| {
            s.core.ephemeral.reports.len() == 2
        }),
        "turn 4 after re-enable should emit 2nd report, got {}",
        session.core.ephemeral.reports.len()
    );
    assert!(session.core.ephemeral.reports[1]
        .body_text
        .contains("第四轮实时播报"));

    session.shutdown();
}

#[test]
fn dsh_watcher_surfaces_failed_without_ready_when_node_helper_is_missing() {
    let temp = TempDirGuard::new("dsh-missing-node");
    let dsh_dir = temp.path.join("dsh-sessions");
    let missing_node = temp.path.join("nonexistent-node");
    fs::create_dir_all(&dsh_dir).expect("create dsh sessions dir");

    let mut core = CoreState::default();
    let _ = sonori_domain::set_platform_enabled(
        "deepseek-harness",
        true,
        &mut core.settings.preferences,
    );
    let runtime = AsyncResidentRuntime::start_with_roots(
        AsyncResidentRuntimeConfig {
            is_isolated: true,
            hook_port: None,
            hook_token_file: None,
            data_directory: None,
            preview_mode: false,
            source_preferences: core.settings.preferences.clone(),
        },
        SourceRootsOverride {
            dsh_sessions_dir: Some(dsh_dir),
            dsh_node_bin: Some(missing_node),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(core, runtime, None);
    let mut saw_ready = false;
    let failed = wait_until(&mut session, Duration::from_secs(5), |s| {
        if s.source_states.get("deepseek-harness") == Some(&SourceRunState::Ready) {
            saw_ready = true;
        }
        matches!(
            s.source_states.get("deepseek-harness"),
            Some(SourceRunState::Failed { .. })
        )
    });
    assert!(
        failed,
        "missing dsh node helper must transition to Failed, got {:?}",
        session.source_states.get("deepseek-harness")
    );
    assert!(!saw_ready, "must never enter Ready when node helper fails");
    assert!(
        session.last_error.is_some(),
        "missing dsh node helper must populate session.last_error"
    );
    session.shutdown();
}
