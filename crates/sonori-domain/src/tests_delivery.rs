use super::*;
use sonori_contract::{CoreReducer, DomainCommand, DomainEffect, IngestEvent, SpeakerIdentity, UserIntent};

fn report(id: &str) -> IngestEvent {
    IngestEvent {
        report_id: id.to_string(),
        agent: SpeakerIdentity::platform_speaker("codex"),
        is_opening: false,
        body_text: format!("检查完成 {id}"),
        task_context: None,
        locator: None,
        occurred_at_secs: 100,
        received_at_secs: 100,
        source_time_unknown: false,
        prepared_status: false,
    }
}

#[test]
fn speaker_mute_gates_speech_but_retains_receipts() {
    let intent = UserIntent::SetSpeakerMuted {
        speaker: SpeakerIdentity::platform_speaker("codex"),
        muted: true,
    };
    let mut core = CoreState::default();
    assert!(core.apply(DomainCommand::ingest(report("audible")), 100).iter().any(|effect| matches!(effect, DomainEffect::SynthesizeAndSpeak { .. })));
    core.apply(DomainCommand::Intent(intent), 101);
    let effects = core.apply(DomainCommand::ingest(report("silent")), 102);
    assert!(!effects.iter().any(|effect| matches!(effect, DomainEffect::SynthesizeAndSpeak { .. })), "disabled preference still emitted speech");
    assert!(core.ephemeral.reports.iter().any(|receipt| receipt.report_id == "silent"));
    assert!(!core.ephemeral.queued_report_ids.contains(&"silent".to_string()));
}

#[test]
fn playback_policy_gating_suppresses_speech_while_retaining_inbox_and_bulletin() {
    let mut core = CoreState::default();
    core.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: sonori_contract::BroadcastMode::VoiceAndBulletin,
        }),
        10,
    );

    let assert_suppressed = |core: &mut CoreState, id: &str, now_secs: i64| {
        let mut ev = report(id);
        ev.occurred_at_secs = now_secs;
        ev.received_at_secs = now_secs;
        let effects = core.apply(DomainCommand::ingest(ev), now_secs);
        assert!(
            !effects.iter().any(|e| {
                matches!(e, DomainEffect::SynthesizeAndSpeak { .. })
                    || matches!(e, DomainEffect::PrepareEditorial(req) if req.speak_audio)
            }),
            "expected automatic speech suppressed for {id}, got {effects:?}"
        );
        assert!(core.ephemeral.reports.iter().any(|r| r.report_id == id));
        assert!(core
            .ephemeral
            .bulletin_board
            .entries
            .iter()
            .any(|slip| slip.report_id == id));
        assert!(!core.ephemeral.queued_report_ids.contains(&id.to_string()));
        assert_eq!(
            core.report_state(id),
            Some(sonori_contract::ReportPlaybackState::Skipped)
        );
    };

    let assert_audible = |core: &mut CoreState, id: &str, now_secs: i64| {
        let mut ev = report(id);
        ev.occurred_at_secs = now_secs;
        ev.received_at_secs = now_secs;
        let effects = core.apply(DomainCommand::ingest(ev), now_secs);
        assert!(
            effects.iter().any(|e| match e {
                DomainEffect::SynthesizeAndSpeak { .. } => true,
                DomainEffect::PrepareEditorial(req) => req.speak_audio,
                _ => false,
            }),
            "expected automatic speech enabled for {id}, got {effects:?}"
        );
    };

    core.apply(
        DomainCommand::Intent(UserIntent::ToggleQuiet { enabled: true }),
        20,
    );
    assert_suppressed(&mut core, "quiet-1", 100);
    core.apply(
        DomainCommand::Intent(UserIntent::ToggleQuiet { enabled: false }),
        21,
    );
    assert_audible(&mut core, "loud-1", 101);

    core.apply(
        DomainCommand::Intent(UserIntent::SetAutomaticSpeech { enabled: false }),
        22,
    );
    assert_suppressed(&mut core, "auto-off", 102);
    core.apply(
        DomainCommand::Intent(UserIntent::SetAutomaticSpeech { enabled: true }),
        23,
    );
    assert_audible(&mut core, "auto-on", 103);

    core.apply(
        DomainCommand::Intent(UserIntent::SetAnnouncesTurnFinish { enabled: false }),
        24,
    );
    assert_suppressed(&mut core, "finish-off", 104);
    core.apply(
        DomainCommand::Intent(UserIntent::SetAnnouncesTurnFinish { enabled: true }),
        25,
    );

    core.ephemeral.local_utc_offset_secs = 0;
    core.apply(
        DomainCommand::Intent(UserIntent::SetQuietHours {
            enabled: true,
            start_hour: 23,
            end_hour: 8,
        }),
        26,
    );
    assert_suppressed(&mut core, "qh-2330", 23 * 3600 + 1800);
    assert_suppressed(&mut core, "qh-0730", 7 * 3600 + 1800);
    assert_audible(&mut core, "qh-1200", 12 * 3600);
}

