use crate::bootstrap::StateBootstrap;
use crate::cli::CliArgs;
use crate::lifecycle::LifecycleManager;
use crate::runtime::{AsyncResidentRuntime, AsyncResidentRuntimeConfig, RuntimeEvent};
use crate::session::LiveHostSession;
use crate::smoke::{SmokeReport, SmokeRunner};
use serde::Deserialize;
use sonori_contract::{SpeakerIdentity, VoiceProvider};
use sonori_domain::{set_platform_enabled, CoreState, DomainSettings};
use sonori_macos_sys::MacosHttpClient;
use sonori_ui::UiShellProjection;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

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
    assert_eq!(policy.max_hold, Duration::from_millis(3500));
    assert_eq!(policy.orphan_grace, Duration::from_secs(5));
}

#[test]
fn smoke_runner_passes_all_40_required_golden_checks() {
    let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
    let golden: GoldenSmokeFile = serde_json::from_str(raw).expect("valid golden json");
    let report = SmokeRunner::execute(4242, "SonoriUISmoke-test");
    assert_eq!(golden.required_smoke_checks.len(), 40);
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
        report.observations.get("settingsSixTabsVerified"),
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
fn state_bootstrap_round_trips_canonical_domain_settings_and_populates_lineup() {
    let tmp_dir =
        std::env::temp_dir().join(format!("sonori-state-test-{}", std::process::id()));
    fs::create_dir_all(&tmp_dir).unwrap();
    let tmp_path = tmp_dir.join("state.json");

    let mut settings = DomainSettings::default();
    set_platform_enabled("codex", true, &mut settings.preferences);
    set_platform_enabled("claude-code", true, &mut settings.preferences);
    set_platform_enabled("zcode", true, &mut settings.preferences);
    set_platform_enabled("herdr", false, &mut settings.preferences);
    settings
        .platform_defaults
        .insert("codex".to_string(), "openai:marin".to_string());
    settings
        .platform_defaults
        .insert("claude-code".to_string(), "minimax:female-shaonv".to_string());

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
    let mut shell = UiShellProjection::default();
    let loaded = StateBootstrap::load_from_path_if_exists(&tmp_path, &mut core, &mut shell)
        .expect("load domain settings");
    assert!(loaded);

    assert_eq!(core.settings.platform_defaults, settings.platform_defaults);
    assert_eq!(core.settings.pinned_speakers, settings.pinned_speakers);
    assert_eq!(core.settings.speakers, settings.speakers);

    let populated = shell
        .lineup_preview
        .as_ref()
        .expect("ensure_lineup_populated populates lineup_preview");
    assert!(populated.enabled_platforms.contains("codex"));
    assert!(populated.enabled_platforms.contains("claude-code"));
    assert!(populated.enabled_platforms.contains("zcode"));
    assert!(!populated.enabled_platforms.contains("herdr"));
    assert!(
        populated
            .candidates
            .iter()
            .any(|c| c.identity == SpeakerIdentity::platform_speaker("codex")
                && c.voice_display_name == "Marin"),
        "codex platform speaker should reflect Marin default voice"
    );
    assert!(
        populated
            .candidates
            .iter()
            .any(|c| c.identity == proj_spk
                && c.display_name == "sonori"
                && c.is_pinned),
        "project speaker from state.json should appear in lineup candidates"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn provider_default_voices_and_lineup_bootstrap_cover_all_providers() {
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
        LiveHostSession::default_voice_for_provider(VoiceProvider::Grok),
        "Eve"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Mimo),
        "mimo_default"
    );
    assert_eq!(
        LiveHostSession::default_voice_for_provider(VoiceProvider::Deepseek),
        "zh-CN-XiaoxiaoNeural"
    );

    let core = CoreState::default();
    let mut shell = UiShellProjection::default();
    assert!(shell.lineup_preview.is_none());
    StateBootstrap::ensure_lineup_populated(&core, &mut shell);
    let preview = shell
        .lineup_preview
        .as_ref()
        .expect("populated from default core");
    assert!(preview.candidates.len() >= 9);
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

    let start = Instant::now();
    let mut ingested = Vec::new();
    while start.elapsed() < Duration::from_millis(500) && ingested.is_empty() {
        for ev in rt.drain_events() {
            if let RuntimeEvent::HookIngest(events) = ev {
                ingested.extend(events);
            }
        }
        if ingested.is_empty() {
            thread::sleep(Duration::from_millis(10));
        }
    }
    assert_eq!(ingested.len(), 1);
    assert_eq!(ingested[0].agent.source, "codex");
    assert_eq!(ingested[0].body_text, "后台运行时收到回报。");

    rt.shutdown();
    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn one_shot_and_bounded_hold_lifecycle_clean_up_isolated_session() {
    let test_tmp =
        std::env::temp_dir().join(format!("sonori-lifecycle-test-{}", std::process::id()));
    fs::create_dir_all(&test_tmp).unwrap();

    let prev_tmpdir = std::env::var_os("TMPDIR");
    unsafe {
        std::env::set_var("TMPDIR", &test_tmp);
    }

    let one_shot = CliArgs::parse_from(["sonori-rust", "--ui-smoke-test"]).unwrap();
    LifecycleManager::run(&one_shot).expect("run one-shot smoke lifecycle");

    let smoke_files: Vec<PathBuf> = fs::read_dir(&test_tmp)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("sonori-m1-smoke-") && n.ends_with(".json"))
                .unwrap_or(false)
        })
        .collect();
    assert_eq!(smoke_files.len(), 1);
    let report_raw = fs::read_to_string(&smoke_files[0]).unwrap();
    let report: SmokeReport = serde_json::from_str(&report_raw).unwrap();
    assert_eq!(report.checks.len(), 40);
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

    if let Some(prev) = prev_tmpdir {
        unsafe {
            std::env::set_var("TMPDIR", prev);
        }
    }
    let _ = fs::remove_dir_all(&test_tmp);
}
