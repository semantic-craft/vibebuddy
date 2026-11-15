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
            auto_check_updates: true,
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
            auto_check_updates: true,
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

#[test]
fn dsh_watcher_recovers_from_failed_to_ready_when_helper_appears() {
    use std::os::unix::fs::PermissionsExt;
    let temp = TempDirGuard::new("dsh-recover");
    let dsh_dir = temp.path.join("dsh-sessions");
    let delayed_node = temp.path.join("delayed-node");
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
            auto_check_updates: true,
        },
        SourceRootsOverride {
            dsh_sessions_dir: Some(dsh_dir.clone()),
            dsh_node_bin: Some(delayed_node.clone()),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(core, runtime, None);
    assert!(
        wait_until(&mut session, Duration::from_secs(5), |s| matches!(
            s.source_states.get("deepseek-harness"),
            Some(SourceRunState::Failed { .. })
        )),
        "expected initial Failed"
    );

    let script = format!("#!/bin/sh\nexec \"{DEFAULT_DSH_NODE_BIN}\" \"$@\"\n");
    fs::write(&delayed_node, script).expect("write node wrapper");
    fs::set_permissions(&delayed_node, fs::Permissions::from_mode(0o755))
        .expect("chmod node wrapper");
    fs::write(dsh_dir.join("wake.tmp"), b"wake").expect("touch sessions dir");

    assert!(
        wait_until(&mut session, Duration::from_secs(5), |s| {
            s.source_states.get("deepseek-harness") == Some(&SourceRunState::Ready)
        }),
        "expected recovery from Failed to Ready, got {:?}",
        session.source_states.get("deepseek-harness")
    );
    assert_eq!(session.last_error, None);

    let mut bytes = header_frame("sess-recovered", "/tmp/work/sonori-recover");
    bytes.extend_from_slice(&turn_frame(1, now_ms() + 1_000, "恢复监听后的首轮播报。"));
    fs::write(dsh_dir.join("rec.v4.jsonl.zstd"), bytes).expect("write session after recovery");
    assert!(
        wait_until(&mut session, Duration::from_secs(4), |s| {
            s.core.ephemeral.reports.len() == 1
        }),
        "recovered watcher must ingest new session"
    );
    assert!(session.core.ephemeral.reports[0]
        .body_text
        .contains("恢复监听后的首轮播报"));
    session.shutdown();
}

#[test]
fn dsh_watcher_respawns_mid_batch_without_losing_events() {
    use std::os::unix::fs::PermissionsExt;
    let temp = TempDirGuard::new("dsh-respawn");
    let dsh_dir = temp.path.join("dsh-sessions");
    fs::create_dir_all(&dsh_dir).expect("create dsh sessions dir");
    let marker = temp.path.join("crashed-once");
    let wrapper = temp.path.join("crash-once-node");
    let script = format!(
        "#!/bin/sh\n\
        if [ -f \"{}\" ]; then exec \"{}\" \"$@\"; fi\n\
        touch \"{}\"\n\
        exec \"{}\" -e \"const z=require('node:zlib'),M=16*1024*1024;process.stdout.write(Buffer.from('DSHZ'));let b=Buffer.alloc(0),c=0;process.stdin.on('data',d=>{{b=b.length?Buffer.concat([b,d]):d;while(b.length>=4){{const n=b.readUInt32LE(0);if(b.length<4+n)break;const f=b.subarray(4,4+n);b=b.subarray(4+n);if(++c>=3)process.exit(1);const o=z.zstdDecompressSync(f,{{maxOutputLength:M}});const h=Buffer.allocUnsafe(5);h[0]=0;h.writeUInt32LE(o.length,1);process.stdout.write(h);if(o.length)process.stdout.write(o);}}}});\"\n",
        marker.display(),
        DEFAULT_DSH_NODE_BIN,
        marker.display(),
        DEFAULT_DSH_NODE_BIN
    );
    fs::write(&wrapper, script).expect("write crash-once wrapper");
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755))
        .expect("chmod crash-once wrapper");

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
            auto_check_updates: true,
        },
        SourceRootsOverride {
            dsh_sessions_dir: Some(dsh_dir.clone()),
            dsh_node_bin: Some(wrapper),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(core, runtime, None);
    assert!(
        wait_until(&mut session, Duration::from_secs(5), |s| {
            s.source_states.get("deepseek-harness") == Some(&SourceRunState::Ready)
        }),
        "expected Ready"
    );

    let mut payload = header_frame("sess-crash-respawn", "/tmp/work/sonori-respawn");
    payload.extend_from_slice(&turn_frame(1, now_ms() + 1_000, "崩溃前第一帧必须保留。"));
    payload.extend_from_slice(&turn_frame(2, now_ms() + 2_000, "重启后第二帧也要到达。"));
    fs::write(dsh_dir.join("multi.v4.jsonl.zstd"), payload).expect("write multi-frame session");

    assert!(
        wait_until(&mut session, Duration::from_secs(6), |s| {
            s.core.ephemeral.reports.len() == 2
        }),
        "expected both frames after mid-batch respawn, got {}",
        session.core.ephemeral.reports.len()
    );
    assert!(marker.exists());
    assert!(session.core.ephemeral.reports[0]
        .body_text
        .contains("崩溃前第一帧必须保留"));
    assert!(session.core.ephemeral.reports[1]
        .body_text
        .contains("重启后第二帧也要到达"));
    assert_eq!(
        session.source_states.get("deepseek-harness"),
        Some(&SourceRunState::Ready)
    );
    session.shutdown();
}

