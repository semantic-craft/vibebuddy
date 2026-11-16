use serde_json::json;
use sonori_contract::{
    ActivationPolicy, GenerationId, IngestEvent, OnboardingStep, PlaybackTransition,
    ProviderConnectionState, ShellWindowId, SpeakerIdentity, VoiceProvider, VoiceSource,
};
use sonori_host_api::{
    sonori_host_api_version, sonori_runtime_create_with_cli_json,
    sonori_runtime_credential_action_json, sonori_runtime_destroy,
    sonori_runtime_dispatch_intent_json, sonori_runtime_poll_revision,
    sonori_runtime_poll_surface_patch_json, sonori_runtime_snapshot_json,
    sonori_runtime_wakeup_fd, sonori_string_free, DrawerComboField, DrawerTabId, SettingsTabId,
    SuzuBellState, WorkbenchSnapshot, WorkbenchSurfacePatch, SONORI_HOST_API_VERSION,
    SONORI_STATUS_ERR_JSON, SONORI_STATUS_ERR_NULL_PTR, SONORI_STATUS_OK,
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

#[test]
fn c_abi_version_and_null_pointer_safety() {
    assert_eq!(sonori_host_api_version(), SONORI_HOST_API_VERSION);
    assert_eq!(unsafe { sonori_runtime_poll_revision(ptr::null_mut()) }, 0);
    assert!(unsafe { sonori_runtime_snapshot_json(ptr::null_mut()) }.is_null());
    assert!(unsafe { sonori_runtime_poll_surface_patch_json(ptr::null_mut(), 0) }.is_null());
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
    assert_eq!(initial.menu_bar.persona_chips.len(), 7);
    assert_eq!(initial.voice_drawer.style_groups.len(), 2);
    assert_eq!(initial.voice_drawer.style_groups[0].items.len(), 3);
    assert_eq!(initial.voice_drawer.style_groups[1].items.len(), 4);
    assert_eq!(initial.settings.sidebar_items.len(), 7);
    assert_eq!(initial.settings.voices.providers.len(), 9);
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
                "voice_id": "openai:marin"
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
    assert_eq!(snap_ui.settings.about.app_name, "Sonori");
    assert_eq!(snap_ui.settings.about.version, "0.18.0");
    assert_eq!(snap_ui.settings.about.build, "37");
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
                "provider": "grok",
                "secret": "xai-isolated-test-key"
            })
        ),
        SONORI_STATUS_OK
    );
    let snap1 = read_snapshot(rt);
    assert!(snap1.revision > rev0);
    let grok_row = snap1
        .settings
        .voices
        .providers
        .iter()
        .find(|p| p.provider == VoiceProvider::Grok)
        .expect("grok row");
    assert_eq!(
        grok_row.connection_state,
        ProviderConnectionState::Verified { env_managed: false }
    );

    assert_eq!(
        cred_action_json(
            rt,
            json!({
                "action": "deleteVoiceKey",
                "provider": "grok"
            })
        ),
        SONORI_STATUS_OK
    );
    let mut grok_after = snap1
        .settings
        .voices
        .providers
        .iter()
        .find(|p| p.provider == VoiceProvider::Grok)
        .cloned()
        .expect("grok row");
    for _ in 0..50 {
        let snap2 = read_snapshot(rt);
        let candidate = snap2
            .settings
            .voices
            .providers
            .iter()
            .find(|p| p.provider == VoiceProvider::Grok)
            .expect("grok row")
            .clone();
        if candidate.connection_state == ProviderConnectionState::NotConnected {
            grok_after = candidate;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(grok_after.connection_state, ProviderConnectionState::NotConnected);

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

    assert_eq!(cred_action_json(rt, json!({ "action": "saveVoiceKey", "provider": "grok", "secret": "   " })), SONORI_STATUS_ERR_JSON);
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
fn c_abi_silent_bulletin_projects_bell_state_overflow_and_non_dismissing_jump() {
    let cfg = CString::new(json!({ "uiSmokeTest": true, "lineupPreview": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setBroadcastMode", "mode": "silentBulletin" })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setPlatformEnabled", "platform_id": "codex", "enabled": true })),
        SONORI_STATUS_OK
    );

    let snap_silent = read_snapshot(rt);
    assert_eq!(snap_silent.menu_bar.bell_state, SuzuBellState::SilentBulletin);
    assert_eq!(snap_silent.menu_bar.status_headline, "静音简报");
    assert!(!snap_silent.bulletin.is_visible);

    let agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    for idx in 1..=4 {
        let sid = format!("sess-000{idx}");
        let ev = IngestEvent {
            report_id: format!("sb-rep-{idx}"),
            agent: agent.clone(),
            is_opening: false,
            body_text: format!("会话 {idx} 已完成重构与测试。"),
            task_context: Some("本轮指令=重构模块 | 执行动作=edit,check".to_string()),
            locator: Some(sonori_contract::SessionLocator {
                conversation_key: sonori_contract::ConversationKey::new("codex", &sid),
                cwd: Some("/Users/dev/sonori".to_string()),
                thread_id: Some(sid),
                ..Default::default()
            }),
            occurred_at_secs: 1_700_000_500 + idx,
            received_at_secs: 1_700_000_500 + idx,
            source_time_unknown: false, prepared_status: false,
        };
        assert_eq!(
            dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev })),
            SONORI_STATUS_OK
        );
    }

    let snap_loaded = read_snapshot(rt);
    assert!(snap_loaded.bulletin.is_visible);
    assert_eq!(snap_loaded.bulletin.visible_slips.len(), 3);
    assert_eq!(snap_loaded.bulletin.overflow_total, 1);
    assert_eq!(snap_loaded.bulletin.unread_count, 4);
    assert_eq!(snap_loaded.bulletin.overflow_badge_label.as_deref(), Some("+1 待阅"));
    assert_eq!(snap_loaded.menu_bar.status_headline, "静音简报 · 4 待阅");
    assert_eq!(snap_loaded.bulletin.visible_slips[0].session_disambiguator.as_deref(), Some("#0004"));

    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "activateBulletinSlip",
                "conversation_key": { "platform": "codex", "sessionKey": "sess-0004" }
            })
        ),
        SONORI_STATUS_OK
    );
    let snap_jumped = read_snapshot(rt);
    assert_eq!(snap_jumped.bulletin.visible_slips.len(), 3);
    assert_eq!(
        snap_jumped.bulletin.visible_slips[0].read_state,
        sonori_contract::SlipReadState::Visited
    );
    assert_eq!(snap_jumped.bulletin.unread_count, 3);

    let supersede_slot2 = IngestEvent {
        report_id: "sb-rep-2-turn2".to_string(),
        agent,
        is_opening: false,
        body_text: "第二槽位新进展已送达。".to_string(),
        task_context: None,
        locator: Some(sonori_contract::SessionLocator {
            conversation_key: sonori_contract::ConversationKey::new("codex", "sess-0002"),
            thread_id: Some("sess-0002".to_string()),
            ..Default::default()
        }),
        occurred_at_secs: 1_700_000_999,
        received_at_secs: 1_700_000_999,
        source_time_unknown: false, prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": supersede_slot2 })),
        SONORI_STATUS_OK
    );
    let snap_superseded = read_snapshot(rt);
    assert!(snap_superseded.bulletin.collapsed_badge_headline.contains("第二槽位新进展已送达"));

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn c_abi_hiding_menu_bar_closes_open_menu_panel_and_close_window_is_idempotent() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "toggleMenuPanel" })),
        SONORI_STATUS_OK
    );
    let snap_open = read_snapshot(rt);
    assert!(snap_open.menu_bar.is_panel_open);
    assert!(snap_open.visible_windows.contains(&ShellWindowId::MenuPanelPreview));

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setShowMenuBar", "show": false })),
        SONORI_STATUS_OK
    );
    let snap_hidden = read_snapshot(rt);
    assert!(!snap_hidden.menu_bar.is_panel_open);
    assert!(!snap_hidden.visible_windows.contains(&ShellWindowId::MenuPanelPreview));

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setShowMenuBar", "show": true })),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "toggleMenuPanel" })),
        SONORI_STATUS_OK
    );
    let snap_reopened = read_snapshot(rt);
    assert!(snap_reopened.menu_bar.is_panel_open);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "closeWindow", "window": "menuPanelPreview" })
        ),
        SONORI_STATUS_OK
    );
    let snap_closed1 = read_snapshot(rt);
    assert!(!snap_closed1.menu_bar.is_panel_open);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "closeWindow", "window": "menuPanelPreview" })
        ),
        SONORI_STATUS_OK
    );
    let snap_closed2 = read_snapshot(rt);
    assert!(!snap_closed2.menu_bar.is_panel_open);

    let agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/p1".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setPlatformEnabled",
                "platform_id": "codex",
                "enabled": true
            })
        ),
        SONORI_STATUS_OK
    );
    let ev1 = IngestEvent {
        report_id: "rep-cap-1".to_string(),
        agent: agent.clone(),
        is_opening: false,
        body_text: "第一条胶囊测试。".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_700_000_100,
        received_at_secs: 1_700_000_100,
        source_time_unknown: false, prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev1 })),
        SONORI_STATUS_OK
    );
    let snap_c1 = read_snapshot(rt);
    assert!(snap_c1.capsule.is_visible);
    let gen1 = snap_c1.capsule.dismissal_generation;

    let ev2 = IngestEvent {
        report_id: "rep-cap-2".to_string(),
        agent,
        is_opening: false,
        body_text: "第二条胶囊测试。".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_700_000_101,
        received_at_secs: 1_700_000_101,
        source_time_unknown: false, prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev2 })),
        SONORI_STATUS_OK
    );
    let snap_c2 = read_snapshot(rt);
    assert!(snap_c2.capsule.is_visible);
    let gen2 = snap_c2.capsule.dismissal_generation;
    assert_ne!(gen1, gen2);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "dismissCapsule", "generation": gen1 })
        ),
        SONORI_STATUS_OK
    );
    let snap_stale = read_snapshot(rt);
    assert!(snap_stale.capsule.is_visible);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "dismissCapsule", "generation": gen2 })
        ),
        SONORI_STATUS_OK
    );
    let snap_dismissed = read_snapshot(rt);
    assert!(!snap_dismissed.capsule.is_visible);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "dismissCapsule", "generation": gen2 })
        ),
        SONORI_STATUS_OK
    );
    let snap_dismissed_again = read_snapshot(rt);
    assert!(!snap_dismissed_again.capsule.is_visible);

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn c_abi_silent_bulletin_stop_playback_does_not_overwrite_skipped_with_played() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/p1".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setPlatformEnabled",
                "platform_id": "codex",
                "enabled": true
            })
        ),
        SONORI_STATUS_OK
    );

    let ev = IngestEvent {
        report_id: "rep-silent-1".to_string(),
        agent,
        is_opening: false,
        body_text: "准备播报的内容。".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_700_000_200,
        received_at_secs: 1_700_000_200,
        source_time_unknown: false, prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev })),
        SONORI_STATUS_OK
    );

    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setBroadcastMode",
                "mode": "silentBulletin"
            })
        ),
        SONORI_STATUS_OK
    );

    let snap_after_mode = read_snapshot(rt);
    assert_eq!(
        snap_after_mode.recent_deliveries[0].playback_state,
        sonori_contract::ReportPlaybackState::Skipped
    );

    std::thread::sleep(std::time::Duration::from_millis(120));

    let snap_after_wait = read_snapshot(rt);
    assert_eq!(
        snap_after_wait.recent_deliveries[0].playback_state,
        sonori_contract::ReportPlaybackState::Skipped
    );

    unsafe { sonori_runtime_destroy(rt) };
}