#[test]
fn platform_delivery_inherits_to_project_speakers_and_deserializes_null_entries() {
    let mut core = CoreState::default();
    let platform = SpeakerIdentity::platform_speaker("codex");
    let project = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    core.settings
        .speakers
        .insert(project.clone(), sonori_contract::SpeakerProfile::new(project.clone()));

    for intent in [
        UserIntent::SetSpeakerRate {
            speaker: platform.clone(),
            rate_milli: 1350,
        },
        UserIntent::SetSpeakerVolume {
            speaker: platform.clone(),
            volume_milli: 650,
        },
        UserIntent::SetSpeakerPersona {
            speaker: platform.clone(),
            persona_id: Some("serious".to_string()),
        },
        UserIntent::SetCustomDeliveryCue {
            speaker: platform.clone(),
            cue: "轻声".to_string(),
        },
        UserIntent::SelectReadingShape {
            speaker: platform,
            shape: sonori_contract::SummaryForm::Detailed,
        },
    ] {
        core.apply(DomainCommand::Intent(intent), 100);
    }

    let inherited = core.settings.resolve_delivery(&project);
    assert_eq!(inherited.rate_milli, 1350);
    assert_eq!(inherited.volume_milli, 650);
    assert_eq!(inherited.persona_id.as_deref(), Some("serious"));
    assert_eq!(inherited.custom_delivery_cue, "轻声");
    assert_eq!(
        inherited.reading_shape,
        Some(sonori_contract::SummaryForm::Detailed)
    );
    assert_eq!(
        core.settings.resolve_persona_id(&project).as_deref(),
        Some("serious")
    );

    core.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerRate {
            speaker: project.clone(),
            rate_milli: 1650,
        }),
        101,
    );
    let overridden = core.settings.resolve_delivery(&project);
    assert_eq!(overridden.rate_milli, 1650);
    assert_eq!(overridden.volume_milli, 650);
    assert_eq!(overridden.persona_id.as_deref(), Some("serious"));
    assert_eq!(overridden.custom_delivery_cue, "轻声");

    let null_json = r#"{
        "schemaVersion": 5,
        "speakerDelivery": null,
        "playback": {
            "quietHoursEnabled": true,
            "quietHoursStart": "23:00",
            "quietHoursEnd": "08:00",
            "announcesTurnStart": true,
            "introducesSessions": true
        }
    }"#;
    let parsed = DomainSettings::from_raw_state_json(null_json).unwrap();
    assert!(parsed.speaker_delivery.is_empty());
    assert!(parsed.playback.quiet_hours_enabled);
    assert_eq!(parsed.playback.quiet_hours_start, 23);
    assert_eq!(parsed.playback.quiet_hours_end, 8);
}

