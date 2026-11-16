use crate::{CoreState, DomainSettings};
use sonori_contract::{
    BroadcastMode, BulletinCapacity, BulletinContent, BulletinStage, BulletinSurface,
    ConversationKey, CoreReducer, CornerAnchor, DomainCommand, DomainEffect, GenerationId,
    IngestEvent, ReportPlaybackState, SessionLocator, SlipReadState, SpeakerIdentity, UserIntent,
};

fn make_event(
    report_id: &str,
    repo_path: &str,
    session_id: &str,
    body: &str,
    tty: Option<&str>,
    occurred_at_secs: i64,
) -> IngestEvent {
    IngestEvent {
        report_id: report_id.to_string(),
        agent: SpeakerIdentity {
            source: "codex".to_string(),
            session_id: format!("project:{repo_path}"),
        },
        is_opening: false,
        body_text: body.to_string(),
        task_context: Some("本轮指令=验证电报状态机 | 执行动作=cargo test".to_string()),
        locator: Some(SessionLocator {
            conversation_key: ConversationKey::new("codex", session_id),
            cwd: Some(repo_path.to_string()),
            thread_id: Some(session_id.to_string()),
            tty_device: tty.map(str::to_string),
            ..Default::default()
        }),
        occurred_at_secs,
        received_at_secs: occurred_at_secs,
        source_time_unknown: false,
        prepared_status: false,
    }
}

#[test]
fn silent_bulletin_emits_zero_tts_and_keeps_slip_visited_after_jump() {
    let mut state = CoreState::default();
    state.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::SilentBulletin,
        }),
        100,
    );
    state.apply(
        DomainCommand::Intent(UserIntent::SetBulletinStyle {
            prompt: "突出未决风险".to_string(),
        }),
        100,
    );
    state.apply(
        DomainCommand::Intent(UserIntent::SetCustomDeliveryCue {
            speaker: SpeakerIdentity {
                source: "codex".to_string(),
                session_id: "project:/Users/dev/sonori".to_string(),
            },
            cue: "先列代价".to_string(),
        }),
        100,
    );

    let effects = state.apply(
        DomainCommand::ingest(make_event(
            "rep-1",
            "/Users/dev/sonori",
            "sess-alpha",
            "已完成全部单元测试。请确认是否合并。",
            Some("/dev/ttys004"),
            105,
        )),
        105,
    );

    assert!(state.ephemeral.queued_report_ids.is_empty());
    assert_eq!(state.report_state("rep-1"), Some(ReportPlaybackState::Skipped));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, DomainEffect::SynthesizeAndSpeak { .. }))
    );
    assert_eq!(effects.len(), 1);
    match &effects[0] {
        DomainEffect::PrepareEditorial(req) => {
            assert!(!req.speak_audio);
            assert!(req.refine_bulletin);
            assert_eq!(req.style_prompt, "突出未决风险");
            assert_eq!(req.custom_delivery_cue, "先列代价");
            assert_eq!(req.conversation_key.session_key, "sess-alpha");
        }
        other => panic!("unexpected effect: {other:?}"),
    }

    let key = ConversationKey::new("codex", "sess-alpha");
    let jump_effects = state.apply(
        DomainCommand::Intent(UserIntent::ActivateBulletinSlip {
            conversation_key: key.clone(),
        }),
        110,
    );
    assert_eq!(jump_effects.len(), 1);
    match &jump_effects[0] {
        DomainEffect::FocusSession {
            conversation_key,
            locator,
        } => {
            assert_eq!(conversation_key, &key);
            assert_eq!(locator.tty_device.as_deref(), Some("/dev/ttys004"));
        }
        other => panic!("unexpected jump effect: {other:?}"),
    }

    let part = state
        .ephemeral
        .bulletin_board
        .partition(BulletinCapacity::Three);
    assert_eq!(part.visible.len(), 1);
    assert_eq!(part.visible[0].read_state, SlipReadState::Visited);
    assert_eq!(part.total_unread, 0);

    state.apply(
        DomainCommand::BulletinRefined {
            conversation_key: key.clone(),
            report_id: "rep-1".to_string(),
            generation: GenerationId(1),
            content: Box::new(BulletinContent {
                headline: "sonori · 全部测试通过待合并".to_string(),
                lead: "单元验证已完成，等待确认合并。".to_string(),
                highlights: vec!["风险：无".to_string()],
                spoken: None,
            }),
        },
        112,
    );
    let refined = &state.ephemeral.bulletin_board.entries[0];
    assert_eq!(refined.stage, BulletinStage::Refined);
    assert_eq!(refined.read_state, SlipReadState::Visited);
    assert_eq!(refined.content.headline, "sonori · 全部测试通过待合并");
}

