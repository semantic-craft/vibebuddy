use super::*;
use crate::isolation::generate_uuid_v4;
use serde::Deserialize;
use sonori_contract::{
    ActivationPolicy, FailureNoticeReason, GenerationId, HostTransition, ShellShortcut,
    ShellWindowId,
};
use std::fs::{self, File};
use std::os::unix::fs::DirBuilderExt;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct GoldenHostInvariants {
    activation_policy_cases: Vec<ActivationPolicyCase>,
    capsule_cases: Vec<CapsuleCase>,
}

#[derive(Debug, Deserialize)]
struct ActivationPolicyCase {
    description: String,
    show_menu_bar: bool,
    visible_windows: Vec<ShellWindowId>,
    expected_policy: ActivationPolicy,
    expected_key_window: Option<ShellWindowId>,
}

#[derive(Debug, Deserialize)]
struct CapsuleCase {
    description: String,
    initial_key_window: Option<ShellWindowId>,
    manual_dnd: bool,
    speaker_title: String,
    text: String,
    expected_visible: bool,
    expected_key_window: Option<ShellWindowId>,
    can_become_key: bool,
    can_become_main: bool,
}

fn load_golden() -> GoldenHostInvariants {
    let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
    serde_json::from_str(raw).expect("valid host golden JSON")
}

#[test]
fn host_shell_machine_matches_golden_activation_and_capsule_vectors() {
    let golden = load_golden();
    for case in golden.activation_policy_cases {
        let mut machine = HostShellMachine::default();
        machine.step(HostTransition::SetShowMenuBar {
            show: case.show_menu_bar,
        });
        for w in &case.visible_windows {
            machine.step(HostTransition::OpenWindow { window: *w });
        }
        assert_eq!(
            machine.activation_policy(),
            case.expected_policy,
            "policy mismatch in {}",
            case.description
        );
        assert_eq!(
            machine.key_window, case.expected_key_window,
            "key_window mismatch in {}",
            case.description
        );
    }

    for case in golden.capsule_cases {
        let mut machine = HostShellMachine::default();
        if let Some(w) = case.initial_key_window {
            machine.step(HostTransition::OpenWindow { window: w });
        }
        machine.step(HostTransition::ShowCapsule {
            speaker_title: case.speaker_title.clone(),
            text: case.text.clone(),
        });
        if case.manual_dnd {
            machine.step(HostTransition::SetManualDoNotDisturb { enabled: true });
        }
        assert_eq!(
            machine.capsule.is_visible, case.expected_visible,
            "capsule visibility mismatch in {}",
            case.description
        );
        assert_eq!(
            machine.key_window, case.expected_key_window,
            "capsule altered key_window in {}",
            case.description
        );
        assert_eq!(machine.capsule.can_become_key(), case.can_become_key);
        assert_eq!(machine.capsule.can_become_main(), case.can_become_main);
        assert_eq!(
            CapsulePanelState::style_mask(),
            CapsulePanelState::STYLE_MASK_NONACTIVATING_PANEL
        );
    }
}

#[test]
fn reopening_open_lineup_window_reuses_same_instance_id() {
    let mut machine = HostShellMachine::default();
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });
    let first_id = machine.window_instance_id(ShellWindowId::Lineup);
    assert!(first_id.is_some());

    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });
    assert_eq!(machine.window_instance_id(ShellWindowId::Lineup), first_id);
    assert_eq!(machine.visible_windows.len(), 1);
}

#[test]
fn appkit_runtime_probe_verifies_required_classes_and_selectors() {
    let probe = MacosRuntimeProbe::verify_appkit_runtime();
    assert!(probe.is_healthy(), "AppKit probe failed: {probe:?}");
    assert!(
        MacosRuntimeProbe::verify_natural_language_and_security_runtime(),
        "NaturalLanguage and Security runtime probe failed"
    );
    let av_probe = MacosRuntimeProbe::verify_av_speech_runtime();
    assert!(av_probe.is_healthy(), "AVSpeechSynthesizer probe failed: {av_probe:?}");
}

