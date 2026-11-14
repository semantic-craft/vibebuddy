#![cfg(target_os = "macos")]

use sonori_app::{CliArgs, RuntimeEvent, SourceRootsOverride, SourceRunState};
use sonori_contract::{IngestEvent, OnboardingHookState, PlatformLink, SpeakerIdentity, UserIntent};
use sonori_host_api::{apply_host_intent, project_workbench, HostIntentEnvelope, HostRuntimeCore};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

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
    let deadline = Instant::now() + timeout;
    loop {
        let _ = host.poll_and_advance();
        if pred(host) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn host_projection_truthfully_tracks_missing_ready_and_disabled_sources() {
    let temp = TempDirGuard::new("host-source-proj");
    let grok_dir = temp.path.join("sand-client-persistence");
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
            grok_bot_dir: Some(grok_dir.clone()),
            ..Default::default()
        },
    )
    .expect("create host runtime with roots");

    host.session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "grok-bot".to_string(),
        enabled: true,
    });

    let starting_snap = project_workbench(&host);
    let starting_setting = starting_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "grok-bot")
        .expect("grok starting setting");
    let starting_lineup = starting_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "grok-bot")
        .expect("grok starting lineup");
    let starting_evidence = starting_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "grok-bot")
        .expect("grok starting evidence");
    assert_eq!(starting_setting.link, PlatformLink::Unlinked);
    assert_eq!(starting_lineup.link, PlatformLink::Unlinked);
    assert_eq!(starting_setting.link_label, "正在启动本机监听 · 等待首条回报");
    assert_eq!(starting_lineup.link_label, starting_setting.link_label);
    assert_eq!(starting_evidence.health_status, "正在启动");

    assert!(
        poll_until(&mut host, Duration::from_secs(3), |h| {
            matches!(
                h.session.source_state("grok-bot"),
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
        .find(|p| p.id == "grok-bot")
        .expect("grok setting row");
    let missing_lineup = missing_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "grok-bot")
        .expect("grok lineup row");
    let missing_evidence = missing_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "grok-bot")
        .expect("grok evidence row");
    let missing_onboarding = missing_snap
        .onboarding
        .sources
        .iter()
        .find(|p| p.platform_id == "grok-bot")
        .expect("grok onboarding row");

    assert_eq!(missing_setting.link, PlatformLink::Unlinked);
    assert_eq!(missing_lineup.link, PlatformLink::Unlinked);
    assert_eq!(missing_setting.link_label, missing_lineup.link_label);
    assert_eq!(missing_evidence.link, PlatformLink::Unlinked);
    assert_eq!(missing_evidence.health_status, "缓存目录不存在");
    assert_eq!(missing_onboarding.hook_state, OnboardingHookState::Missing);
    assert_eq!(
        missing_snap.settings.status.last_error.as_deref(),
        Some("缓存目录不存在")
    );

    apply_host_intent(
        &mut host,
        HostIntentEnvelope::Contract(UserIntent::SetPlatformEnabled {
            platform_id: "grok-bot".to_string(),
            enabled: true,
        }),
    );
    assert!(matches!(
        host.session.source_state("grok-bot"),
        Some(SourceRunState::MissingSource { .. })
    ));
    assert_eq!(
        project_workbench(&host).settings.status.last_error.as_deref(),
        Some("缓存目录不存在")
    );

    fs::create_dir_all(&grok_dir).expect("create grok dir");
    assert!(
        poll_until(&mut host, Duration::from_secs(3), |h| {
            h.session.source_state("grok-bot") == Some(&SourceRunState::Ready)
        }),
        "expected Ready state once dir exists"
    );

    let ready_snap = project_workbench(&host);
    let ready_setting = ready_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "grok-bot")
        .expect("grok setting row");
    let ready_lineup = ready_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "grok-bot")
        .expect("grok lineup row");
    let ready_evidence = ready_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "grok-bot")
        .expect("grok evidence row");

    assert_eq!(ready_setting.link, PlatformLink::Watching);
    assert_eq!(ready_lineup.link, PlatformLink::Watching);
    assert_eq!(ready_setting.link_label, ready_lineup.link_label);
    assert_eq!(ready_evidence.link, PlatformLink::Watching);
    assert_eq!(ready_evidence.health_status, "正常");
    assert_eq!(ready_snap.settings.status.last_error, None);

    let ready_epoch = host.session.runtime.source_epoch("grok-bot");
    host.session.apply_runtime_event(
        RuntimeEvent::SourceStatusUpdated {
            platform_id: "grok-bot".to_string(),
            epoch: ready_epoch.saturating_sub(1),
            state: SourceRunState::Failed {
                detail: "stale failure".to_string(),
            },
        },
        0,
    );
    host.session.apply_runtime_event(
        RuntimeEvent::SourceIngest {
            platform_id: "grok-bot".to_string(),
            epoch: ready_epoch.saturating_sub(1),
            events: vec![IngestEvent {
                report_id: "grok-bot:stale-proj".to_string(),
                agent: SpeakerIdentity {
                    source: "grok-bot".to_string(),
                    session_id: "bot:alpha".to_string(),
                },
                is_opening: false,
                body_text: "stale".to_string(),
                task_context: None,
                locator: None,
                occurred_at_secs: 1,
                received_at_secs: 1,
                source_time_unknown: false,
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
        .find(|p| p.id == "grok-bot")
        .expect("grok row");
    assert_eq!(after_stale_setting.link, PlatformLink::Watching);
    assert_eq!(after_stale.settings.status.last_error, None);
    assert!(host.session.core.ephemeral.reports.is_empty());

    apply_host_intent(
        &mut host,
        HostIntentEnvelope::Contract(UserIntent::SetPlatformEnabled {
            platform_id: "grok-bot".to_string(),
            enabled: false,
        }),
    );
    let disabled_snap = project_workbench(&host);
    let disabled_setting = disabled_snap
        .settings
        .platforms
        .items
        .iter()
        .find(|p| p.id == "grok-bot")
        .expect("grok setting row");
    let disabled_lineup = disabled_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "grok-bot")
        .expect("grok lineup row");
    let disabled_evidence = disabled_snap
        .settings
        .status
        .platform_evidence
        .iter()
        .find(|p| p.platform_id == "grok-bot")
        .expect("grok evidence row");

    assert_eq!(disabled_setting.link, PlatformLink::TurnedOff);
    assert_eq!(disabled_lineup.link, PlatformLink::TurnedOff);
    assert_eq!(disabled_evidence.health_status, "待接入");
    assert_eq!(disabled_snap.settings.status.last_error, None);

    host.session.shutdown();
}

#[test]
fn host_projection_truthfully_tracks_dsh_missing_failed_helper_and_disabled() {
    let temp = TempDirGuard::new("host-dsh-proj");
    let dsh_dir = temp.path.join("dsh-sessions");
    let missing_node = temp.path.join("no-such-node");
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
            dsh_node_bin: Some(missing_node),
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

    fs::create_dir_all(&dsh_dir).expect("create dsh dir");
    assert!(
        poll_until(&mut host, Duration::from_secs(5), |h| matches!(
            h.session.source_state("deepseek-harness"),
            Some(SourceRunState::Failed { .. })
        )),
        "expected Failed when dsh_node_bin is missing, got {:?}",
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
        .is_some_and(|e| e.contains("解压运行时")));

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
