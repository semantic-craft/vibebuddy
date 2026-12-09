use serde_json::json;
use sonori_contract::{
    ActivationPolicy, GenerationId, IngestEvent, MobileBroadcastEvent, OnboardingStep,
    PlaybackTransition, ProviderConnectionState, ShellWindowId, SpeakerIdentity, VoiceProvider,
    VoiceSource, MOBILE_BROADCAST_MAX_QUEUE_LEN, MOBILE_BROADCAST_SCHEMA_VERSION,
};
use sonori_host_api::{
    sonori_host_api_version, sonori_runtime_create_with_cli_json,
    sonori_runtime_credential_action_json, sonori_runtime_destroy,
    sonori_runtime_dispatch_intent_json, sonori_runtime_drain_mobile_broadcasts_json,
    sonori_runtime_poll_revision, sonori_runtime_poll_surface_patch_json,
    sonori_runtime_snapshot_json, sonori_runtime_wakeup_fd, sonori_string_free, DrawerComboField,
    DrawerTabId, SettingsTabId, SuzuBellState, WorkbenchSnapshot, WorkbenchSurfacePatch,
    SONORI_HOST_API_VERSION, SONORI_STATUS_ERR_JSON, SONORI_STATUS_ERR_NULL_PTR,
    SONORI_STATUS_ERR_VALIDATION, SONORI_STATUS_OK,
};
use std::ffi::{CStr, CString};
use std::ptr;

fn read_snapshot(runtime: *mut sonori_host_api::SonoriRuntime) -> WorkbenchSnapshot {
    let raw_ptr = unsafe { sonori_runtime_snapshot_json(runtime) };
    assert!(!raw_ptr.is_null(), "snapshot pointer must not be null");
    let json_str = unsafe { CStr::from_ptr(raw_ptr) }
        .to_str()
        .expect("valid UTF-8 snapshot JSON")
        .to_owned();
    unsafe { sonori_string_free(raw_ptr) };
    serde_json::from_str(&json_str).expect("valid WorkbenchSnapshot schema")
}

fn dispatch_json(runtime: *mut sonori_host_api::SonoriRuntime, value: serde_json::Value) -> i32 {
    let c_str = CString::new(value.to_string()).expect("valid CString");
    unsafe { sonori_runtime_dispatch_intent_json(runtime, c_str.as_ptr()) }
}

fn cred_action_json(runtime: *mut sonori_host_api::SonoriRuntime, value: serde_json::Value) -> i32 {
    let c_str = CString::new(value.to_string()).expect("valid CString");
    unsafe { sonori_runtime_credential_action_json(runtime, c_str.as_ptr()) }
}

#[path = "c_abi_roundtrip/settings.rs"]
mod settings;

#[path = "c_abi_roundtrip/deepseek.rs"]
mod deepseek;

#[path = "c_abi_roundtrip/lineup.rs"]
mod lineup;

#[path = "c_abi_roundtrip/surface_patch.rs"]
mod surface_patch;

#[path = "c_abi_roundtrip/bulletin.rs"]
mod bulletin;

