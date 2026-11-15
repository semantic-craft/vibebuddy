#![cfg(target_os = "macos")]

use serde_json::json;
use sonori_app::{
    AsyncResidentRuntime, AsyncResidentRuntimeConfig, LiveHostSession, RuntimeEvent,
    SourceRootsOverride, SourceRunState,
};
use sonori_contract::{IngestEvent, SpeakerIdentity, UserIntent};
use sonori_domain::CoreState;
use sonori_ingest::{encode_grok_bot_blob_filename, GrokBotBlobKind};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn roster_bytes(bot_id: &str, name: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "value": {
            "rows": [
                {
                    "id": bot_id,
                    "name": name,
                    "isGroup": false
                }
            ]
        }
    }))
    .expect("serialize roster blob")
}

fn transcript_bytes(bot_id: &str, entries: Vec<(i64, i64, &str)>) -> Vec<u8> {
    let items: Vec<_> = entries
        .into_iter()
        .map(|(seq, ts_ms, text)| {
            json!({
                "id": format!("msg-{seq}"),
                "seq": seq,
                "timestampMs": ts_ms,
                "kind": "send-message",
                "deliverTo": null,
                "author": { "id": bot_id },
                "message": { "type": "text", "content": text }
            })
        })
        .collect();
    serde_json::to_vec(&json!({
        "value": {
            "entries": items
        }
    }))
    .expect("serialize transcript blob")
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

#[test]
fn resident_grok_enable_disable_rebaseline() {
    let temp = TempDirGuard::new("grok-runtime");
    let grok_dir = temp.path.join("sand-client-persistence");

    let account = "sand.client.slice.account.acct-main";
    let bot = "bot-alpha";
    let roster_name = encode_grok_bot_blob_filename(&GrokBotBlobKind::Roster {
        account: account.to_string(),
    });
    let transcript_name = encode_grok_bot_blob_filename(&GrokBotBlobKind::Transcript {
        account: account.to_string(),
        bot: bot.to_string(),
    });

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
            grok_bot_dir: Some(grok_dir.clone()),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(CoreState::default(), runtime, None);
    assert_eq!(
        session.source_states.get("grok-bot"),
        Some(&SourceRunState::Disabled)
    );

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "grok-bot".to_string(),
        enabled: true,
    });

    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            matches!(
                s.source_states.get("grok-bot"),
                Some(SourceRunState::MissingSource { .. })
            )
        }),
        "expected MissingSource when directory does not exist, got {:?}",
        session.source_states.get("grok-bot")
    );
    assert!(session.last_error.is_some());

    fs::create_dir_all(&grok_dir).expect("create sand-client-persistence");
    let historical_ts = now_ms() - 60_000;
    fs::write(grok_dir.join(&roster_name), roster_bytes(bot, "Alpha Bot"))
        .expect("write initial roster");
    fs::write(
        grok_dir.join(&transcript_name),
        transcript_bytes(bot, vec![(1, historical_ts, "historical seq 1")]),
    )
    .expect("write historical seq 1");

    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            s.source_states.get("grok-bot") == Some(&SourceRunState::Ready)
        }),
        "expected Ready after target directory appeared, got {:?}",
        session.source_states.get("grok-bot")
    );
    assert!(
        session.core.ephemeral.reports.is_empty(),
        "historical seq=1 must not replay"
    );
    assert_eq!(session.last_error, None);

    let seq2_ts = now_ms() + 1_000;
    fs::write(
        grok_dir.join(&transcript_name),
        transcript_bytes(
            bot,
            vec![
                (1, historical_ts, "historical seq 1"),
                (2, seq2_ts, "live seq 2"),
            ],
        ),
    )
    .expect("append seq 2");

    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            s.core.ephemeral.reports.len() == 1
        }),
        "timed out waiting for FSEvents seq=2 ingestion"
    );
    thread::sleep(Duration::from_millis(200));
    let _ = session.drain_runtime_events();
    assert_eq!(session.core.ephemeral.reports.len(), 1);
    assert_eq!(session.core.ephemeral.reports[0].agent.source, "grok-bot");
    assert_eq!(session.core.ephemeral.reports[0].body_text, "live seq 2");

    let epoch_before_disable = session.runtime.source_epoch("grok-bot");
    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "grok-bot".to_string(),
        enabled: false,
    });
    assert_eq!(
        session.source_states.get("grok-bot"),
        Some(&SourceRunState::Disabled)
    );
    assert_eq!(session.last_error, None);

    let stale_event = IngestEvent {
        report_id: "grok-bot:stale-epoch".to_string(),
        agent: SpeakerIdentity {
            source: "grok-bot".to_string(),
            session_id: "bot:bot-alpha".to_string(),
        },
        is_opening: false,
        body_text: "stale epoch body".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: now_secs(),
        received_at_secs: now_secs(),
        source_time_unknown: false,
        prepared_status: false,
    };
    session.apply_runtime_event(
        RuntimeEvent::SourceIngest {
            platform_id: "grok-bot".to_string(),
            epoch: epoch_before_disable,
            events: vec![stale_event],
        },
        now_secs(),
    );

    let seq3_ts = now_ms() + 2_000;
    fs::write(
        grok_dir.join(&transcript_name),
        transcript_bytes(
            bot,
            vec![
                (1, historical_ts, "historical seq 1"),
                (2, seq2_ts, "live seq 2"),
                (3, seq3_ts, "disabled seq 3"),
            ],
        ),
    )
    .expect("append seq 3 while disabled");
    thread::sleep(Duration::from_millis(300));
    let _ = session.drain_runtime_events();
    assert_eq!(session.core.ephemeral.reports.len(), 1);
    assert_eq!(
        session.source_states.get("grok-bot"),
        Some(&SourceRunState::Disabled)
    );

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "grok-bot".to_string(),
        enabled: true,
    });
    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            s.source_states.get("grok-bot") == Some(&SourceRunState::Ready)
        }),
        "expected Ready after re-enable, got {:?}",
        session.source_states.get("grok-bot")
    );
    assert_eq!(
        session.core.ephemeral.reports.len(),
        1,
        "seq=3 already on disk must be baselined without replay"
    );

    let seq4_ts = now_ms() + 3_000;
    fs::write(
        grok_dir.join(&transcript_name),
        transcript_bytes(
            bot,
            vec![
                (1, historical_ts, "historical seq 1"),
                (2, seq2_ts, "live seq 2"),
                (3, seq3_ts, "disabled seq 3"),
                (4, seq4_ts, "live seq 4"),
            ],
        ),
    )
    .expect("append seq 4 after re-enable");

    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            s.core.ephemeral.reports.len() == 2
        }),
        "timed out waiting for FSEvents seq=4 ingestion"
    );
    assert_eq!(session.core.ephemeral.reports[1].body_text, "live seq 4");
    assert!(
        !session
            .core
            .ephemeral
            .reports
            .iter()
            .any(|r| r.body_text.contains("seq 3"))
    );

    session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "grok-bot".to_string(),
        enabled: true,
    });
    assert_eq!(
        session.source_states.get("grok-bot"),
        Some(&SourceRunState::Ready)
    );

    session.shutdown();
}

