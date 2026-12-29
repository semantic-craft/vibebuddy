use super::{dispatch_json, read_snapshot};
use serde_json::json;
use sonori_contract::{IngestEvent, ShellWindowId, SpeakerIdentity};
use sonori_host_api::{
    sonori_runtime_create_with_cli_json, sonori_runtime_destroy, SuzuBellState, SONORI_STATUS_OK,
};
use std::ffi::CString;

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
        dispatch_json(rt, json!({ "intent": "setPlatformEnabled", "platformId": "codex", "enabled": true })),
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
            source_time_unknown: false,
            prepared_status: false,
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
    assert_eq!(
        snap_loaded.bulletin.visible_slips[0]
            .session_disambiguator
            .as_deref(),
        Some("#0004")
    );

    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "activateBulletinSlip",
                "conversationKey": { "platform": "codex", "sessionKey": "sess-0004" }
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
        source_time_unknown: false,
        prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": supersede_slot2 })),
        SONORI_STATUS_OK
    );
    let snap_superseded = read_snapshot(rt);
    assert!(snap_superseded
        .bulletin
        .collapsed_badge_headline
        .contains("第二槽位新进展已送达"));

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
                "platformId": "codex",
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
        source_time_unknown: false,
        prepared_status: false,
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
        source_time_unknown: false,
        prepared_status: false,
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
                "platformId": "codex",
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

    // Exercise a late completion explicitly, then fence the audio queue with
    // an isolated audition submitted after StopPlayback.
    assert_eq!(dispatch_json(rt, json!({
        "intent": "playbackTransition",
        "transition": sonori_contract::PlaybackTransition::Finished {
            report_id: "rep-silent-1".into(),
            generation: sonori_contract::GenerationId(1),
        }
    })), SONORI_STATUS_OK);
    assert_eq!(super::cred_action_json(rt, json!({
        "action": "saveVoiceKey", "provider": "deepseek", "secret": "fixture"
    })), SONORI_STATUS_OK);
    assert_eq!(dispatch_json(rt, json!({
        "intent": "triggerVoiceProviderAction", "provider": "deepseek", "action": "test"
    })), SONORI_STATUS_OK);
    super::await_isolated_audition(rt);

    let snap_after_wait = read_snapshot(rt);
    assert_eq!(
        snap_after_wait.recent_deliveries[0].playback_state,
        sonori_contract::ReportPlaybackState::Skipped
    );

    unsafe { sonori_runtime_destroy(rt) };
}