#[test]
fn sha256_and_system_voice_params_enforce_clamping_and_700_char_chunks() {
    assert_eq!(
        sha256_hex_lower(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex_upper(b""),
        "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855"
    );

    assert!((SystemVoiceParams::clamp_rate(1.0) - 0.5).abs() < 1e-6);
    assert!((SystemVoiceParams::clamp_rate(3.0) - 1.0).abs() < 1e-6);
    assert!((SystemVoiceParams::clamp_rate(-1.0) - 0.0).abs() < 1e-6);
    assert!((SystemVoiceParams::clamp_pitch(0) - 1.0).abs() < 1e-6);
    assert!((SystemVoiceParams::clamp_pitch(12) - 2.0).abs() < 1e-6);
    assert!((SystemVoiceParams::clamp_pitch(24) - 2.0).abs() < 1e-6);
    assert!((SystemVoiceParams::clamp_pitch(-12) - 0.5).abs() < 1e-6);
    assert!((SystemVoiceParams::clamp_pitch(-24) - 0.5).abs() < 1e-6);

    let long_text = format!("{}。{}", "甲".repeat(500), "乙".repeat(500));
    let params = SystemVoiceParams::build("zh-CN", &long_text, 1.2, 6, 80).unwrap();
    assert_eq!(params.chunks.len(), 2);
    assert!(params.chunks.iter().all(|c| c.chars().count() <= 700));
    assert!((params.rate - 0.6).abs() < 1e-6);
    assert!((params.volume - 0.8).abs() < 1e-6);

    let mut backend = RecordingSystemSpeechBackend::new();
    let pcm = backend.speak(&params, GenerationId(7)).unwrap();
    assert_eq!(pcm.len(), 64);
    assert_eq!(backend.spoken_batches.len(), 1);
    assert_eq!(backend.spoken_batches[0].0, GenerationId(7));
}

#[test]
fn nl_language_recognizer_and_text_language_check_handle_japanese_proper_nouns_and_versions() {
    let eval_en_heavy = TextLanguageCheck::evaluate(
        "GitHub Actions、CI、PR、API、Swift、Codex の設定を更新しました。",
        "ja-JP",
    );
    assert!(eval_en_heavy.accepted, "expected accepted: {eval_en_heavy:?}");
    assert_eq!(eval_en_heavy.target_language, "ja");
    assert_eq!(eval_en_heavy.initial_language.as_deref(), Some("en"));
    assert_eq!(eval_en_heavy.retry_language.as_deref(), Some("ja"));

    let eval_version =
        TextLanguageCheck::evaluate("Sonori 0.12.0 build 30、公開済み。", "ja");
    assert!(eval_version.accepted, "expected accepted: {eval_version:?}");
    assert_eq!(
        TextLanguageCheck::strip_proper_nouns_and_versions(
            "Sonori 0.12.0 build 30、公開済み。"
        ),
        "build 、公開済み。"
    );

    let eval_pure_ja = TextLanguageCheck::evaluate("すべてのテストが正常に完了しました。", "ja");
    assert!(eval_pure_ja.accepted);
    assert_eq!(eval_pure_ja.initial_language.as_deref(), Some("ja"));
    assert_eq!(eval_pure_ja.retry_language, None);

    let eval_zh_for_ja = TextLanguageCheck::evaluate("已经完成所有测试并提交了代码。", "ja");
    assert!(!eval_zh_for_ja.accepted);
    assert_eq!(eval_zh_for_ja.retry_language, None);

    let eval_zh_products_for_ja = TextLanguageCheck::evaluate(
        "GitHub Actions、CI、PR、API、Swift、Codex 的配置已更新。",
        "ja",
    );
    assert!(!eval_zh_products_for_ja.accepted);
    assert_eq!(eval_zh_products_for_ja.retry_language, None);

    let eval_en_for_ja = TextLanguageCheck::evaluate(
        "Updated the GitHub Actions CI workflow and merged the pull request.",
        "ja",
    );
    assert!(!eval_en_for_ja.accepted);
    assert_eq!(eval_en_for_ja.retry_language, None);

    let eval_katakana_en_for_ja = TextLanguageCheck::evaluate(
        "GitHub Actions CI PR API Swift Codex Test Build Release アップデート",
        "ja",
    );
    assert!(!eval_katakana_en_for_ja.accepted);
    assert_eq!(eval_katakana_en_for_ja.retry_language, None);

    let eval_han_only_for_ja = TextLanguageCheck::evaluate("部署成功。", "ja");
    assert!(!eval_han_only_for_ja.accepted);
    assert_eq!(eval_han_only_for_ja.retry_language, None);

    assert_eq!(
        TextLanguageCheck::check_for_playback("部署成功。", "ja"),
        LanguageCheckResult::Rejected {
            detected_lang: eval_han_only_for_ja.initial_language,
            reason: FailureNoticeReason::LanguageOrVoice,
        }
    );
}

#[test]
fn verification_session_recovers_unlocked_abandoned_and_preserves_live_and_caller_dir() {
    let test_root = std::env::temp_dir().join(format!(
        "sonori-verification-unit-test-{}",
        generate_uuid_v4().unwrap()
    ));
    fs::create_dir_all(&test_root).unwrap();
    let caller_dir = test_root.join("caller-data");
    fs::create_dir_all(&caller_dir).unwrap();
    let caller_sentinel = caller_dir.join("sentinel.txt");
    fs::write(&caller_sentinel, b"keep-me").unwrap();

    let abandoned_uuid = generate_uuid_v4().unwrap();
    let abandoned_domain = format!("SonoriUISmoke-{abandoned_uuid}");
    let abandoned_dir = test_root.join(&abandoned_domain);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&abandoned_dir)
        .unwrap();
    File::create(abandoned_dir.join("writer.lock")).unwrap();
    fs::write(
        abandoned_dir.join("verification-session.json"),
        serde_json::to_vec(&serde_json::json!({
            "domain": abandoned_domain,
            "pid": "999999"
        }))
        .unwrap(),
    )
    .unwrap();

    let live_session =
        VerificationSession::acquire_and_recover(&test_root, 1001, Some(&caller_dir))
            .expect("acquire live session");
    assert!(
        !abandoned_dir.exists(),
        "abandoned unlocked session must be recovered"
    );
    assert!(
        live_session.directory.exists(),
        "active session directory must exist"
    );

    let second_session =
        VerificationSession::acquire_and_recover(&test_root, 1002, Some(&caller_dir))
            .expect("acquire second concurrent session");
    assert!(
        live_session.directory.exists(),
        "locked live session must not be deleted by concurrent recovery"
    );
    assert!(second_session.directory.exists());

    let live_dir = live_session.directory.clone();
    let second_dir = second_session.directory.clone();
    drop(live_session);
    drop(second_session);

    assert!(!live_dir.exists(), "Drop must clean up live_session");
    assert!(!second_dir.exists(), "Drop must clean up second_session");
    assert_eq!(fs::read(&caller_sentinel).unwrap(), b"keep-me");

    let _ = fs::remove_dir_all(&test_root);
}