#[test]
fn transcript_before_roster_is_ingested_once_roster_lands() {
    let temp = TempDirGuard::new("grok-roster-order");
    let grok_dir = temp.path.join("sand-client-persistence");
    fs::create_dir_all(&grok_dir).expect("create grok dir");

    let account = "sand.client.slice.account.acct-late";
    let bot = "bot-late";
    let roster_name = encode_grok_bot_blob_filename(&GrokBotBlobKind::Roster {
        account: account.to_string(),
    });
    let transcript_name = encode_grok_bot_blob_filename(&GrokBotBlobKind::Transcript {
        account: account.to_string(),
        bot: bot.to_string(),
    });

    let mut core = CoreState::default();
    let _ = sonori_domain::set_platform_enabled("grok-bot", true, &mut core.settings.preferences);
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
            grok_bot_dir: Some(grok_dir.clone()),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(core, runtime, None);
    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            s.source_states.get("grok-bot") == Some(&SourceRunState::Ready)
        }),
        "expected Ready"
    );

    fs::write(
        grok_dir.join(&transcript_name),
        transcript_bytes(bot, vec![(1, now_ms() + 1_000, "waiting for roster")]),
    )
    .expect("write transcript before roster");
    thread::sleep(Duration::from_millis(250));
    let _ = session.drain_runtime_events();
    assert!(session.core.ephemeral.reports.is_empty());

    fs::write(grok_dir.join(&roster_name), roster_bytes(bot, "Late Bot"))
        .expect("write roster later");
    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            s.core.ephemeral.reports.len() == 1
        }),
        "transcript written before roster must be ingested once roster lands"
    );
    assert_eq!(
        session.core.ephemeral.reports[0].body_text,
        "waiting for roster"
    );
    session.shutdown();
}

#[test]
fn isolated_mode_without_override_and_symlinked_dir_are_hermetic_and_safe() {
    let isolated = AsyncResidentRuntime::start_with_roots(
        AsyncResidentRuntimeConfig {
            is_isolated: true,
            hook_port: None,
            hook_token_file: None,
            data_directory: None,
            preview_mode: false,
            source_preferences: Default::default(),
            auto_check_updates: true,
        },
        SourceRootsOverride::default(),
    );
    assert!(!isolated.manages_source("grok-bot"));
    drop(isolated);

    let temp = TempDirGuard::new("grok-symlink");
    let real_target = temp.path.join("real");
    let link_dir = temp.path.join("sand-client-persistence");
    fs::create_dir_all(&real_target).expect("create real target");
    symlink(&real_target, &link_dir).expect("create symlinked dir");

    let mut core = CoreState::default();
    let _ = sonori_domain::set_platform_enabled("grok-bot", true, &mut core.settings.preferences);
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
            grok_bot_dir: Some(link_dir),
            ..Default::default()
        },
    );
    let mut session = LiveHostSession::new(core, runtime, None);
    assert!(
        wait_until(&mut session, Duration::from_secs(3), |s| {
            matches!(
                s.source_states.get("grok-bot"),
                Some(SourceRunState::Failed { .. })
            )
        }),
        "symlinked cache dir must transition to Failed, got {:?}",
        session.source_states.get("grok-bot")
    );
    assert!(session.core.ephemeral.reports.is_empty());
    session.shutdown();
}
