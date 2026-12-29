use crate::bootstrap::StateBootstrap;
use crate::cli::CliArgs;
use crate::lifecycle::LifecycleManager;
use crate::runtime::{AsyncResidentRuntime, AsyncResidentRuntimeConfig, RuntimeCommand, RuntimeEvent};
use crate::session::LiveHostSession;
use crate::smoke::{SmokeReport, SmokeRunner};
use serde::Deserialize;
use sonori_contract::{SpeakerIdentity, VoiceProvider};
use sonori_domain::{set_platform_enabled, CoreState, DomainSettings};
use sonori_macos_sys::{poll::poll_until, MacosHttpClient};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct GoldenSmokeFile {
    required_smoke_checks: Vec<String>,
}

#[test]
fn cli_args_parses_all_verification_and_preview_flags() {
    let parsed = CliArgs::parse_from([
        "sonori-rust",
        "--ui-smoke-test",
        "--lineup-preview",
        "--qa-lifetime-seconds",
        "120",
        "--open-settings",
        "--open-menu-panel",
        "--data-directory",
        "/tmp/custom-data",
        "--hook-port",
        "19876",
    ])
    .expect("parse cli args");
    assert!(parsed.ui_smoke_test);
    assert!(parsed.lineup_preview);
    assert!(parsed.open_settings);
    assert!(parsed.open_menu_panel);
    assert_eq!(parsed.qa_lifetime_seconds, Some(120));
    assert_eq!(
        parsed.data_directory.as_deref(),
        Some(Path::new("/tmp/custom-data"))
    );
    assert_eq!(parsed.hook_port, Some(19876));
    assert_eq!(parsed.hold_duration(), Some(Duration::from_secs(120)));

    let one_shot = CliArgs::parse_from(["sonori-rust", "--ui-smoke-test"]).unwrap();
    assert_eq!(one_shot.hold_duration(), None);
    assert_eq!(one_shot.runtime_hold_policy(), None);

    let preview_1800 = CliArgs::parse_from([
        "Sonori",
        "--ui-smoke-test",
        "--lineup-preview",
        "--qa-lifetime-seconds",
        "1800",
    ])
    .unwrap();
    assert_eq!(
        preview_1800.hold_duration(),
        Some(Duration::from_secs(1800))
    );
    let policy = preview_1800.runtime_hold_policy().expect("runtime policy");
    assert_eq!(policy.max_hold, Duration::from_secs(1800));
    assert_eq!(policy.orphan_grace, Duration::from_secs(5));
}

