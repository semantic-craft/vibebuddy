use super::*;

#[test]
fn delivery_and_summary_preferences_survive_runtime_reload() {
    let root = std::env::temp_dir().join(format!("sonori-settings-reload-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let config = CString::new(json!({"uiSmokeTest": true, "hookPreview": true, "dataDirectory": root}).to_string()).unwrap();
    let runtime = unsafe { sonori_runtime_create_with_cli_json(config.as_ptr()) };
    assert!(!runtime.is_null());
    let speaker = json!({"source": "codex", "sessionId": "__platform__"});
    for intent in [
        json!({"intent": "selectLineupSpeaker", "speaker": speaker}),
        json!({"intent": "setSpeakerRate", "speaker": speaker, "rate_milli": 1350}),
        json!({"intent": "setSpeakerVolume", "speaker": speaker, "volume_milli": 650}),
        json!({"intent": "setSpeakerMuted", "speaker": speaker, "muted": true}),
        json!({"intent": "selectReadingShape", "speaker": speaker, "shape": "detailed"}),
        json!({"intent": "setCustomDeliveryCue", "speaker": speaker, "cue": "轻声"}),
        json!({"intent": "selectSummaryProvider", "provider": "deepseek"}),
        json!({"intent": "selectSummaryForm", "form": "detailed"}),
        json!({"intent": "setDecisionTriageEnabled", "enabled": true}),
    ] { assert_eq!(dispatch_json(runtime, intent), SONORI_STATUS_OK); }
    unsafe { sonori_runtime_destroy(runtime) };
    let runtime = unsafe { sonori_runtime_create_with_cli_json(config.as_ptr()) };
    assert!(!runtime.is_null());
    assert_eq!(dispatch_json(runtime, json!({"intent": "selectLineupSpeaker", "speaker": speaker})), SONORI_STATUS_OK);
    let snapshot = read_snapshot(runtime);
    assert_eq!(snapshot.voice_drawer.rate_milli, 1350);
    assert_eq!(snapshot.voice_drawer.volume_milli, 650);
    assert!(snapshot.voice_drawer.is_muted);
    assert_eq!(snapshot.voice_drawer.reading_shape, sonori_contract::SummaryForm::Detailed);
    assert_eq!(snapshot.voice_drawer.delivery_cue, "轻声");
    assert_eq!(snapshot.settings.voices.summary_provider, sonori_contract::SummaryProvider::Deepseek);
    assert_eq!(snapshot.settings.voices.summary_form, sonori_contract::SummaryForm::Detailed);
    assert!(snapshot.settings.announce.bulletin.decision_triage_enabled);
    assert!(!snapshot.settings.announce.bulletin.gemini_decision_key_configured);
    assert_eq!(
        cred_action_json(
            runtime,
            json!({"action": "saveVoiceKey", "provider": "gemini", "secret": "gm-decision-test"})
        ),
        SONORI_STATUS_OK
    );
    let after_key = read_snapshot(runtime);
    assert!(after_key.settings.announce.bulletin.gemini_decision_key_configured);
    unsafe { sonori_runtime_destroy(runtime) };
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn playback_policy_state_json_reload_corrupt_error_and_voice_summary_roundtrip() {
    let root = std::env::temp_dir().join(format!(
        "sonori-cabi-playback-policy-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    let config = CString::new(
        json!({"uiSmokeTest": true, "hookPreview": true, "dataDirectory": root}).to_string(),
    )
    .unwrap();
    let runtime = unsafe { sonori_runtime_create_with_cli_json(config.as_ptr()) };
    assert!(!runtime.is_null());

    let platform = json!({"source": "codex", "sessionId": "__platform__"});
    for intent in [
        json!({"intent": "setLaunchAtLogin", "enabled": true}),
        json!({"intent": "setShowTopCapsule", "enabled": false}),
        json!({"intent": "setShowMenuBar", "show": false}),
        json!({"intent": "setAutomaticSpeech", "enabled": false}),
        json!({"intent": "setQuietHours", "enabled": true, "start_hour": 22, "end_hour": 6}),
        json!({"intent": "setAnnouncesTurnStart", "enabled": true}),
        json!({"intent": "setIntroducesSessions", "enabled": true}),
        json!({"intent": "setPrefixMode", "mode": "custom", "custom_prefix": "【AI】"}),
        json!({"intent": "setGlobalPersona", "persona_id": "sajiao"}),
        json!({"intent": "completeOnboarding"}),
        json!({"intent": "toggleQuiet", "enabled": true}),
        json!({"intent": "setSpeakerRate", "speaker": platform, "rate_milli": 1300}),
    ] {
        assert_eq!(dispatch_json(runtime, intent), SONORI_STATUS_OK);
    }

    let snapshot = read_snapshot(runtime);
    assert_eq!(
        snapshot.menu_bar.quiet_mode,
        sonori_contract::QuietMode::Manual
    );
    assert_eq!(
        snapshot.menu_bar.bell_state,
        SuzuBellState::DoNotDisturb
    );
    assert!(snapshot.settings.status.last_error.is_none());
    unsafe { sonori_runtime_destroy(runtime) };

    assert!(root.join("state.json").exists());
    assert!(!root.join("settings.json").exists());

    let runtime = unsafe { sonori_runtime_create_with_cli_json(config.as_ptr()) };
    assert!(!runtime.is_null());
    let reloaded = read_snapshot(runtime);
    assert!(reloaded.settings.general.launch_at_login);
    assert!(!reloaded.settings.general.show_top_capsule);
    assert!(!reloaded.settings.general.show_menu_bar);
    assert!(!reloaded.menu_bar.show_menu_bar);
    assert!(!reloaded.settings.general.automatic_speech);
    assert!(reloaded.settings.announce.quiet_hours_enabled);
    assert_eq!(reloaded.settings.announce.quiet_hours_start, 22);
    assert_eq!(reloaded.settings.announce.quiet_hours_end, 6);
    assert!(!reloaded.settings.announce.announces_turn_start);
    assert!(!reloaded.settings.announce.introduces_sessions);
    assert_eq!(
        reloaded.settings.announce.prefix_mode,
        sonori_contract::PrefixMode::Custom
    );
    assert_eq!(reloaded.settings.announce.custom_prefix, "【AI】");
    assert_eq!(
        reloaded.settings.personas.global_persona_id.as_deref(),
        Some("sajiao")
    );
    assert_eq!(
        reloaded.menu_bar.global_persona_id.as_deref(),
        Some("sajiao")
    );
    assert!(reloaded.onboarding.is_completed);
    assert_eq!(
        reloaded.menu_bar.quiet_mode,
        sonori_contract::QuietMode::Off
    );

    let silent_ev = sonori_contract::IngestEvent {
        report_id: "rep-voice-summary".to_string(),
        agent: sonori_contract::SpeakerIdentity::platform_speaker("codex"),
        is_opening: false,
        body_text: "完成构建校验".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_700_000_100,
        received_at_secs: 1_700_000_100,
        source_time_unknown: false,
        prepared_status: false,
    };
    assert_eq!(
        dispatch_json(
            runtime,
            json!({
                "intent": "ingestReport",
                "event": silent_ev,
            })
        ),
        SONORI_STATUS_OK
    );
    let with_report = read_snapshot(runtime);
    assert_eq!(with_report.recent_deliveries.len(), 1);
    assert!(!with_report.now_playing.is_speaking);
    assert!(!with_report.capsule.is_visible);

    assert_eq!(
        dispatch_json(
            runtime,
            json!({"intent": "setAutomaticSpeech", "enabled": true})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            runtime,
            json!({"intent": "setQuietHours", "enabled": false, "start_hour": 22, "end_hour": 6})
        ),
        SONORI_STATUS_OK
    );
    let audible_ev = sonori_contract::IngestEvent {
        report_id: "rep-voice-summary-audible".to_string(),
        agent: sonori_contract::SpeakerIdentity::platform_speaker("codex"),
        is_opening: false,
        body_text: "测试全部通过".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_700_000_200,
        received_at_secs: 1_700_000_200,
        source_time_unknown: false,
        prepared_status: false,
    };
    assert_eq!(
        dispatch_json(
            runtime,
            json!({
                "intent": "ingestReport",
                "event": audible_ev,
            })
        ),
        SONORI_STATUS_OK
    );
    let audible = read_snapshot(runtime);
    assert!(audible.now_playing.voice_summary.contains("撒娇"));
    assert!(audible.now_playing.voice_summary.contains("1.3x"));
    assert!(!audible.capsule.is_visible);
    unsafe { sonori_runtime_destroy(runtime) };

    std::fs::write(root.join("state.json"), "{ bad json").unwrap();
    let corrupt_rt = unsafe { sonori_runtime_create_with_cli_json(config.as_ptr()) };
    assert!(!corrupt_rt.is_null());
    let corrupt_snap = read_snapshot(corrupt_rt);
    assert!(corrupt_snap.settings.status.last_error.is_some());
    unsafe { sonori_runtime_destroy(corrupt_rt) };

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn set_speaker_persona_updates_drawer_and_hook_bind_failure_surfaces_over_c_abi() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = listener.local_addr().unwrap().port();
    let config = CString::new(
        json!({"uiSmokeTest": true, "lineupPreview": true, "hookPort": busy_port}).to_string(),
    )
    .unwrap();
    let runtime = unsafe { sonori_runtime_create_with_cli_json(config.as_ptr()) };
    assert!(!runtime.is_null());

    let initial = read_snapshot(runtime);
    assert!(
        initial
            .settings
            .status
            .last_error
            .as_deref()
            .is_some_and(|e| e.contains(&busy_port.to_string())),
        "expected hook bind error on busy port {busy_port}, got {:?}",
        initial.settings.status.last_error
    );
    assert_eq!(initial.voice_drawer.target_brand_tile.id, "codex");

    assert_eq!(
        dispatch_json(
            runtime,
            json!({"intent": "setGlobalPersona", "persona_id": "serious"})
        ),
        SONORI_STATUS_OK
    );
    let after_global = read_snapshot(runtime);
    assert_eq!(
        after_global
            .voice_drawer
            .persona_options
            .iter()
            .find(|c| c.is_selected)
            .map(|c| c.id.as_str()),
        Some("serious")
    );

    let target = json!({"source": "codex", "sessionId": "project:/Users/dev/sonori"});
    assert_eq!(
        dispatch_json(
            runtime,
            json!({"intent": "setSpeakerPersona", "speaker": target, "persona_id": "sajiao"})
        ),
        SONORI_STATUS_OK
    );
    let after_speaker = read_snapshot(runtime);
    assert_eq!(
        after_speaker.settings.personas.global_persona_id.as_deref(),
        Some("serious")
    );
    assert_eq!(
        after_speaker
            .voice_drawer
            .persona_options
            .iter()
            .find(|c| c.is_selected)
            .map(|c| c.id.as_str()),
        Some("sajiao")
    );

    unsafe { sonori_runtime_destroy(runtime) };
}