#[test]
fn native_event_loop_bridge_and_onboarding_window_transitions_preserve_shell_invariants() {
    assert!(NativeEventLoopBridge::pump_main_run_loop_briefly(
        Duration::from_millis(5)
    ));
    let mut machine = HostShellMachine::default();
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Onboarding,
    });
    assert_eq!(machine.activation_policy(), ActivationPolicy::Regular);
    assert_eq!(machine.key_window, Some(ShellWindowId::Onboarding));
    machine.step(HostTransition::CloseWindow {
        window: ShellWindowId::Onboarding,
    });
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    assert_eq!(machine.key_window, None);
}

#[test]
fn tray_click_toggles_menu_panel_preserving_accessory_policy_and_key_window() {
    let mut machine = HostShellMachine::default();
    assert!(!machine.is_menu_panel_open());
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    assert_eq!(machine.key_window, None);

    assert!(machine.toggle_menu_panel());
    assert!(machine.is_menu_panel_open());
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    assert_eq!(machine.key_window, None);
    assert!(machine
        .window_instance_id(ShellWindowId::MenuPanelPreview)
        .is_some());

    assert!(!machine.toggle_menu_panel());
    assert!(!machine.is_menu_panel_open());
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    assert_eq!(machine.key_window, None);
    assert_eq!(
        machine.window_instance_id(ShellWindowId::MenuPanelPreview),
        None
    );
}