#[test]
fn smoke_runner_passes_all_required_golden_checks() {
    let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
    let golden: GoldenSmokeFile = serde_json::from_str(raw).expect("valid golden json");
    let report = SmokeRunner::execute(4242, "SonoriUISmoke-test");
    assert_eq!(golden.required_smoke_checks.len(), 39);
    for check in &golden.required_smoke_checks {
        assert_eq!(
            report.checks.get(check).map(String::as_str),
            Some("passed"),
            "check {check} did not pass"
        );
    }
    assert_eq!(report.checks.len(), golden.required_smoke_checks.len());
    assert_eq!(
        report.observations.get("settingsAllFourPanelsVerified"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        report.observations.get("platformDetailSharedDrawerVerified"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        report.observations.get("onboardingWizardVerified"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        report.observations.get("settingsPlatformsVerified"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        report.observations.get("onboardingViewSnapshotVerified"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        report.observations.get("asyncRuntimeNonBlockingVerified"),
        Some(&serde_json::Value::Bool(true))
    );
}

#[test]
fn state_bootstrap_round_trips_canonical_domain_settings() {
    let tmp_dir =
        std::env::temp_dir().join(format!("sonori-state-test-{}", std::process::id()));
    fs::create_dir_all(&tmp_dir).unwrap();
    let tmp_path = tmp_dir.join("state.json");

    let mut settings = DomainSettings::default();
    set_platform_enabled("codex", true, &mut settings.preferences);
    set_platform_enabled("antigravity", true, &mut settings.preferences);
    set_platform_enabled("herdr", false, &mut settings.preferences);
    settings
        .platform_defaults
        .insert("codex".to_string(), "openai:marin".to_string());
    settings
        .platform_defaults
        .insert("antigravity".to_string(), "minimax:female-shaonv".to_string());

    let proj_spk = SpeakerIdentity {
        source: "codex".into(),
        session_id: "project:/Users/dev/sonori".into(),
    };
    let mut proj_profile = sonori_contract::SpeakerProfile::new(proj_spk.clone());
    proj_profile.overrides_defaults = true;
    proj_profile.custom_voice = Some("qwen:cherry".into());
    settings.speakers.insert(proj_spk.clone(), proj_profile);
    settings.pinned_speakers.insert(proj_spk.clone());

    StateBootstrap::save_domain_settings_atomically(&tmp_path, &settings)
        .expect("save canonical domain settings");

    let mut core = CoreState::default();
    let loaded = StateBootstrap::load_from_path_if_exists(&tmp_path, &mut core)
        .expect("load domain settings");
    assert!(loaded);

    assert_eq!(core.settings.platform_defaults, settings.platform_defaults);
    assert_eq!(core.settings.pinned_speakers, settings.pinned_speakers);
    assert_eq!(core.settings.speakers, settings.speakers);

    let snap = core.app_store_snapshot("zh-CN-XiaoxiaoNeural");
    assert!(
        snap.platforms
            .iter()
            .any(|p| p.id == "codex" && p.default_voice_id == "openai:marin"),
        "codex platform entry should reflect Marin default voice"
    );
    assert!(
        snap.speakers
            .iter()
            .any(|s| s.identity == proj_spk && s.is_pinned),
        "project speaker from state.json should appear in CoreState snapshot"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn provider_default_voices_and_token_splitting_cover_all_providers() {
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::EdgeTTS),
        "zh-CN-XiaoxiaoNeural"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Openai),
        "marin"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Minimax),
        "female-shaonv"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Qwen),
        "Cherry"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Doubao),
        "zh_female_vv_uranus_bigtts"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Gemini),
        "Kore"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Deepseek),
        "stella"
    );
    assert_eq!(StateBootstrap::parse_provider_slug("grok"), None);
    assert_eq!(StateBootstrap::parse_provider_slug("xai"), None);
    assert_eq!(StateBootstrap::parse_provider_slug("mimo"), None);
    assert_eq!(StateBootstrap::parse_provider_slug("xiaomi"), None);
    assert_eq!(
        StateBootstrap::voice_display_name_for_token("openai:marin"),
        "Marin"
    );
    assert_eq!(
        StateBootstrap::voice_display_name_for_token("zh-CN-XiaoxiaoNeural"),
        "晓晓"
    );
}