#[test]
fn concurrent_repo_sessions_coexist_same_session_supersedes_and_overflow_demotes_visited() {
    let mut state = CoreState::default();
    state.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::SilentBulletin,
        }),
        200,
    );
    state.apply(
        DomainCommand::Intent(UserIntent::SetBulletinCapacity {
            capacity: BulletinCapacity::Three,
        }),
        200,
    );

    for (idx, sess) in ["sess-1", "sess-2", "sess-3"].iter().enumerate() {
        state.apply(
            DomainCommand::ingest(make_event(
                &format!("r-{idx}"),
                "/Users/dev/sonori",
                sess,
                &format!("会话 {sess} 第一轮完成。"),
                None,
                210 + idx as i64,
            )),
            210 + idx as i64,
        );
    }

    let p3 = state
        .ephemeral
        .bulletin_board
        .partition(BulletinCapacity::Three);
    assert_eq!(p3.visible.len(), 3);
    assert_eq!(p3.overflow_total, 0);

    state.apply(
        DomainCommand::Intent(UserIntent::ActivateBulletinSlip {
            conversation_key: ConversationKey::new("codex", "sess-2"),
        }),
        220,
    );

    state.apply(
        DomainCommand::ingest(make_event(
            "r-4",
            "/Users/dev/sonori",
            "sess-4",
            "第四个会话完成。",
            None,
            225,
        )),
        225,
    );

    let p4 = state
        .ephemeral
        .bulletin_board
        .partition(BulletinCapacity::Three);
    assert_eq!(p4.visible.len(), 3);
    assert_eq!(p4.overflow_total, 1);
    assert!(
        p4.visible
            .iter()
            .all(|s| s.read_state == SlipReadState::Unread),
        "visited slip sess-2 should demote to overflow so all 3 unread slips remain visible"
    );

    state.apply(
        DomainCommand::ingest(make_event(
            "r-2-turn2",
            "/Users/dev/sonori",
            "sess-2",
            "会话 sess-2 第二轮新回报。",
            None,
            230,
        )),
        230,
    );
    assert_eq!(state.ephemeral.bulletin_board.entries.len(), 4);
    let promoted = &state.ephemeral.bulletin_board.entries[0];
    assert_eq!(promoted.conversation_key.session_key, "sess-2");
    assert_eq!(promoted.read_state, SlipReadState::Unread);
    assert_eq!(promoted.turn_count, 2);

    state.apply(
        DomainCommand::Intent(UserIntent::DismissBulletinSlip {
            conversation_key: ConversationKey::new("codex", "sess-2"),
        }),
        235,
    );
    let after_dismiss = state
        .ephemeral
        .bulletin_board
        .partition(BulletinCapacity::Three);
    assert_eq!(after_dismiss.visible.len(), 3);
    assert_eq!(after_dismiss.overflow_total, 0);
}

#[test]
fn domain_settings_persists_bulletin_preferences_without_leaking_slips_or_locators() {
    let mut state = CoreState::default();
    state.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::SilentBulletin,
        }),
        300,
    );
    state.apply(
        DomainCommand::Intent(UserIntent::SetBulletinSurface {
            surface: BulletinSurface::CornerStack,
        }),
        300,
    );
    state.apply(
        DomainCommand::Intent(UserIntent::SetBulletinAnchor {
            anchor: CornerAnchor::CustomNormalized {
                x_milli: 1400,
                y_milli: 820,
                grow_downward: false,
            },
        }),
        300,
    );
    state.apply(
        DomainCommand::ingest(make_event(
            "secret-rep",
            "/Users/dev/private-repo",
            "secret-sess-99",
            "敏感正文绝不能落盘。",
            Some("/dev/ttys009"),
            305,
        )),
        305,
    );

    let stored = state.stored_settings();
    let json = serde_json::to_string(&stored).expect("serialize settings");
    assert!(!json.contains("敏感正文"));
    assert!(!json.contains("secret-sess-99"));
    assert!(!json.contains("ttys009"));

    let reloaded = DomainSettings::from_raw_state_json(&json).expect("reload settings");
    assert_eq!(reloaded.bulletin.mode, BroadcastMode::SilentBulletin);
    assert_eq!(reloaded.bulletin.surface, BulletinSurface::CornerStack);
    assert_eq!(
        reloaded.bulletin.anchor,
        CornerAnchor::CustomNormalized {
            x_milli: 1000,
            y_milli: 820,
            grow_downward: false,
        }
    );
}

#[test]
fn legacy_grok_summary_provider_deserializes_as_none_and_triage_setting_persists() {
    let grok_json = r#"{"schemaVersion":3,"summaryProvider":"grok"}"#;
    let migrated = DomainSettings::from_raw_state_json(grok_json).expect("legacy grok migrates");
    assert_eq!(migrated.summary_provider, None);
    assert_eq!(migrated.summary_provider(), sonori_contract::SummaryProvider::Openai);

    let null_json = r#"{"schemaVersion":3,"summaryProvider":null}"#;
    let nulls = DomainSettings::from_raw_state_json(null_json).expect("null migrates");
    assert_eq!(nulls.summary_provider, None);

    let valid_json = r#"{"schemaVersion":3,"summaryProvider":"deepseek"}"#;
    let valid = DomainSettings::from_raw_state_json(valid_json).expect("deepseek loads");
    assert_eq!(valid.summary_provider, Some(sonori_contract::SummaryProvider::Deepseek));

    let mut state = CoreState::default();
    state.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::VoiceAndBulletin,
        }),
        399,
    );
    let effects = state.apply(
        DomainCommand::Intent(UserIntent::SetDecisionTriageEnabled { enabled: true }),
        400,
    );
    assert!(state.settings.bulletin.decision_triage_enabled);
    assert!(effects.contains(&DomainEffect::PersistSettingsOnly));

    state.apply(
        DomainCommand::Intent(UserIntent::SetGlobalPersona {
            persona_id: Some("huola".to_string()),
        }),
        401,
    );
    let ingest_effects = state.apply(
        DomainCommand::ingest(make_event(
            "rep-persona",
            "/Users/dev/sonori",
            "sess-persona",
            "全部测试通过，是否合并？",
            None,
            402,
        )),
        402,
    );
    let editorial = ingest_effects
        .iter()
        .find_map(|eff| match eff {
            DomainEffect::PrepareEditorial(req) => Some(req),
            _ => None,
        })
        .expect("editorial prepared");
    assert_eq!(editorial.persona_id.as_deref(), Some("huola"));
}