#[test]
fn opening_lineup_or_settings_auto_dismisses_menu_panel_and_elevates_activation_policy() {
    let mut machine = HostShellMachine::default();
    assert!(machine.toggle_menu_panel());
    assert!(machine.is_menu_panel_open());

    let policy = machine.step(HostTransition::TriggerShortcut {
        shortcut: ShellShortcut::LineupToggle,
    });
    assert_eq!(policy, ActivationPolicy::Regular);
    assert!(!machine.is_menu_panel_open());
    assert_eq!(machine.key_window, Some(ShellWindowId::Lineup));

    machine.step(HostTransition::CloseWindow {
        window: ShellWindowId::Lineup,
    });
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);

    assert!(machine.toggle_menu_panel());
    assert!(machine.is_menu_panel_open());
    let policy = machine.step(HostTransition::TriggerShortcut {
        shortcut: ShellShortcut::SettingsOpen,
    });
    assert_eq!(policy, ActivationPolicy::Regular);
    assert!(!machine.is_menu_panel_open());
    assert_eq!(machine.key_window, Some(ShellWindowId::Settings));
}

#[test]
fn capsule_panel_frame_computes_centered_520x48_at_top_offset_and_clamps_narrow_screens() {
    let capsule = CapsulePanelState::default();
    let wide_screen = ScreenRect::new(0.0, 0.0, 1728.0, 1117.0);
    let frame = capsule.compute_frame(wide_screen);
    assert_eq!(frame.width, 520.0);
    assert_eq!(frame.height, 48.0);
    assert!((frame.x - (864.0 - 260.0)).abs() < 1e-4);
    assert!((frame.y - (1117.0 - 80.0)).abs() < 1e-4);

    let narrow_screen = ScreenRect::new(100.0, 40.0, 400.0, 800.0);
    let clamped = capsule.compute_frame(narrow_screen);
    assert_eq!(clamped.width, 368.0);
    assert_eq!(clamped.height, 48.0);
    assert!((clamped.x - (300.0 - 184.0)).abs() < 1e-4);
    assert!((clamped.y - (840.0 - 80.0)).abs() < 1e-4);
}

#[test]
fn capsule_auto_dismiss_enforces_4s_timer_generation_superseding_and_manual_dnd() {
    let mut machine = HostShellMachine::default();
    machine.frontmost_pid = 9001;
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });

    let gen1 = machine.show_capsule_with_auto_dismiss(
        "Codex · sonori",
        "首条回报已播报",
        Some("codex".to_string()),
        100,
    );
    assert!(machine.capsule.is_visible);
    assert_eq!(machine.capsule.source_platform.as_deref(), Some("codex"));
    assert_eq!(machine.key_window, Some(ShellWindowId::Lineup));
    assert_eq!(machine.frontmost_pid, 9001);
    assert!(!machine.expire_capsule_if_due(gen1, 103));
    assert!(machine.capsule.is_visible);

    let gen2 = machine.show_capsule_with_auto_dismiss(
        "Antigravity · sonori",
        "第二条回报取代旧定时器",
        Some("antigravity".to_string()),
        102,
    );
    assert_ne!(gen1, gen2);
    assert!(!machine.expire_capsule_if_due(gen1, 105));
    assert!(machine.capsule.is_visible);
    assert_eq!(
        machine.capsule.speaker_title,
        "Antigravity · sonori".to_string()
    );

    assert!(!machine.expire_capsule_if_due(gen2, 105));
    assert!(machine.expire_capsule_if_due(gen2, 106));
    assert!(!machine.capsule.is_visible);
    assert!(!machine.expire_capsule_if_due(gen2, 110));

    machine.step(HostTransition::SetManualDoNotDisturb { enabled: true });
    let gen3 = machine.show_capsule_with_auto_dismiss(
        "Codex · sonori",
        "勿扰期间不显示",
        Some("codex".to_string()),
        200,
    );
    assert!(!machine.capsule.is_visible);
    assert!(!machine.expire_capsule_if_due(gen3, 210));
    assert_eq!(machine.key_window, Some(ShellWindowId::Lineup));
    assert_eq!(machine.frontmost_pid, 9001);
}

