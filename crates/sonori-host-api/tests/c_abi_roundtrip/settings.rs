use super::*;
use std::path::{Path, PathBuf};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn delivery_and_summary_preferences_survive_runtime_reload() {
    let guard = TempDirGuard::new("sonori-settings-reload");
    let root = guard.path();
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
}

#[test]
fn playback_policy_state_json_reload_corrupt_error_and_voice_summary_roundtrip() {
    let guard = TempDirGuard::new("sonori-cabi-playback-policy");
    let root = guard.path();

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
    assert!(audible.now_playing.voice_summary.contains("元气捧场"));
    assert!(audible.now_playing.voice_summary.contains("1.3x"));
    assert!(!audible.capsule.is_visible);
    unsafe { sonori_runtime_destroy(runtime) };

    std::fs::write(root.join("state.json"), "{ bad json").unwrap();
    let corrupt_rt = unsafe { sonori_runtime_create_with_cli_json(config.as_ptr()) };
    assert!(!corrupt_rt.is_null());
    let corrupt_snap = read_snapshot(corrupt_rt);
    assert!(corrupt_snap.settings.status.last_error.is_some());
    unsafe { sonori_runtime_destroy(corrupt_rt) };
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
            .style_groups
            .iter()
            .flat_map(|g| g.items.iter())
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
            .style_groups
            .iter()
            .flat_map(|g| g.items.iter())
            .find(|c| c.is_selected)
            .map(|c| c.id.as_str()),
        Some("sajiao")
    );

    unsafe { sonori_runtime_destroy(runtime) };
}