#[test]
fn dsh_watcher_emits_after_atomic_rename_same_or_larger_inode() {
    use std::os::unix::fs::MetadataExt;
    let temp = TempDirGuard::new("dsh-atomic-rename");
    let dsh_dir = temp.path.join("dsh-sessions");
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
            auto_check_updates: true,
        },
        SourceRootsOverride {
            dsh_sessions_dir: Some(dsh_dir.clone()),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(core, runtime, None);
    assert!(
        wait_until(&mut session, Duration::from_secs(5), |s| {
            s.source_states.get("deepseek-harness") == Some(&SourceRunState::Ready)
        }),
        "expected Ready"
    );

    let target_path = dsh_dir.join("atomic.v4.jsonl.zstd");
    let mut first = header_frame("sess-atomic-1", "/tmp/work/sonori-atomic");
    first.extend_from_slice(&turn_frame(1, now_ms() + 1_000, "原子替换前的第一份文件。"));
    fs::write(&target_path, &first).expect("write initial post-baseline file");
    assert!(
        wait_until(&mut session, Duration::from_secs(4), |s| {
            s.core.ephemeral.reports.len() == 1
        }),
        "expected initial post-baseline turn"
    );
    let old_ino = fs::metadata(&target_path).expect("old meta").ino();

    let stage_path = temp.path.join("stage.v4.jsonl.zstd");
    let mut second = header_frame("sess-atomic-2", "/tmp/work/sonori-atomic");
    second.extend_from_slice(&turn_frame(1, now_ms() + 2_000, "原子重命名换新节点后的新会话。"));
    while second.len() < first.len() {
        second.extend_from_slice(&turn_frame(2, now_ms() + 3_000, "补充帧以保证体积不小于原文件。"));
    }
    fs::write(&stage_path, &second).expect("write stage file");
    fs::rename(&stage_path, &target_path).expect("atomic rename over existing path");
    let new_ino = fs::metadata(&target_path).expect("new meta").ino();
    assert_ne!(old_ino, new_ino);

    assert!(
        wait_until(&mut session, Duration::from_secs(4), |s| {
            s.core.ephemeral.reports.len() >= 2
        }),
        "atomic rename with new inode must ingest replaced file, got {}",
        session.core.ephemeral.reports.len()
    );
    assert!(session
        .core
        .ephemeral
        .reports
        .iter()
        .any(|r| r.body_text.contains("原子重命名换新节点后的新会话")));
    session.shutdown();
}