#[test]
fn macos_http_client_executes_loopback_request_via_foundation_nsurl() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral loopback");
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept loopback client");
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let mut full_req = Vec::new();
        let mut chunk = [0u8; 512];
        while let Ok(n) = stream.read(&mut chunk) {
            if n == 0 {
                break;
            }
            full_req.extend_from_slice(&chunk[..n]);
            let s = String::from_utf8_lossy(&full_req);
            if s.contains("\r\n\r\n") && s.contains(r#"{"input":"hello"}"#) {
                break;
            }
        }
        let req_str = String::from_utf8_lossy(&full_req);
        assert!(req_str.contains("POST /v1/tts HTTP/1.1"));
        assert!(req_str.to_ascii_lowercase().contains("x-sonori-test: yes"));
        let body = b"OK_AUDIO_BYTES";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        stream.flush().unwrap();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let _ = stream.read(&mut chunk);
    });

    let url = format!("http://127.0.0.1:{port}/v1/tts");
    let headers = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        ("X-Sonori-Test".to_string(), "yes".to_string()),
    ];
    let (status, resp_headers, resp_body) =
        MacosHttpClient::execute(&url, "POST", &headers, br#"{"input":"hello"}"#, 3.0)
            .expect("execute loopback HTTP request");
    server.join().unwrap();
    assert_eq!(status, 200);
    assert_eq!(
        resp_headers.get("content-type").map(String::as_str),
        Some("audio/mpeg")
    );
    assert_eq!(resp_body, b"OK_AUDIO_BYTES");
}

#[test]
fn capsule_dismiss_for_generation_and_hiding_menu_bar_closes_menu_panel() {
    let mut state = CapsulePanelState::default();
    state.show("Codex", "Done", false);
    let gen1 = state.dismissal_generation;
    assert!(state.is_visible);
    assert_eq!(gen1, 1);

    state.show("Codex", "Done 2", false);
    let gen2 = state.dismissal_generation;
    assert_eq!(gen2, 2);

    assert!(!state.dismiss_for_generation(Some(gen1)));
    assert!(state.is_visible);

    assert!(state.dismiss_for_generation(Some(gen2)));
    assert!(!state.is_visible);
    assert!(!state.dismiss_for_generation(Some(gen2)));

    state.show("Codex", "Done 3", false);
    assert!(state.is_visible);
    assert!(state.dismiss_for_generation(None));
    assert!(!state.is_visible);

    let mut machine = HostShellMachine::default();
    machine.toggle_menu_panel();
    assert!(machine.is_menu_panel_open());
    machine.step(HostTransition::SetShowMenuBar { show: false });
    assert!(!machine.is_menu_panel_open());
}

#[test]
fn hidden_menu_bar_rejects_opening_menu_panel() {
    let mut machine = HostShellMachine::default();
    machine.step(HostTransition::SetShowMenuBar { show: false });
    assert!(!machine.toggle_menu_panel());
    assert!(!machine.is_menu_panel_open());
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::MenuPanelPreview,
    });
    assert!(!machine.is_menu_panel_open());

    let res = MacosAudioPlayer::play_audio_bytes_interruptible(
        b"ID3dummy",
        1.0,
        Duration::from_millis(50),
        || true,
    );
    assert_eq!(res, Ok(false));
}