#[test]
fn c_abi_version_and_null_pointer_safety() {
    assert_eq!(sonori_host_api_version(), SONORI_HOST_API_VERSION);
    assert_eq!(unsafe { sonori_runtime_poll_revision(ptr::null_mut()) }, 0);
    assert!(unsafe { sonori_runtime_snapshot_json(ptr::null_mut()) }.is_null());
    assert!(unsafe { sonori_runtime_poll_surface_patch_json(ptr::null_mut(), 0) }.is_null());
    assert!(unsafe { sonori_runtime_drain_mobile_broadcasts_json(ptr::null_mut()) }.is_null());
    unsafe {
        sonori_string_free(ptr::null_mut());
        sonori_runtime_destroy(ptr::null_mut());
    }
    let valid_json = CString::new(r#"{"intent":"togglePause"}"#).unwrap();
    assert_eq!(
        unsafe { sonori_runtime_dispatch_intent_json(ptr::null_mut(), valid_json.as_ptr()) },
        SONORI_STATUS_ERR_NULL_PTR
    );
    assert_eq!(
        unsafe { sonori_runtime_credential_action_json(ptr::null_mut(), valid_json.as_ptr()) },
        SONORI_STATUS_ERR_NULL_PTR
    );
    let bad_cli = CString::new("{not-valid-json").unwrap();
    assert!(unsafe { sonori_runtime_create_with_cli_json(bad_cli.as_ptr()) }.is_null());
}

#[test]
fn c_abi_lifecycle_cli_envelopes_and_zero_waste_revision_polling() {
    let obj_cfg = CString::new(
        json!({
            "uiSmokeTest": true,
            "lineupPreview": true
        })
        .to_string(),
    )
    .unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(obj_cfg.as_ptr()) };
    assert!(!rt.is_null());

    let rev1 = unsafe { sonori_runtime_poll_revision(rt) };
    assert!(rev1 >= 1);
    let rev2 = unsafe { sonori_runtime_poll_revision(rt) };
    assert_eq!(rev1, rev2, "polling without new events must not advance revision");

    let snap = read_snapshot(rt);
    assert_eq!(snap.api_version, 1);
    assert_eq!(snap.revision, rev2);
    assert_eq!(snap.activation_policy, ActivationPolicy::Regular);
    assert!(snap.visible_windows.contains(&ShellWindowId::Lineup));
    assert_eq!(snap.key_window, Some(ShellWindowId::Lineup));
    assert!(snap.voice_drawer.is_open);

    unsafe { sonori_runtime_destroy(rt) };

    let arr_cfg =
        CString::new(json!(["--ui-smoke-test", "--onboarding-preview"]).to_string()).unwrap();
    let rt2 = unsafe { sonori_runtime_create_with_cli_json(arr_cfg.as_ptr()) };
    assert!(!rt2.is_null());
    let snap2 = read_snapshot(rt2);
    assert!(snap2.visible_windows.contains(&ShellWindowId::Onboarding));
    unsafe { sonori_runtime_destroy(rt2) };
}