#[test]
fn async_resident_runtime_processes_loopback_hook_and_synthesis_off_thread() {
    let tmp_dir =
        std::env::temp_dir().join(format!("sonori-rt-test-{}", std::process::id()));
    fs::create_dir_all(&tmp_dir).unwrap();
    let token_path = tmp_dir.join("hook-token");
    fs::write(&token_path, "test-secret-token\n").unwrap();

    let mut rt = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: Some(0),
        hook_token_file: Some(token_path),
        data_directory: Some(tmp_dir.clone()),
        preview_mode: true,
        source_preferences: sonori_contract::SourcePreferences::default(),
        auto_check_updates: true,
    });
    let port = rt.bound_hook_port().expect("ephemeral hook port bound");

    let payload = r#"{"hook_event_name":"Stop","session_id":"sess-rt-1","turn_id":"turn-rt-1","cwd":"/Users/dev/sonori","last_assistant_message":"后台运行时收到回报。"}"#.as_bytes();
    let url = format!("http://127.0.0.1:{port}/hook?agent=codex&event=Stop");
    let headers = vec![
        (
            "Authorization".to_string(),
            "Bearer test-secret-token".to_string(),
        ),
        ("Content-Type".to_string(), "application/json".to_string()),
    ];
    let (status, _, _) =
        MacosHttpClient::execute(&url, "POST", &headers, payload, 3.0).expect("post hook");
    assert_eq!(status, 201);

    let mut ingested = Vec::new();
    assert!(poll_until(rt.event_wakeup_fd().unwrap(), Duration::from_millis(500), || {
        for ev in rt.drain_events() {
            if let RuntimeEvent::HookIngest(events) = ev {
                ingested.extend(events);
            }
        }
        !ingested.is_empty()
    }));
    assert_eq!(ingested.len(), 1);
    assert_eq!(ingested[0].agent.source, "codex");
    assert_eq!(ingested[0].body_text, "后台运行时收到回报。");

    rt.shutdown();
    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn runtime_hook_authentication_uses_only_current_configured_file_tokens() {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let tmp_dir =
        std::env::temp_dir().join(format!("sonori-hook-auth-{}", std::process::id()));
    fs::create_dir_all(&tmp_dir).unwrap();
    let token_path = tmp_dir.join("explicit-token");
    fs::write(&token_path, "dummy-original-token\n").unwrap();

    let mut rt = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: Some(0),
        hook_token_file: Some(token_path.clone()),
        data_directory: Some(tmp_dir.clone()),
        preview_mode: true,
        source_preferences: sonori_contract::SourcePreferences::default(),
        auto_check_updates: true,
    });
    let port = rt.bound_hook_port().expect("ephemeral loopback hook port");
    let post_hook = |token: &str, turn_id: &str| {
        let body = format!(
            r#"{{"hook_event_name":"Stop","session_id":"dummy-auth-session","turn_id":"{turn_id}","last_assistant_message":"Dummy hook report."}}"#
        );
        let request = format!(
            "POST /hook?agent=codex&event=Stop HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        client
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        client.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        response
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap()
    };

    let mut statuses = vec![
        post_hook("dummy-original-token", "configured"),
        post_hook("sonori-local-token", "public-fallback"),
    ];
    fs::write(&token_path, "dummy-replacement-token\n").unwrap();
    statuses.push(post_hook("dummy-original-token", "replaced"));
    statuses.push(post_hook("dummy-replacement-token", "replacement"));
    fs::remove_file(&token_path).unwrap();
    statuses.push(post_hook("dummy-replacement-token", "removed"));
    fs::write(&token_path, "dummy-replacement-token\n").unwrap();
    statuses.push(post_hook("dummy-replacement-token", "restored"));
    fs::write(&token_path, " \n").unwrap();
    statuses.push(post_hook("dummy-replacement-token", "empty"));

    rt.shutdown();
    fs::remove_dir_all(&tmp_dir).unwrap();
    assert_eq!(statuses, [201, 401, 401, 201, 401, 201, 401]);
}

#[test]
fn one_shot_and_bounded_hold_lifecycle_clean_up_isolated_session() {
    let test_tmp =
        std::env::temp_dir().join(format!("sonori-lifecycle-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&test_tmp);
    fs::create_dir_all(&test_tmp).unwrap();

    let one_shot = CliArgs::parse_from(["sonori-rust", "--ui-smoke-test"]).unwrap();
    LifecycleManager::run_with_temp_root(&one_shot, &test_tmp)
        .expect("run one-shot smoke lifecycle");

    let smoke_files: Vec<PathBuf> = fs::read_dir(&test_tmp)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("sonori-smoke-") && n.ends_with(".json"))
                .unwrap_or(false)
        })
        .collect();
    assert_eq!(smoke_files.len(), 1);
    let report_raw = fs::read_to_string(&smoke_files[0]).unwrap();
    let report: SmokeReport = serde_json::from_str(&report_raw).unwrap();
    assert_eq!(report.checks.len(), 39);
    assert!(report.checks.values().all(|v| v == "passed"));

    let leftover_sessions: Vec<PathBuf> = fs::read_dir(&test_tmp)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("SonoriUISmoke-"))
                .unwrap_or(false)
        })
        .collect();
    assert!(
        leftover_sessions.is_empty(),
        "one-shot smoke must clean up SonoriUISmoke-* directory"
    );

    let _ = fs::remove_dir_all(&test_tmp);
}

