use super::*;
use crate::isolation::generate_uuid_v4;
use sonori_contract::FailureNoticeReason;
use std::fs::{self, File};
use std::os::unix::fs::DirBuilderExt;
use std::time::Duration;

#[test]
fn appkit_runtime_probe_verifies_required_classes_and_selectors() {
    let probe = MacosRuntimeProbe::verify_appkit_runtime();
    assert!(probe.is_healthy(), "AppKit probe failed: {probe:?}");
    assert!(
        MacosRuntimeProbe::verify_natural_language_and_security_runtime(),
        "NaturalLanguage and Security runtime probe failed"
    );
    let av_probe = MacosRuntimeProbe::verify_av_speech_runtime();
    assert!(
        av_probe.is_healthy(),
        "AVSpeechSynthesizer probe failed: {av_probe:?}"
    );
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
}

#[test]
fn nl_language_recognizer_and_text_language_check_handle_japanese_proper_nouns_and_versions() {
    let eval_en_heavy = TextLanguageCheck::evaluate(
        "GitHub Actions、CI、PR、API、Swift、Codex の設定を更新しました。",
        "ja-JP",
    );
    assert!(
        eval_en_heavy.accepted,
        "expected accepted: {eval_en_heavy:?}"
    );
    assert_eq!(eval_en_heavy.target_language, "ja");
    assert_eq!(eval_en_heavy.initial_language.as_deref(), Some("en"));
    assert_eq!(eval_en_heavy.retry_language.as_deref(), Some("ja"));

    let eval_version = TextLanguageCheck::evaluate("Sonori 0.12.0 build 30、公開済み。", "ja");
    assert!(eval_version.accepted, "expected accepted: {eval_version:?}");
    assert_eq!(
        TextLanguageCheck::strip_proper_nouns_and_versions("Sonori 0.12.0 build 30、公開済み。"),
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
fn native_event_loop_bridge_pumps_run_loop() {
    assert!(NativeEventLoopBridge::pump_main_run_loop_briefly(
        Duration::from_millis(5)
    ));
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
fn audio_player_interruptible_respects_immediate_cancel() {
    let res = MacosAudioPlayer::play_audio_bytes_interruptible(
        b"ID3dummy",
        1.0,
        Duration::from_millis(50),
        || true,
    );
    assert_eq!(res, Ok(false));
}