#[test]
fn c_abi_seven_surface_workbench_snapshot_completeness_and_recent_deliveries_cap() {
    let cfg = CString::new(
        json!({
            "uiSmokeTest": true,
            "lineupPreview": true
        })
        .to_string(),
    )
    .unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let initial = read_snapshot(rt);
    let expected_platforms = sonori_contract::canonical_platforms().len();
    assert_eq!(initial.menu_bar.bell_state, SuzuBellState::Quiet);
    assert_eq!(initial.menu_bar.pending_queue_count, 0);
    assert_eq!(initial.lineup_wall.platforms.len(), expected_platforms);
    assert!(initial.lineup_wall.speakers.len() >= 2);
    assert_eq!(initial.voice_drawer.tabs.len(), 4);
    assert_eq!(initial.voice_drawer.combo_rows.len(), 3);
    assert_eq!(
        initial
            .voice_drawer
            .combo_rows
            .iter()
            .filter(|r| r.is_expanded)
            .count(),
        1
    );
    assert_eq!(initial.menu_bar.persona_chips.as_ref().unwrap().len(), 7);
    assert_eq!(initial.voice_drawer.style_groups.len(), 2);
    assert_eq!(initial.voice_drawer.style_groups[0].items.len(), 3);
    assert_eq!(initial.voice_drawer.style_groups[1].items.len(), 4);
    assert_eq!(initial.settings.sidebar_items.len(), 7);
    assert_eq!(initial.settings.voices.providers.len(), 7);
    assert_eq!(initial.onboarding.steps.len(), 3);
    assert_eq!(initial.onboarding.sources.len(), expected_platforms);

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setPaused", "paused": true })),
        SONORI_STATUS_OK
    );

    let agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    for idx in 1..=4 {
        let ev = IngestEvent {
            report_id: format!("rep-{idx}"),
            agent: agent.clone(),
            is_opening: false,
            body_text: format!("第 {idx} 条测试回报完成。"),
            task_context: None,
            locator: None,
            occurred_at_secs: 1_700_000_000 + idx,
            received_at_secs: 1_700_000_000 + idx,
            source_time_unknown: false, prepared_status: false,
        };
        assert_eq!(
            dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev })),
            SONORI_STATUS_OK
        );
    }

    let after_ingest = read_snapshot(rt);
    assert_eq!(after_ingest.recent_deliveries.len(), 3);
    assert_eq!(after_ingest.recent_deliveries[0].report_id, "rep-4");
    assert_eq!(after_ingest.recent_deliveries[1].report_id, "rep-3");
    assert_eq!(after_ingest.recent_deliveries[2].report_id, "rep-2");

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn c_abi_intent_roundtrip_bell_states_and_monotonic_revision() {
    let cfg = CString::new(json!({ "uiSmokeTest": true, "lineupPreview": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let mut last_rev = unsafe { sonori_runtime_poll_revision(rt) };
    let snap0 = read_snapshot(rt);
    assert_eq!(snap0.menu_bar.bell_state, SuzuBellState::Quiet);

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setPaused", "paused": true })),
        SONORI_STATUS_OK
    );
    let rev_paused = unsafe { sonori_runtime_poll_revision(rt) };
    assert!(rev_paused > last_rev);
    last_rev = rev_paused;
    assert_eq!(read_snapshot(rt).menu_bar.bell_state, SuzuBellState::Paused);

    let agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    let ev = IngestEvent {
        report_id: "bell-r1".to_string(),
        agent: agent.clone(),
        is_opening: false,
        body_text: "验证铃铛五态流转。".to_string(),
        task_context: None,
            locator: None,
        occurred_at_secs: 1_700_000_100,
        received_at_secs: 1_700_000_100,
        source_time_unknown: false, prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setPaused", "paused": false })),
        SONORI_STATUS_OK
    );
    let snap_pending = read_snapshot(rt);
    assert_eq!(snap_pending.menu_bar.bell_state, SuzuBellState::Pending);
    assert_eq!(snap_pending.menu_bar.pending_queue_count, 1);

    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "playbackTransition",
                "transition": PlaybackTransition::Started {
                    report_id: "bell-r1".to_string(),
                    generation: GenerationId(1),
                }
            })
        ),
        SONORI_STATUS_OK
    );
    let snap_speaking = read_snapshot(rt);
    assert_eq!(snap_speaking.menu_bar.bell_state, SuzuBellState::Speaking);
    assert!(snap_speaking.now_playing.is_speaking);

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "toggleQuiet", "enabled": true })),
        SONORI_STATUS_OK
    );
    let snap_dnd = read_snapshot(rt);
    assert_eq!(snap_dnd.menu_bar.bell_state, SuzuBellState::DoNotDisturb);
    assert!(!snap_dnd.capsule.is_visible);

    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setSpeakerVoice",
                "speaker": agent,
                "voiceId": "openai:marin"
            })
        ),
        SONORI_STATUS_OK
    );
    let snap_voice = read_snapshot(rt);
    assert_eq!(snap_voice.voice_drawer.voice_picker.current_voice_id, "openai:marin");
    assert!(snap_voice.voice_drawer.voice_picker.can_reset_to_inherited);

    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "followPlatformVoice",
                "speaker": agent
            })
        ),
        SONORI_STATUS_OK
    );
    let snap_reset = read_snapshot(rt);
    assert!(!snap_reset.voice_drawer.voice_picker.can_reset_to_inherited);
    let card = snap_reset
        .lineup_wall
        .speakers
        .iter()
        .find(|s| s.identity == agent)
        .expect("project speaker present");
    assert!(matches!(card.voice_resolution.source, VoiceSource::Speaker(_)));

    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "toggleDrawerComboField",
                "field": "persona"
            })
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "selectDrawerTab", "tab": "announce" })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "selectSettingsTab", "tab": "status" })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "advanceOnboardingStep", "step": "voice" })),
        SONORI_STATUS_OK
    );

    let snap_ui = read_snapshot(rt);
    assert!(snap_ui.revision > last_rev);
    assert_eq!(
        snap_ui.voice_drawer.expanded_combo_field,
        Some(DrawerComboField::Persona)
    );
    assert_eq!(snap_ui.voice_drawer.active_tab, DrawerTabId::Announce);
    assert_eq!(snap_ui.settings.active_tab, SettingsTabId::Status);
    assert_eq!(snap_ui.settings.about.app_name, "VibeBuddy");
    assert_eq!(snap_ui.settings.about.version, "2.0.0");
    assert_eq!(snap_ui.settings.about.build, "75");
    assert_eq!(snap_ui.settings.about.license_spdx, "MIT");
    assert!(snap_ui.settings.about.update.auto_check_enabled);
    assert_eq!(snap_ui.onboarding.current_step, OnboardingStep::Voice);

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "selectSettingsTab", "tab": "about" })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setAutoCheckUpdates", "enabled": false })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "checkForUpdates" })),
        SONORI_STATUS_OK
    );

    let snap_about = read_snapshot(rt);
    assert_eq!(snap_about.settings.active_tab, SettingsTabId::About);
    assert!(!snap_about.settings.about.update.auto_check_enabled);

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn c_abi_credential_vault_actions_and_error_codes() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let rev0 = unsafe { sonori_runtime_poll_revision(rt) };
    assert_eq!(
        cred_action_json(
            rt,
            json!({
                "action": "saveVoiceKey",
                "provider": "openai",
                "secret": "openai-isolated-test-key"
            })
        ),
        SONORI_STATUS_OK
    );
    let snap1 = read_snapshot(rt);
    assert!(snap1.revision > rev0);
    let openai_row = snap1
        .settings
        .voices
        .providers
        .iter()
        .find(|p| p.provider == VoiceProvider::Openai)
        .expect("openai row");
    assert_eq!(
        openai_row.connection_state,
        ProviderConnectionState::Verified { env_managed: false }
    );

    assert_eq!(
        cred_action_json(
            rt,
            json!({
                "action": "deleteVoiceKey",
                "provider": "openai"
            })
        ),
        SONORI_STATUS_OK
    );
    let mut openai_after = snap1
        .settings
        .voices
        .providers
        .iter()
        .find(|p| p.provider == VoiceProvider::Openai)
        .cloned()
        .expect("openai row");
    for _ in 0..50 {
        let snap2 = read_snapshot(rt);
        let candidate = snap2
            .settings
            .voices
            .providers
            .iter()
            .find(|p| p.provider == VoiceProvider::Openai)
            .expect("openai row")
            .clone();
        if candidate.connection_state == ProviderConnectionState::NotConnected {
            openai_after = candidate;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(openai_after.connection_state, ProviderConnectionState::NotConnected);

    let provider_state = |snap: &WorkbenchSnapshot, p: VoiceProvider| {
        snap.settings.voices.providers.iter().find(|r| r.provider == p).unwrap().connection_state.clone()
    };
    assert_eq!(cred_action_json(rt, json!({ "action": "refreshCredentials" })), SONORI_STATUS_OK);
    assert_eq!(cred_action_json(rt, json!({ "action": "saveVoiceKey", "provider": "qwen", "secret": "qwen-test-key" })), SONORI_STATUS_OK);
    assert_eq!(cred_action_json(rt, json!({ "action": "saveSummaryKey", "provider": "deepseek", "secret": "ds-summary-key" })), SONORI_STATUS_OK);
    let after_summary_save = read_snapshot(rt);
    assert_eq!(after_summary_save.settings.voices.summary_provider, sonori_contract::SummaryProvider::Deepseek);
    assert!(after_summary_save.settings.voices.summary_connected);
    assert_eq!(provider_state(&after_summary_save, VoiceProvider::Deepseek), ProviderConnectionState::Verified { env_managed: false });

    assert_eq!(cred_action_json(rt, json!({ "action": "deleteSummaryKey", "provider": "deepseek" })), SONORI_STATUS_OK);
    let after_summary_delete = read_snapshot(rt);
    assert_eq!(provider_state(&after_summary_delete, VoiceProvider::Deepseek), ProviderConnectionState::NotConnected);
    assert!(after_summary_delete.settings.voices.summary_connected);

    assert_eq!(cred_action_json(rt, json!({ "action": "deleteVoiceKey", "provider": "qwen" })), SONORI_STATUS_OK);
    assert!(!read_snapshot(rt).settings.voices.summary_connected);

    assert_eq!(cred_action_json(rt, json!({ "action": "saveVoiceKey", "provider": "deepseek", "secret": "ds-audition-key" })), SONORI_STATUS_OK);
    assert_eq!(dispatch_json(rt, json!({ "intent": "triggerVoiceProviderAction", "provider": "deepseek", "action": "test" })), SONORI_STATUS_OK);
    let audition_start = std::time::Instant::now();
    while !matches!(provider_state(&read_snapshot(rt), VoiceProvider::Deepseek), ProviderConnectionState::IsolatedReady { .. }) {
        assert!(audition_start.elapsed() < std::time::Duration::from_secs(2));
        unsafe { sonori_runtime_poll_revision(rt) };
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(cred_action_json(rt, json!({ "action": "refreshCredentials" })), SONORI_STATUS_OK);
    assert!(matches!(provider_state(&read_snapshot(rt), VoiceProvider::Deepseek), ProviderConnectionState::IsolatedReady { .. }));

    assert_eq!(cred_action_json(rt, json!({ "action": "saveVoiceKey", "provider": "openai", "secret": "   " })), SONORI_STATUS_ERR_VALIDATION);
    let malformed = CString::new("{malformed").unwrap();
    assert_eq!(
        unsafe { sonori_runtime_dispatch_intent_json(rt, malformed.as_ptr()) },
        SONORI_STATUS_ERR_JSON
    );
    assert_eq!(
        unsafe { sonori_runtime_credential_action_json(rt, malformed.as_ptr()) },
        SONORI_STATUS_ERR_JSON
    );

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn c_abi_atomic_navigation_search_focus_retry_preview_and_launch_policy() {
    let cfg = CString::new(
        json!({
            "uiSmokeTest": true,
            "args": ["--qa-lifetime-seconds=45"]
        })
        .to_string(),
    )
    .unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let initial = read_snapshot(rt);
    assert_eq!(initial.launch_policy.hold_duration_seconds, Some(45));
    assert!(initial.launch_policy.should_run_resident_loop);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "openSettingsTo", "tab": "platforms", "platformId": "codex" })
        ),
        SONORI_STATUS_OK
    );
    let snap_settings = read_snapshot(rt);
    assert!(snap_settings.visible_windows.contains(&ShellWindowId::Settings));
    assert!(snap_settings
        .settings
        .sidebar_items
        .iter()
        .any(|item| item.id == SettingsTabId::Platforms && item.is_selected));
    assert!(snap_settings
        .settings
        .platforms
        .items
        .iter()
        .any(|p| p.id == "codex" && p.is_inspected));

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "openLineupTo", "platformId": "codex" })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "triggerShortcut", "shortcut": "search" })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "clearSearchFocus" })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "windowBecameKey", "window": "lineup" })),
        SONORI_STATUS_OK
    );
    let snap_lineup = read_snapshot(rt);
    assert!(snap_lineup.visible_windows.contains(&ShellWindowId::Lineup));
    assert_eq!(snap_lineup.key_window, Some(ShellWindowId::Lineup));
    assert!(!snap_lineup.lineup_wall.is_search_focused);

    let agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/retry".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setPlatformEnabled", "platformId": "codex", "enabled": true })
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "previewSpeaker", "speaker": agent })),
        SONORI_STATUS_OK
    );

    let ev = IngestEvent {
        report_id: "rep-retry-1".to_string(),
        agent,
        is_opening: false,
        body_text: "重试播报测试。".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_700_000_700,
        received_at_secs: 1_700_000_700,
        source_time_unknown: false,
        prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "playbackTransition",
                "transition": {
                    "transition": "failed",
                    "reportId": "rep-retry-1",
                    "generation": GenerationId(99),
                    "reasonCode": "合成超时"
                }
            })
        ),
        SONORI_STATUS_OK
    );
    let snap_failed = read_snapshot(rt);
    assert!(matches!(
        snap_failed.now_playing.phase,
        sonori_contract::PlaybackPhase::Failed { .. }
    ));

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "retryReport", "reportId": "rep-retry-1" })),
        SONORI_STATUS_OK
    );
    let snap_retried = read_snapshot(rt);
    assert!(!matches!(
        snap_retried.now_playing.phase,
        sonori_contract::PlaybackPhase::Failed { .. }
    ));

    unsafe { sonori_runtime_destroy(rt) };
}