#[test]
fn c_abi_skip_playback_clears_speaking_and_preserves_following_queued_item() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setPlatformEnabled", "platform_id": "codex", "enabled": true })),
        SONORI_STATUS_OK
    );
    assert_eq!(dispatch_json(rt, json!({ "intent": "setPaused", "paused": true })), SONORI_STATUS_OK);

    let agent = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    for (idx, id) in [(1, "rep-skip-1"), (2, "rep-skip-2")] {
        let ev = IngestEvent {
            report_id: id.to_string(),
            agent: agent.clone(),
            is_opening: false,
            body_text: format!("待跳过测试回报 {idx}"),
            task_context: None,
            locator: None,
            occurred_at_secs: 1_700_000_300 + idx,
            received_at_secs: 1_700_000_300 + idx,
            source_time_unknown: false,
            prepared_status: false,
        };
        assert_eq!(dispatch_json(rt, json!({ "intent": "ingestReport", "event": ev })), SONORI_STATUS_OK);
    }

    assert_eq!(dispatch_json(rt, json!({ "intent": "setPaused", "paused": false })), SONORI_STATUS_OK);
    let started = PlaybackTransition::Started {
        report_id: "rep-skip-1".to_string(),
        generation: GenerationId(1),
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "playbackTransition", "transition": started })),
        SONORI_STATUS_OK
    );

    let speaking = read_snapshot(rt);
    assert_eq!(speaking.menu_bar.bell_state, SuzuBellState::Speaking);
    assert_eq!(speaking.menu_bar.pending_queue_count, 2);
    assert_eq!(speaking.now_playing.active_report_id.as_deref(), Some("rep-skip-1"));

    assert_eq!(dispatch_json(rt, json!({ "intent": "skipPlayback" })), SONORI_STATUS_OK);

    let after_skip = read_snapshot(rt);
    assert_ne!(after_skip.menu_bar.bell_state, SuzuBellState::Speaking);
    assert_eq!(after_skip.menu_bar.bell_state, SuzuBellState::Pending);
    assert_eq!(after_skip.menu_bar.pending_queue_count, 1);
    assert_eq!(after_skip.now_playing.active_report_id.as_deref(), Some("rep-skip-2"));
    let state_of = |id: &str| {
        after_skip
            .recent_deliveries
            .iter()
            .find(|d| d.report_id == id)
            .expect("delivery present")
            .playback_state
    };
    assert_eq!(state_of("rep-skip-1"), sonori_contract::ReportPlaybackState::Skipped);
    assert_eq!(state_of("rep-skip-2"), sonori_contract::ReportPlaybackState::Queued);

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn unified_style_groups_custom_prompts_and_legacy_retirement_roundtrip() {
    let guard = TempDirGuard::new("sonori-cabi-styles");
    let root = guard.path();
    std::fs::write(
        root.join("state.json"),
        json!({
            "schemaVersion": 5,
            "playback": { "globalPersonaId": "coquettish" },
            "bulletin": { "stylePreset": "actionBrief", "stylePrompt": "先报耗时" }
        })
        .to_string(),
    )
    .unwrap();

    let cfg = CString::new(
        json!({"uiSmokeTest": true, "lineupPreview": true, "dataDirectory": root}).to_string(),
    )
    .unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let migrated = read_snapshot(rt);
    assert_eq!(
        migrated.settings.personas.global_persona_id.as_deref(),
        Some("shape.action")
    );
    assert_eq!(migrated.settings.personas.style_prompt, "先报耗时");
    assert_eq!(
        migrated.settings.announce.bulletin.current_style_title,
        "行动急电 · 含补充要求"
    );
    assert_eq!(migrated.settings.personas.style_groups.len(), 2);
    assert_eq!(migrated.settings.personas.style_groups[0].title, "纪实文体");
    assert_eq!(migrated.settings.personas.style_groups[1].title, "角色口吻");
    let editorial_ids: Vec<&str> = migrated.settings.personas.style_groups[0]
        .items
        .iter()
        .map(|i| i.id.as_str())
        .collect();
    let character_ids: Vec<&str> = migrated.settings.personas.style_groups[1]
        .items
        .iter()
        .map(|i| i.id.as_str())
        .collect();
    assert_eq!(editorial_ids, ["standard", "serious", "shape.action"]);
    assert_eq!(character_ids, ["huola", "sajiao", "reviewer", "butler"]);

    let target = json!({"source": "codex", "sessionId": "project:/Users/dev/sonori"});
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setSpeakerPersona", "speaker": target, "persona_id": "reviewer"})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setCustomDeliveryCue", "speaker": target, "cue": "直指回归代价"})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setBulletinStyle", "prompt": "保留耗时数字"})
        ),
        SONORI_STATUS_OK
    );
    let updated = read_snapshot(rt);
    assert_eq!(updated.settings.personas.style_prompt, "保留耗时数字");
    let persona_row = updated
        .voice_drawer
        .combo_rows
        .iter()
        .find(|r| r.field == DrawerComboField::Persona)
        .expect("persona row");
    assert!(persona_row.is_overridden);
    assert!(persona_row.summary_label.contains("毒舌主审"));
    assert!(persona_row.summary_label.contains("直指回归代价"));

    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setSpeakerPersona", "speaker": target, "persona_id": null})
        ),
        SONORI_STATUS_OK
    );
    let reset = read_snapshot(rt);
    assert!(reset.voice_drawer.delivery_cue.is_empty());
    let reset_row = reset
        .voice_drawer
        .combo_rows
        .iter()
        .find(|r| r.field == DrawerComboField::Persona)
        .expect("persona row");
    assert!(!reset_row.is_overridden);

    let platform = json!({"source": "codex", "sessionId": "__platform__"});
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setSpeakerPersona", "speaker": platform, "persona_id": "serious"})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setCustomDeliveryCue", "speaker": platform, "cue": "平台严肃提示"})
        ),
        SONORI_STATUS_OK
    );
    let inherited = read_snapshot(rt);
    assert_eq!(inherited.voice_drawer.delivery_cue, "平台严肃提示");

    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setSpeakerPersona", "speaker": target, "persona_id": "huola"})
        ),
        SONORI_STATUS_OK
    );
    let cross_persona = read_snapshot(rt);
    assert_eq!(cross_persona.voice_drawer.delivery_cue, "");
    assert!(cross_persona.voice_drawer.sample.synthesis_instruction.contains("style=huola"));
    assert_eq!(
        cross_persona.voice_drawer.sample.sample_text,
        sonori_contract::BroadcastStyle::Huola.preview_sample()
    );

    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setSpeakerPersona", "speaker": target, "persona_id": null})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setCustomDeliveryCue", "speaker": target, "cue": "项目补充 "})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setBulletinStyle", "prompt": "全局补充 "})
        ),
        SONORI_STATUS_OK
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "selectReadingShape", "speaker": target, "shape": "short"})
        ),
        SONORI_STATUS_OK
    );
    let live_typing = read_snapshot(rt);
    assert_eq!(live_typing.voice_drawer.delivery_cue, "项目补充 ");
    assert_eq!(live_typing.settings.personas.style_prompt, "全局补充 ");
    let own_cue_row = live_typing
        .voice_drawer
        .combo_rows
        .iter()
        .find(|r| r.field == DrawerComboField::Persona)
        .expect("persona row");
    assert_eq!(own_cue_row.source_badge, "当前覆盖");
    assert_eq!(own_cue_row.summary_label, "新闻联播 · 项目补充");
    let shape_row = live_typing
        .voice_drawer
        .combo_rows
        .iter()
        .find(|r| r.field == DrawerComboField::Shape)
        .expect("shape row");
    assert_eq!(shape_row.summary_label, "简短");

    assert_eq!(
        dispatch_json(
            rt,
            json!({"intent": "setCustomDeliveryCue", "speaker": target, "cue": ""})
        ),
        SONORI_STATUS_OK
    );
    let cleared = read_snapshot(rt);
    assert_eq!(cleared.voice_drawer.delivery_cue, "");
    let cleared_row = cleared
        .voice_drawer
        .combo_rows
        .iter()
        .find(|r| r.field == DrawerComboField::Persona)
        .expect("persona row");
    assert_eq!(cleared_row.source_badge, "当前覆盖");
    assert_eq!(cleared_row.summary_label, "新闻联播");

    unsafe { sonori_runtime_destroy(rt) };
    let reloaded_rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!reloaded_rt.is_null());
    let after_reload = read_snapshot(reloaded_rt);
    assert_eq!(after_reload.voice_drawer.delivery_cue, "");
    assert_eq!(after_reload.settings.personas.style_prompt, "全局补充");

    unsafe { sonori_runtime_destroy(reloaded_rt) };
}