#[test]
fn live_host_session_silent_bulletin_bypasses_tts_and_runs_isolated_focus() {
    use sonori_contract::CoreReducer;
    let mut core = sonori_domain::CoreState::default();
    sonori_domain::set_platform_enabled("codex", true, &mut core.settings.preferences);
    let rt = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
        auto_check_updates: true,
    });
    let mut session = LiveHostSession::new(core, rt, None);
    session.apply_user_intent(sonori_contract::UserIntent::SetBroadcastMode {
        mode: sonori_contract::BroadcastMode::SilentBulletin,
    });

    let key = sonori_contract::ConversationKey::new("codex", "sess-live-1");
    let effects = session.core.apply(
        sonori_contract::DomainCommand::ingest(sonori_contract::IngestEvent {
            report_id: "rep-live-1".to_string(),
            agent: sonori_contract::SpeakerIdentity {
                source: "codex".to_string(),
                session_id: "project:/Users/dev/sonori".to_string(),
            },
            is_opening: false,
            body_text: "完成静默运行闭环验证。".to_string(),
            task_context: None,
            locator: Some(sonori_contract::SessionLocator {
                conversation_key: key.clone(),
                thread_id: Some("sess-live-1".to_string()),
                ..Default::default()
            }),
            occurred_at_secs: 1_700_001_000,
            received_at_secs: 1_700_001_000,
            source_time_unknown: false,
            prepared_status: false,
        }),
        1_700_001_000,
    );
    session.apply_domain_effects(effects);
    assert!(!session.machine.capsule_snapshot().is_visible);
    assert!(session.core.ephemeral.queued_report_ids.is_empty());

    session.apply_user_intent(sonori_contract::UserIntent::ActivateBulletinSlip {
        conversation_key: key.clone(),
    });
    assert!(poll_until(session.runtime.event_wakeup_fd().unwrap(), Duration::from_millis(250), || {
        let mut focused = false;
        for event in session.runtime.drain_events() {
            if let RuntimeEvent::SessionFocusFinished { conversation_key, failure } = &event {
                assert_eq!(conversation_key, &key);
                assert!(failure.is_none());
                focused = true;
            }
            session.apply_runtime_event(event, 1_700_001_000);
        }
        focused
    }));
    assert_eq!(session.core.ephemeral.bulletin_board.entries.len(), 1);
    assert_eq!(
        session.core.ephemeral.bulletin_board.entries[0].read_state,
        sonori_contract::SlipReadState::Visited
    );
    assert_eq!(
        session.core.ephemeral.bulletin_board.entries[0].last_jump_failure,
        None
    );
    session.shutdown();
}