fn drain_mobile_broadcasts(
    runtime: *mut sonori_host_api::SonoriRuntime,
) -> Vec<MobileBroadcastEvent> {
    let raw_ptr = unsafe { sonori_runtime_drain_mobile_broadcasts_json(runtime) };
    assert!(!raw_ptr.is_null(), "mobile broadcast json must not be null");
    let json_str = unsafe { CStr::from_ptr(raw_ptr) }
        .to_str()
        .expect("valid UTF-8 mobile broadcast JSON")
        .to_owned();
    unsafe { sonori_string_free(raw_ptr) };
    serde_json::from_str(&json_str).expect("valid Vec<MobileBroadcastEvent>")
}

#[test]
fn c_abi_mobile_broadcast_drain_test_intent_queue_cap_and_silent_bulletin() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    assert!(drain_mobile_broadcasts(rt).is_empty());

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "sendTestMobileBroadcast" })),
        SONORI_STATUS_OK
    );
    let drained = drain_mobile_broadcasts(rt);
    assert_eq!(drained.len(), 1);
    assert_eq!(drained[0].schema_version, MOBILE_BROADCAST_SCHEMA_VERSION);
    assert_eq!(drained[0].speaker_label, "VibeBuddy");
    assert_eq!(drained[0].audio_raw_base64, None);
    assert!(drain_mobile_broadcasts(rt).is_empty());

    for _ in 0..25 {
        assert_eq!(
            dispatch_json(rt, json!({ "intent": "sendTestMobileBroadcast" })),
            SONORI_STATUS_OK
        );
    }
    let capped = drain_mobile_broadcasts(rt);
    assert_eq!(capped.len(), MOBILE_BROADCAST_MAX_QUEUE_LEN);
    assert!(capped[0].id.ends_with("-7"));
    assert!(capped[19].id.ends_with("-26"));

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setPlatformEnabled", "platformId": "codex", "enabled": true })
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setBroadcastMode", "mode": "silentBulletin" })
        ),
        SONORI_STATUS_OK
    );
    let ev = IngestEvent {
        report_id: "silent-mobile-1".to_string(),
        agent: SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/Users/dev/vibebuddy".to_string(),
        },
        is_opening: false,
        body_text: "所有单元测试已通过，可以合并发布。".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_760_000_123,
        received_at_secs: 1_760_000_123,
        source_time_unknown: false,
        prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev })),
        SONORI_STATUS_OK
    );

    let start = std::time::Instant::now();
    let mut silent_events = Vec::new();
    while start.elapsed() < std::time::Duration::from_secs(2) && silent_events.is_empty() {
        silent_events = drain_mobile_broadcasts(rt);
        if silent_events.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    assert_eq!(silent_events.len(), 1);
    assert_eq!(silent_events[0].id, "silent-mobile-1");
    assert_eq!(silent_events[0].platform, "codex");
    assert_eq!(silent_events[0].platform_name, "Codex");
    assert_eq!(silent_events[0].speaker_label, "vibebuddy");
    assert_eq!(silent_events[0].audio_raw_base64, None);

    unsafe { sonori_runtime_destroy(rt) };
}

