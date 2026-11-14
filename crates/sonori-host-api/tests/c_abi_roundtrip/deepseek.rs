use super::*;

#[test]
fn deepseek_voices_are_selectable_and_share_the_editorial_provider() {
    let cfg =
        CString::new(json!({"uiSmokeTest": true, "lineupPreview": true}).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());
    let initial = read_snapshot(rt);
    let voices: Vec<_> = initial
        .voice_drawer
        .voice_picker
        .items
        .iter()
        .filter(|v| v.provider == Some(VoiceProvider::Deepseek))
        .map(|v| v.voice_id.as_str())
        .collect();
    assert_eq!(voices, ["deepseek:stella", "deepseek:tide"]);
    let speaker = initial.voice_drawer.target_speaker.clone().unwrap();
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent":"setSpeakerVoice", "speaker":speaker, "voice_id":"deepseek:tide"})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent":"selectSummaryProvider", "provider":"deepseek"})
        ),
        SONORI_STATUS_OK
    );
    let selected = read_snapshot(rt);
    assert_eq!(
        selected.voice_drawer.voice_picker.current_voice_id,
        "deepseek:tide"
    );
    assert!(selected
        .voice_drawer
        .voice_picker
        .items
        .iter()
        .any(|v| v.voice_id == "deepseek:tide" && v.is_selected));
    assert_eq!(
        selected.settings.voices.summary_provider,
        sonori_contract::SummaryProvider::Deepseek
    );
    assert_eq!(
        selected
            .settings
            .voices
            .providers
            .iter()
            .find(|p| p.provider == VoiceProvider::Deepseek)
            .unwrap()
            .default_voice_id,
        "stella"
    );
    assert_eq!(
        cred_action_json(
            rt,
            json!({"action":"saveVoiceKey", "provider":"deepseek", "secret":"deepseek-fixture-key"})
        ),
        SONORI_STATUS_OK
    );
    assert!(read_snapshot(rt).settings.voices.summary_connected);
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent":"triggerVoiceProviderAction", "provider":"deepseek", "action":"test"})
        ),
        SONORI_STATUS_OK
    );
    let start = std::time::Instant::now();
    loop {
        unsafe { sonori_runtime_poll_revision(rt) };
        let snapshot = read_snapshot(rt);
        let state = &snapshot
            .settings
            .voices
            .providers
            .iter()
            .find(|p| p.provider == VoiceProvider::Deepseek)
            .unwrap()
            .connection_state;
        if matches!(state, ProviderConnectionState::IsolatedReady { .. }) {
            break;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "isolated audition must finish without claiming a live connection: {state:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    unsafe { sonori_runtime_destroy(rt) };
}