#[test]
fn session_only_delivery_override_resolves_when_project_and_platform_are_unset() {
    let mut core = CoreState::default();
    let session_speaker = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "session-alpha".to_string(),
    };
    for intent in [
        UserIntent::SetSpeakerRate {
            speaker: session_speaker.clone(),
            rate_milli: 1450,
        },
        UserIntent::SetSpeakerVolume {
            speaker: session_speaker.clone(),
            volume_milli: 550,
        },
        UserIntent::SetSpeakerMuted {
            speaker: session_speaker.clone(),
            muted: true,
        },
        UserIntent::SetSpeakerPersona {
            speaker: session_speaker.clone(),
            persona_id: Some("huola".to_string()),
        },
        UserIntent::SetCustomDeliveryCue {
            speaker: session_speaker.clone(),
            cue: "干脆".to_string(),
        },
        UserIntent::SelectReadingShape {
            speaker: session_speaker.clone(),
            shape: sonori_contract::SummaryForm::Standard,
        },
    ] {
        core.apply(DomainCommand::Intent(intent), 100);
    }

    let resolved = core.settings.resolve_delivery(&session_speaker);
    assert_eq!(resolved.rate_milli, 1450);
    assert_eq!(resolved.volume_milli, 550);
    assert!(resolved.muted);
    assert_eq!(resolved.persona_id.as_deref(), Some("huola"));
    assert_eq!(resolved.custom_delivery_cue, "干脆");
    assert_eq!(
        resolved.reading_shape,
        Some(sonori_contract::SummaryForm::Standard)
    );
}

#[test]
fn retired_coquettish_and_sultry_fall_back_to_standard_and_legacy_presets_migrate() {
    let legacy_json = r#"{
        "schemaVersion": 5,
        "bulletin": {
            "stylePreset": "actionBrief",
            "stylePrompt": " 先说风险 "
        },
        "playback": {
            "globalPersonaId": "coquettish"
        },
        "speakerDelivery": [
            {
                "speaker": { "source": "codex", "sessionId": "__platform__" },
                "personaId": "sultry",
                "deliveryId": "sultry"
            },
            {
                "speaker": { "source": "codex", "sessionId": "project:/Users/dev/sonori" },
                "personaId": "standard",
                "deliveryId": "huola"
            }
        ]
    }"#;
    let migrated = DomainSettings::from_raw_state_json(legacy_json).expect("legacy json migrates");
    assert_eq!(migrated.playback.global_persona_id.as_deref(), Some("shape.action"));
    assert_eq!(migrated.bulletin.style_prompt, "先说风险");

    let platform = SpeakerIdentity::platform_speaker("codex");
    let project = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    assert!(!migrated.speaker_delivery.contains_key(&platform));
    assert_eq!(migrated.resolve_persona_id(&platform).as_deref(), Some("shape.action"));
    assert_eq!(migrated.resolve_persona_id(&project).as_deref(), Some("huola"));

    let serialized = serde_json::to_string(&migrated).expect("serialize migrated");
    assert!(!serialized.contains("stylePreset"));
    assert!(!serialized.contains("deliveryId"));
    assert!(!serialized.contains("coquettish"));
    assert!(!serialized.contains("sultry"));
}

#[test]
fn set_speaker_persona_is_isolated_from_global_and_supports_reset_to_inherited() {
    let mut core = CoreState::default();
    let target = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    let peer = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/other".to_string(),
    };

    core.apply(
        DomainCommand::Intent(UserIntent::SetGlobalPersona {
            persona_id: Some("serious".to_string()),
        }),
        10,
    );
    core.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerPersona {
            speaker: target.clone(),
            persona_id: Some("huola".to_string()),
        }),
        11,
    );

    assert_eq!(core.settings.playback.global_persona_id.as_deref(), Some("serious"));
    assert_eq!(core.settings.resolve_persona_id(&target).as_deref(), Some("huola"));
    assert_eq!(core.settings.resolve_persona_id(&peer).as_deref(), Some("serious"));

    core.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerPersona {
            speaker: target.clone(),
            persona_id: Some("standard".to_string()),
        }),
        12,
    );
    assert_eq!(core.settings.resolve_persona_id(&target).as_deref(), Some("standard"));
    assert_eq!(core.settings.playback.global_persona_id.as_deref(), Some("serious"));

    core.apply(
        DomainCommand::Intent(UserIntent::SetCustomDeliveryCue {
            speaker: target.clone(),
            cue: "简短直接".to_string(),
        }),
        12,
    );
    core.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerPersona {
            speaker: target.clone(),
            persona_id: None,
        }),
        13,
    );
    assert_eq!(core.settings.resolve_persona_id(&target).as_deref(), Some("serious"));
    assert!(core.settings.resolve_delivery(&target).custom_delivery_cue.is_empty());
    assert!(!core.settings.speaker_delivery.contains_key(&target));
}