#[test]
fn install_hook_intent_writes_real_script_and_live_platform_toggle_admits_hooks() {
    let tmp = std::env::temp_dir().join(format!("sonori-live-hook-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let core = sonori_domain::CoreState::default();
    let rt = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: Some(0),
        hook_token_file: None,
        data_directory: Some(tmp.clone()),
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
        auto_check_updates: true,
    });
    let port = rt.bound_hook_port().expect("ephemeral hook port");
    let mut session = LiveHostSession::new(core, rt, None);

    session.apply_user_intent(sonori_contract::UserIntent::SetBroadcastMode {
        mode: sonori_contract::BroadcastMode::SilentBulletin,
    });
    session.apply_user_intent(sonori_contract::UserIntent::SetPlatformEnabled {
        platform_id: "codex".to_string(),
        enabled: true,
    });
    session.apply_user_intent(sonori_contract::UserIntent::InstallPlatformHook {
        platform_id: "codex".to_string(),
    });

    let script_path = tmp.join("Library/Application Support/VibeBuddy/bin/vibebuddy-hook.sh");
    let token_path = tmp.join("Library/Application Support/VibeBuddy/hook-token");
    assert!(script_path.is_file());
    assert!(token_path.is_file());

    let mut child = std::process::Command::new("bash")
        .arg(&script_path)
        .args(["codex", "Stop"])
        .env("SONORI_HOOK_PORT", port.to_string())
        .env("SONORI_HOOK_TOKEN_FILE", &token_path)
        .env("TERM_PROGRAM", "ghostty")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(r#"{"hook_event_name":"Stop","session_id":"live-toggle-1","turn_id":"t1","cwd":"/Users/dev/sonori","last_assistant_message":"热启用平台后直接送达成功。"}"#.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.stdout, b"{}\n");

    assert!(poll_until(session.runtime.event_wakeup_fd().unwrap(), Duration::from_millis(500), || {
        session.drain_runtime_events() && !session.core.ephemeral.bulletin_board.entries.is_empty()
    }));
    assert_eq!(session.core.ephemeral.bulletin_board.entries.len(), 1);
    assert_eq!(
        session.core.ephemeral.bulletin_board.entries[0].locator.term_program.as_deref(),
        Some("ghostty")
    );
    session.shutdown();
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn openai_summary_defaults_fallback_resolution_and_dev_env_gate_behave_deterministically() {
    use crate::credentials::collect_dev_env_provider_secrets;
    use crate::editorial::resolve_effective_summary_credentials;
    use sonori_contract::{SummaryForm, SummaryProvider, UserIntent};
    use sonori_macos_sys::VerificationRuntime;
    use std::collections::BTreeMap;

    let default_json = serde_json::to_string(&DomainSettings::default()).unwrap();
    assert!(!default_json.contains("summaryProvider"));
    assert!(!default_json.contains("summaryForm"));

    let tmp_dir = std::env::temp_dir().join(format!("sonori-sum-pref-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).unwrap();
    let state_path = tmp_dir.join("state.json");

    let core = CoreState::default();
    let rt = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
        auto_check_updates: true,
    });
    let mut session = LiveHostSession::new(core, rt, Some(state_path.clone()));
    assert_eq!(session.core.settings.summary_provider(), SummaryProvider::Openai);
    assert_eq!(session.core.settings.summary_form(), SummaryForm::Short);

    session.apply_user_intent(UserIntent::SelectSummaryProvider {
        provider: SummaryProvider::Deepseek,
    });
    session.apply_user_intent(UserIntent::SelectSummaryForm {
        form: SummaryForm::Standard,
    });
    session.shutdown();

    let mut reloaded = CoreState::default();
    assert!(StateBootstrap::load_from_path_if_exists(&state_path, &mut reloaded).unwrap());
    assert_eq!(reloaded.settings.summary_provider, Some(SummaryProvider::Deepseek));
    assert_eq!(reloaded.settings.summary_form, Some(SummaryForm::Standard));
    let _ = fs::remove_dir_all(&tmp_dir);

    let mut cache = BTreeMap::new();
    cache.insert(VoiceProvider::Openai, "sk-openai-connected".to_string());
    assert_eq!(
        resolve_effective_summary_credentials(SummaryProvider::Gemini, &cache),
        Some((SummaryProvider::Openai, "sk-openai-connected".to_string()))
    );
    cache.insert(VoiceProvider::Gemini, "gm-preferred".to_string());
    assert_eq!(
        resolve_effective_summary_credentials(SummaryProvider::Gemini, &cache),
        Some((SummaryProvider::Gemini, "gm-preferred".to_string()))
    );

    let mut env = BTreeMap::new();
    env.insert("SONORI_ALLOW_DEV_ENV_CREDENTIALS".into(), "1".into());
    env.insert("SONORI_DEVELOPMENT_CREDENTIALS".into(), "1".into());
    env.insert("OPENAI_API_KEY".into(), "sk-dev-fixture".into());
    let dev_rt = VerificationRuntime::detect(&[], &env, false);
    let seeded = collect_dev_env_provider_secrets(&dev_rt, &env).expect("dev env enabled");
    assert_eq!(
        seeded.get(&VoiceProvider::Openai).map(String::as_str),
        Some("sk-dev-fixture")
    );
    let smoke_rt = VerificationRuntime::detect(&["--ui-smoke-test".into()], &env, false);
    assert!(collect_dev_env_provider_secrets(&smoke_rt, &env).is_none());
}

#[test]
fn runtime_wakeup_fd_becomes_readable_on_event_and_clears_on_drain() {
    let mut rt = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        preview_mode: true,
        ..Default::default()
    });
    let fd = rt.event_wakeup_fd().expect("wakeup fd available");
    let initial_poll = sonori_macos_sys::poll_fds(
        &[sonori_macos_sys::PollInterest { fd, read: true, write: false }],
        0,
    ).expect("poll wakeup fd");
    assert!(!initial_poll[0].readable);

    rt.dispatch(RuntimeCommand::SaveProviderSecret {
        provider: VoiceProvider::Openai,
        secret: "sk-wake-test".to_string(),
    });

    let polled = sonori_macos_sys::poll_fds(
        &[sonori_macos_sys::PollInterest { fd, read: true, write: false }],
        1000,
    ).expect("poll wakeup fd after dispatch");
    assert!(polled[0].readable);

    let events = rt.drain_events();
    assert!(!events.is_empty());

    let drained_poll = sonori_macos_sys::poll_fds(
        &[sonori_macos_sys::PollInterest { fd, read: true, write: false }],
        0,
    ).expect("poll wakeup fd after drain");
    assert!(!drained_poll[0].readable);

    rt.shutdown();
}