#[test]
fn custom_delivery_cue_isolates_across_personas_and_blocks_inherited_snapback_across_reload() {
    let mut core = CoreState::default();
    let platform = SpeakerIdentity::platform_speaker("codex");
    let project = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };

    core.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerPersona {
            speaker: platform.clone(),
            persona_id: Some("serious".to_string()),
        }),
        10,
    );
    core.apply(
        DomainCommand::Intent(UserIntent::SetCustomDeliveryCue {
            speaker: platform.clone(),
            cue: "四字格收尾".to_string(),
        }),
        11,
    );
    assert_eq!(core.settings.resolve_delivery(&project).custom_delivery_cue, "四字格收尾");

    core.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerPersona {
            speaker: project.clone(),
            persona_id: Some("huola".to_string()),
        }),
        12,
    );
    assert_eq!(core.settings.resolve_delivery(&project).custom_delivery_cue, "");

    core.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerPersona {
            speaker: project.clone(),
            persona_id: None,
        }),
        13,
    );
    assert_eq!(core.settings.resolve_delivery(&project).custom_delivery_cue, "四字格收尾");

    core.apply(
        DomainCommand::Intent(UserIntent::SetCustomDeliveryCue {
            speaker: project.clone(),
            cue: "   ".to_string(),
        }),
        14,
    );
    assert_eq!(
        core.settings.speaker_delivery.get(&project).and_then(|o| o.custom_delivery_cue.as_deref()),
        Some("")
    );
    assert_eq!(core.settings.resolve_delivery(&project).custom_delivery_cue, "");

    let raw = serde_json::to_string(&core.settings).expect("serialize settings");
    let reloaded = DomainSettings::from_raw_state_json(&raw).expect("reload settings");
    assert_eq!(reloaded.resolve_delivery(&project).custom_delivery_cue, "");
    assert_eq!(reloaded.resolve_delivery(&platform).custom_delivery_cue, "四字格收尾");
}

#[test]
fn toggle_quiet_and_silent_bulletin_emit_stop_playback_and_skip_queued_reports() {
    let mut core = CoreState::default();
    core.apply(DomainCommand::ingest(report("q-1")), 100);
    assert_eq!(
        core.report_state("q-1"),
        Some(sonori_contract::ReportPlaybackState::Queued)
    );

    let fx_quiet_on = core.apply(
        DomainCommand::Intent(UserIntent::ToggleQuiet { enabled: true }),
        101,
    );
    assert_eq!(fx_quiet_on, vec![DomainEffect::StopPlayback]);
    assert_eq!(
        core.report_state("q-1"),
        Some(sonori_contract::ReportPlaybackState::Skipped)
    );
    assert!(core.ephemeral.queued_report_ids.is_empty());

    let fx_quiet_off = core.apply(
        DomainCommand::Intent(UserIntent::ToggleQuiet { enabled: false }),
        102,
    );
    assert!(fx_quiet_off.is_empty());

    core.apply(DomainCommand::ingest(report("q-2")), 103);
    let fx_voice_bulletin = core.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: sonori_contract::BroadcastMode::VoiceAndBulletin,
        }),
        104,
    );
    assert_eq!(fx_voice_bulletin, vec![DomainEffect::PersistSettingsOnly]);
    assert_eq!(
        core.report_state("q-2"),
        Some(sonori_contract::ReportPlaybackState::Queued)
    );

    let fx_silent = core.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: sonori_contract::BroadcastMode::SilentBulletin,
        }),
        105,
    );
    assert_eq!(
        fx_silent,
        vec![
            DomainEffect::StopPlayback,
            DomainEffect::PersistSettingsOnly,
        ]
    );
    assert_eq!(
        core.report_state("q-2"),
        Some(sonori_contract::ReportPlaybackState::Skipped)
    );
    assert!(core.ephemeral.queued_report_ids.is_empty());
}
