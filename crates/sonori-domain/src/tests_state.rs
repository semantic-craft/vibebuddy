use crate::settings::{is_platform_enabled, platform_awaits_opt_in, set_platform_enabled, DomainSettings};
use crate::speaker::{dropped_report_ids, RetainedReport};
use crate::CoreState;
use serde::Deserialize;
use sonori_contract::{
    canonical_platforms_slice, CoreReducer, DomainCommand, DomainEffect, GenerationId, IngestEvent,
    PlatformDescriptor, PlaybackTransition, ReportPlaybackState, RetentionLimits,
    SourcePreferences, SpeakerIdentity, SpeakerProfile, UserIntent, VoiceResolution, VoiceSource,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenFile {
    platforms: Vec<PlatformDescriptor>,
    retention_limits: RetentionLimits,
    enablement_vectors: Vec<EnablementVector>,
    retention_vectors: Vec<RetentionVector>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EnablementVector {
    description: String,
    enabled: Vec<String>,
    disabled: Vec<String>,
    expected_enabled_ids: Vec<String>,
    expected_awaits_opt_in_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RetentionVector {
    description: String,
    now_secs: i64,
    limits: RetentionLimits,
    pinned: Vec<SpeakerIdentity>,
    queued: Vec<String>,
    reports: Vec<RetainedReport>,
    expected_dropped_ids: Vec<String>,
}

fn load_golden() -> GoldenFile {
    let raw = include_str!("../../../tests/golden/domain_invariants.json");
    serde_json::from_str(raw).expect("valid golden JSON")
}

#[test]
fn canonical_platforms_match_golden_registry() {
    let golden = load_golden();
    assert_eq!(canonical_platforms_slice(), golden.platforms.as_slice());
    assert_eq!(RetentionLimits::LIVE, golden.retention_limits);
}

#[test]
fn platform_enablement_matches_golden_vectors() {
    let golden = load_golden();
    let platforms = canonical_platforms_slice();
    for vec in golden.enablement_vectors {
        let prefs = SourcePreferences {
            hook_enabled_sources: vec.enabled.into_iter().collect(),
            hook_disabled_sources: vec.disabled.into_iter().collect(),
        };
        let actual_enabled: Vec<String> = platforms
            .iter()
            .filter(|p| is_platform_enabled(p, &prefs))
            .map(|p| p.id.clone())
            .collect();
        let actual_awaits: Vec<String> = platforms
            .iter()
            .filter(|p| platform_awaits_opt_in(p, &prefs))
            .map(|p| p.id.clone())
            .collect();
        assert_eq!(
            actual_enabled, vec.expected_enabled_ids,
            "enablement mismatch in {}",
            vec.description
        );
        assert_eq!(
            actual_awaits, vec.expected_awaits_opt_in_ids,
            "awaits_opt_in mismatch in {}",
            vec.description
        );
    }
}

#[test]
fn live_retention_matches_golden_vectors() {
    let golden = load_golden();
    for vec in golden.retention_vectors {
        let pinned: BTreeSet<SpeakerIdentity> = vec.pinned.into_iter().collect();
        let queued: BTreeSet<String> = vec.queued.into_iter().collect();
        let dropped = dropped_report_ids(
            &vec.reports,
            vec.now_secs,
            &pinned,
            &queued,
            vec.limits,
        );
        let expected: BTreeSet<String> = vec.expected_dropped_ids.into_iter().collect();
        assert_eq!(dropped, expected, "retention mismatch in {}", vec.description);
    }
}

#[test]
fn speaker_and_voice_inheritance_and_app_store_snapshot_follow_hierarchy() {
    let mut settings = DomainSettings::default();
    let codex_plat = SpeakerIdentity::platform_speaker("codex");
    let codex_proj = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    let codex_sess = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-1".to_string(),
    };

    settings
        .platform_defaults
        .insert("codex".to_string(), "openai:marin".to_string());
    settings
        .speakers
        .insert(codex_plat.clone(), SpeakerProfile::new(codex_plat.clone()));
    settings
        .speakers
        .insert(codex_proj.clone(), SpeakerProfile::new(codex_proj.clone()));
    settings.speakers.insert(
        codex_sess.clone(),
        SpeakerProfile {
            identity: codex_sess.clone(),
            project_speaker: Some(codex_proj.clone()),
            overrides_defaults: false,
            custom_voice: None,
        },
    );

    let plat_res = settings.resolve_voice(&codex_plat, "edge:xiaoxiao");
    assert_eq!(plat_res.voice_id, "openai:marin");
    assert_eq!(plat_res.source, VoiceSource::PlatformDefault);

    let proj_res = settings.resolve_voice(&codex_proj, "edge:xiaoxiao");
    assert_eq!(proj_res.voice_id, "openai:marin");
    assert_eq!(proj_res.source, VoiceSource::Speaker(codex_plat.clone()));

    let sess_res = settings.resolve_voice(&codex_sess, "edge:xiaoxiao");
    assert_eq!(sess_res.voice_id, "openai:marin");
    assert_eq!(sess_res.source, VoiceSource::Speaker(codex_proj.clone()));

    let proj_entry = settings.speakers.get_mut(&codex_proj).unwrap();
    proj_entry.overrides_defaults = true;
    proj_entry.custom_voice = Some("qwen:cherry".to_string());

    let proj_own = settings.resolve_voice(&codex_proj, "edge:xiaoxiao");
    assert_eq!(proj_own.voice_id, "qwen:cherry");
    assert_eq!(proj_own.source, VoiceSource::Own);

    let sess_via_proj = settings.resolve_voice(&codex_sess, "edge:xiaoxiao");
    assert_eq!(sess_via_proj.voice_id, "qwen:cherry");
    assert_eq!(sess_via_proj.source, VoiceSource::Speaker(codex_proj));

    let core = CoreState::from_settings(settings);
    let rich = core.app_store_snapshot("edge:xiaoxiao");
    assert_eq!(rich.platforms.len(), 4);
    assert_eq!(rich.speakers.len(), 3);
}

#[test]
fn completion_skips_queued_opening_for_same_session_but_preserves_playing_opening() {
    let mut state = CoreState::default();
    let sess_a = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-a".to_string(),
    };
    let sess_b = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-b".to_string(),
    };

    state.apply(
        DomainCommand::ingest(IngestEvent {
            report_id: "open-a1".to_string(),
            agent: sess_a.clone(),
            is_opening: true,
            body_text: "开始检查代码".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 100,
            received_at_secs: 100,
            source_time_unknown: false,
            prepared_status: false,
        }),
        100,
    );
    state.apply(
        DomainCommand::ingest(IngestEvent {
            report_id: "open-b1".to_string(),
            agent: sess_b.clone(),
            is_opening: true,
            body_text: "另一个会话的开场".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 101,
            received_at_secs: 101,
            source_time_unknown: false,
            prepared_status: false,
        }),
        101,
    );
    assert_eq!(
        state.report_state("open-a1"),
        Some(ReportPlaybackState::Queued)
    );
    state.apply(
        DomainCommand::ingest(IngestEvent {
            report_id: "done-a1".to_string(),
            agent: sess_a,
            is_opening: false,
            body_text: "检查完成，测试全部通过。".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 105,
            received_at_secs: 105,
            source_time_unknown: false,
            prepared_status: false,
        }),
        105,
    );
    assert_eq!(state.report_state("open-a1"), Some(ReportPlaybackState::Skipped));
    assert_eq!(state.report_state("open-b1"), Some(ReportPlaybackState::Queued));
    assert_eq!(
        state.ephemeral.queued_report_ids,
        vec!["open-b1".to_string(), "done-a1".to_string()]
    );

    state.apply(
        DomainCommand::Playback(PlaybackTransition::Started {
            report_id: "open-b1".to_string(),
            generation: GenerationId(2),
        }),
        106,
    );
    state.apply(
        DomainCommand::ingest(IngestEvent {
            report_id: "done-b1".to_string(),
            agent: sess_b.clone(),
            is_opening: false,
            body_text: "会话 B 完成。".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 107,
            received_at_secs: 107,
            source_time_unknown: false,
            prepared_status: false,
        }),
        107,
    );
    assert_eq!(state.report_state("open-b1"), Some(ReportPlaybackState::Playing));

    state.apply(
        DomainCommand::Playback(PlaybackTransition::Finished {
            report_id: "done-b1".to_string(),
            generation: GenerationId(4),
        }),
        108,
    );
    let repeat_effects = state.apply(
        DomainCommand::ingest(IngestEvent {
            report_id: "done-b2".to_string(),
            agent: sess_b,
            is_opening: false,
            body_text: "会话 B 完成。".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 109,
            received_at_secs: 109,
            source_time_unknown: false,
            prepared_status: false,
        }),
        109,
    );
    assert_eq!(repeat_effects.len(), 1);
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenDomainStateFile {
    voice_inheritance_vectors: Vec<VoiceInheritanceVector>,
    intake_lifecycle_vectors: Vec<IntakeLifecycleVector>,
    persistence_sanitization_vectors: Vec<PersistenceSanitizationVector>,
    persona_inheritance_vectors: Vec<PersonaInheritanceVector>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersonaAssignmentVector {
    speaker: SpeakerIdentity,
    persona_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersonaInheritanceVector {
    description: String,
    global_persona_id: Option<String>,
    speaker_personas: Vec<PersonaAssignmentVector>,
    target: SpeakerIdentity,
    expected_resolved_persona: Option<String>,
    expected_global_persona: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VoiceInheritanceVector {
    description: String,
    system_default_voice: String,
    platform_defaults: BTreeMap<String, String>,
    speakers: Vec<SpeakerProfile>,
    target: SpeakerIdentity,
    expected_resolved_speaker: SpeakerIdentity,
    expected_resolution: VoiceResolution,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum GoldenIntakeStep {
    #[serde(rename_all = "camelCase")]
    Ingest {
        report_id: String,
        agent: SpeakerIdentity,
        is_opening: bool,
        body_text: String,
        occurred_at_secs: i64,
        received_at_secs: i64,
        source_time_unknown: bool,
    },
    #[serde(rename_all = "camelCase")]
    Playback {
        transition: String,
        report_id: String,
        generation: u64,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IntakeLifecycleVector {
    description: String,
    initial_enabled_platforms: Vec<String>,
    steps: Vec<GoldenIntakeStep>,
    expected_queued_report_ids: Vec<String>,
    expected_report_states: BTreeMap<String, ReportPlaybackState>,
    expected_emitted_speak_report_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistenceSanitizationVector {
    description: String,
    raw_json: String,
    expected_schema_version: u32,
    expected_enabled_sources: Vec<String>,
    expected_disabled_sources: Vec<String>,
    expected_platform_defaults: BTreeMap<String, String>,
    expected_pinned_speakers: Vec<SpeakerIdentity>,
    expected_speakers: Option<Vec<SpeakerIdentity>>,
    forbidden_substrings_in_serialized: Vec<String>,
}

fn load_domain_state_golden() -> GoldenDomainStateFile {
    let raw = include_str!("../../../Tests/golden/domain_state.json");
    serde_json::from_str(raw).expect("valid domain_state.json")
}

#[test]
fn golden_voice_inheritance_vectors_pass() {
    let golden = load_domain_state_golden();
    assert!(golden.voice_inheritance_vectors.len() >= 7);
    for vec in golden.voice_inheritance_vectors {
        let mut settings = DomainSettings {
            platform_defaults: vec.platform_defaults,
            ..DomainSettings::default()
        };
        for sp in vec.speakers {
            settings.speakers.insert(sp.identity.clone(), sp);
        }
        assert_eq!(settings.resolve_speaker(&vec.target), vec.expected_resolved_speaker, "{}", vec.description);
        assert_eq!(
            settings.resolve_voice(&vec.target, &vec.system_default_voice),
            vec.expected_resolution,
            "{}",
            vec.description
        );
    }
}

#[test]
fn golden_intake_lifecycle_and_persistence_sanitization_vectors_pass() {
    let golden = load_domain_state_golden();
    for vec in golden.intake_lifecycle_vectors {
        let mut state = CoreState::default();
        for p in &vec.initial_enabled_platforms {
            set_platform_enabled(p, true, &mut state.settings.preferences);
        }
        if !vec.initial_enabled_platforms.iter().any(|p| p == "codex") {
            set_platform_enabled("codex", false, &mut state.settings.preferences);
        }
        let mut emitted_speak_ids = Vec::new();
        for step in vec.steps {
            let effects = match step {
                GoldenIntakeStep::Ingest {
                    report_id, agent, is_opening, body_text, occurred_at_secs, received_at_secs, source_time_unknown,
                } => state.apply(
                    DomainCommand::ingest(IngestEvent {
                        report_id,
                        agent,
                        is_opening,
                        body_text,
                        task_context: None,
                        locator: None,
                        occurred_at_secs,
                        received_at_secs,
                        source_time_unknown,
                        prepared_status: false,
                    }),
                    received_at_secs,
                ),
                GoldenIntakeStep::Playback { transition, report_id, generation } => {
                    let trans = match transition.as_str() {
                        "started" => PlaybackTransition::Started { report_id, generation: GenerationId(generation) },
                        "finished" => PlaybackTransition::Finished { report_id, generation: GenerationId(generation) },
                        other => PlaybackTransition::Failed {
                            report_id, generation: GenerationId(generation), reason_code: other.to_string(),
                        },
                    };
                    state.apply(DomainCommand::Playback(trans), 0)
                }
            };
            for eff in effects {
                if let DomainEffect::SynthesizeAndSpeak { report_id, .. } = eff {
                    emitted_speak_ids.push(report_id);
                }
            }
        }
        assert_eq!(state.ephemeral.queued_report_ids, vec.expected_queued_report_ids, "{}", vec.description);
        assert_eq!(state.ephemeral.report_states, vec.expected_report_states, "{}", vec.description);
        assert_eq!(emitted_speak_ids, vec.expected_emitted_speak_report_ids, "{}", vec.description);
    }

    for vec in golden.persistence_sanitization_vectors {
        let sanitized = DomainSettings::from_raw_state_json(&vec.raw_json).expect("parse raw_json");
        assert_eq!(sanitized.schema_version, vec.expected_schema_version);
        let enabled: Vec<String> = sanitized.preferences.hook_enabled_sources.iter().cloned().collect();
        let disabled: Vec<String> = sanitized.preferences.hook_disabled_sources.iter().cloned().collect();
        assert_eq!(enabled, vec.expected_enabled_sources, "{}", vec.description);
        assert_eq!(disabled, vec.expected_disabled_sources, "{}", vec.description);
        assert_eq!(sanitized.platform_defaults, vec.expected_platform_defaults, "{}", vec.description);
        let pinned: Vec<SpeakerIdentity> = sanitized.pinned_speakers.iter().cloned().collect();
        assert_eq!(pinned, vec.expected_pinned_speakers, "{}", vec.description);
        if let Some(expected_speakers) = vec.expected_speakers {
            let actual_speakers: Vec<SpeakerIdentity> = sanitized.speakers.keys().cloned().collect();
            assert_eq!(actual_speakers, expected_speakers, "{}", vec.description);
        }
        let serialized = serde_json::to_string(&sanitized).expect("serialize sanitized");
        for forbidden in vec.forbidden_substrings_in_serialized {
            assert!(!serialized.contains(&forbidden), "{forbidden:?} in {}", vec.description);
        }
    }

    for vec in golden.persona_inheritance_vectors {
        let mut state = CoreState::default();
        state.apply(
            DomainCommand::Intent(UserIntent::SetGlobalPersona {
                persona_id: vec.global_persona_id,
            }),
            100,
        );
        for assign in vec.speaker_personas {
            state.apply(
                DomainCommand::Intent(UserIntent::SetSpeakerPersona {
                    speaker: assign.speaker,
                    persona_id: assign.persona_id,
                }),
                101,
            );
        }
        assert_eq!(
            state.settings.resolve_persona_id(&vec.target),
            vec.expected_resolved_persona,
            "{}",
            vec.description
        );
        assert_eq!(
            state.settings.playback.global_persona_id,
            vec.expected_global_persona,
            "{}",
            vec.description
        );
    }
}

#[test]
fn ingest_raw_uuid_provisions_platform_only_and_sanitized_drops_orphan_uuids() {
    let mut state = CoreState::default();
    set_platform_enabled("antigravity", true, &mut state.settings.preferences);
    set_platform_enabled("deepseek-harness", true, &mut state.settings.preferences);

    let raw_uuid = SpeakerIdentity {
        source: "antigravity".to_string(),
        session_id: "12c3364d-6a8f-4458-847d-105e6f1e3685".to_string(),
    };
    let agy_plat = SpeakerIdentity::platform_speaker("antigravity");
    state.apply(
        DomainCommand::ingest(IngestEvent {
            report_id: "agy-uuid-1".to_string(),
            agent: raw_uuid.clone(),
            is_opening: false,
            body_text: "任务完成。".to_string(),
            task_context: None,
            locator: None,
            occurred_at_secs: 100,
            received_at_secs: 100,
            source_time_unknown: false,
            prepared_status: false,
        }),
        100,
    );
    assert!(state.settings.speakers.contains_key(&agy_plat));
    assert!(!state.settings.speakers.contains_key(&raw_uuid));

    let agy_proj = SpeakerIdentity {
        source: "antigravity".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    let dsh_proj = SpeakerIdentity {
        source: "deepseek-harness".to_string(),
        session_id: "project:/Users/dev/dsh".to_string(),
    };
    for (idx, agent) in [agy_proj.clone(), dsh_proj.clone()].into_iter().enumerate() {
        state.apply(
            DomainCommand::ingest(IngestEvent {
                report_id: format!("proj-{idx}"),
                agent,
                is_opening: false,
                body_text: "完成".to_string(),
                task_context: None,
                locator: None,
                occurred_at_secs: 101 + idx as i64,
                received_at_secs: 101 + idx as i64,
                source_time_unknown: false,
                prepared_status: false,
            }),
            101 + idx as i64,
        );
    }
    assert!(state.settings.speakers.contains_key(&agy_proj));
    assert!(state
        .settings
        .speakers
        .contains_key(&SpeakerIdentity::platform_speaker("deepseek-harness")));
    assert!(!state.settings.speakers.contains_key(&dsh_proj));

    state.apply(
        DomainCommand::Intent(UserIntent::SetSpeakerRate {
            speaker: raw_uuid.clone(),
            rate_milli: 1250,
        }),
        105,
    );
    assert!(!state.settings.speakers.contains_key(&raw_uuid));
    assert_eq!(state.settings.resolve_delivery(&raw_uuid).rate_milli, 1250);

    let raw_with_orphan_and_retired_override = serde_json::json!({
        "schemaVersion": 5,
        "speakers": [
            { "identity": { "source": "antigravity", "sessionId": "__platform__" }, "overridesDefaults": false },
            { "identity": { "source": "antigravity", "sessionId": "12c3364d-6a8f-4458-847d-105e6f1e3685" }, "overridesDefaults": true },
            { "identity": { "source": "antigravity", "sessionId": "uuid-with-empty-retired-delivery" }, "overridesDefaults": false },
            { "identity": { "source": "codex", "sessionId": "sess-merged" }, "projectSpeaker": { "source": "codex", "sessionId": "project:/Users/dev/sonori" }, "overridesDefaults": false },
            { "identity": { "source": "codex", "sessionId": "sess-custom-voice" }, "overridesDefaults": true, "customVoice": "qwen:cherry" }
        ],
        "speakerDelivery": [
            { "speaker": { "source": "antigravity", "sessionId": "uuid-with-empty-retired-delivery" }, "deliveryId": "coquettish" }
        ]
    }).to_string();
    let sanitized = DomainSettings::from_raw_state_json(&raw_with_orphan_and_retired_override).unwrap();
    assert!(!sanitized.speakers.contains_key(&raw_uuid));
    assert!(!sanitized.speakers.contains_key(&SpeakerIdentity {
        source: "antigravity".to_string(),
        session_id: "uuid-with-empty-retired-delivery".to_string(),
    }));
    assert!(sanitized.speakers.contains_key(&SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-merged".to_string(),
    }));
    assert!(sanitized.speakers.contains_key(&SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-custom-voice".to_string(),
    }));
}

#[test]
fn retired_grok_bot_and_grok_mimo_voice_tokens_are_stripped_during_sanitization() {
    let raw = serde_json::json!({
        "schemaVersion": 5,
        "preferences": {
            "hookEnabledSources": ["grok-bot", "antigravity"],
            "hookDisabledSources": ["grok-bot", "herdr"]
        },
        "platformDefaults": {
            "grok-bot": "openai:marin",
            "codex": "GROK:Eve",
            "deepseek-harness": "xai:rex",
            "herdr": "MiMo:mimo_default",
            "antigravity": "qwen:cherry"
        },
        "speakers": [
            {
                "identity": { "source": "grok-bot", "sessionId": "bot:alpha" },
                "overridesDefaults": true,
                "customVoice": "openai:marin"
            },
            {
                "identity": { "source": "codex", "sessionId": "project:/repo/grok-voice" },
                "overridesDefaults": true,
                "customVoice": "grok:ara"
            },
            {
                "identity": { "source": "antigravity", "sessionId": "project:/repo/xiaomi-voice" },
                "overridesDefaults": true,
                "customVoice": "XIAOMI:mimo_default"
            },
            {
                "identity": { "source": "codex", "sessionId": "sess-orphan-mimo" },
                "overridesDefaults": true,
                "customVoice": "mimo:mimo_default"
            },
            {
                "identity": { "source": "codex", "sessionId": "project:/repo/active" },
                "overridesDefaults": true,
                "customVoice": "openai:marin"
            }
        ],
        "pinnedSpeakers": [
            { "source": "grok-bot", "sessionId": "bot:alpha" },
            { "source": "codex", "sessionId": "project:/repo/active" }
        ]
    })
    .to_string();

    let sanitized = DomainSettings::from_raw_state_json(&raw).expect("parse legacy state");
    assert_eq!(
        sanitized.preferences.hook_enabled_sources,
        BTreeSet::from(["antigravity".to_string()])
    );
    assert_eq!(
        sanitized.preferences.hook_disabled_sources,
        BTreeSet::from(["herdr".to_string()])
    );
    assert_eq!(
        sanitized.platform_defaults,
        BTreeMap::from([("antigravity".to_string(), "qwen:cherry".to_string())])
    );

    let grok_bot_sp = SpeakerIdentity {
        source: "grok-bot".to_string(),
        session_id: "bot:alpha".to_string(),
    };
    assert!(!sanitized.speakers.contains_key(&grok_bot_sp));
    assert!(!sanitized.pinned_speakers.contains(&grok_bot_sp));

    let codex_grok_proj = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/repo/grok-voice".to_string(),
    };
    let grok_profile = sanitized.speakers.get(&codex_grok_proj).expect("project speaker preserved");
    assert_eq!(grok_profile.custom_voice, None);
    assert!(!grok_profile.overrides_defaults);

    let agy_xiaomi_proj = SpeakerIdentity {
        source: "antigravity".to_string(),
        session_id: "project:/repo/xiaomi-voice".to_string(),
    };
    let xiaomi_profile = sanitized.speakers.get(&agy_xiaomi_proj).expect("project speaker preserved");
    assert_eq!(xiaomi_profile.custom_voice, None);
    assert!(!xiaomi_profile.overrides_defaults);

    let orphan_mimo = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "sess-orphan-mimo".to_string(),
    };
    assert!(!sanitized.speakers.contains_key(&orphan_mimo));

    let active_proj = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/repo/active".to_string(),
    };
    assert_eq!(
        sanitized.speakers.get(&active_proj).and_then(|p| p.custom_voice.as_deref()),
        Some("openai:marin")
    );

    let mut state = CoreState::from_settings(sanitized);
    for retired in [
        "grok:ara",
        "mimo:mimo_default",
        "Eve",
        "ara",
        "REX",
        "sal",
        "grok-eve",
        "mimo_default",
    ] {
        let effects = state.apply(
            DomainCommand::Intent(UserIntent::SetSpeakerVoice {
                speaker: SpeakerIdentity::platform_speaker("codex"),
                voice_id: retired.to_string(),
            }),
            200,
        );
        assert!(effects.is_empty(), "retired token {retired:?} must be rejected");
        assert!(!state.settings.platform_defaults.contains_key("codex"));
    }

    let raw_bare = serde_json::json!({
        "schemaVersion": 5,
        "platformDefaults": {
            "codex": " Eve ",
            "deepseek-harness": "mimo_default",
            "herdr": "grok-eve",
            "antigravity": "openai:marin"
        },
        "speakers": [
            {
                "identity": { "source": "codex", "sessionId": "project:/repo/bare-ara" },
                "overridesDefaults": true,
                "customVoice": "ara"
            },
            {
                "identity": { "source": "codex", "sessionId": "project:/repo/bare-rex" },
                "overridesDefaults": true,
                "customVoice": "REX"
            },
            {
                "identity": { "source": "codex", "sessionId": "project:/repo/bare-sal" },
                "overridesDefaults": true,
                "customVoice": "sal"
            },
            {
                "identity": { "source": "antigravity", "sessionId": "project:/repo/bare-mimo" },
                "overridesDefaults": true,
                "customVoice": "MIMO_DEFAULT"
            }
        ]
    })
    .to_string();
    let sanitized_bare = DomainSettings::from_raw_state_json(&raw_bare).expect("parse bare legacy");
    assert_eq!(
        sanitized_bare.platform_defaults,
        BTreeMap::from([("antigravity".to_string(), "openai:marin".to_string())])
    );
    for (src, sid) in [
        ("codex", "project:/repo/bare-ara"),
        ("codex", "project:/repo/bare-rex"),
        ("codex", "project:/repo/bare-sal"),
        ("antigravity", "project:/repo/bare-mimo"),
    ] {
        let sp = SpeakerIdentity {
            source: src.to_string(),
            session_id: sid.to_string(),
        };
        let profile = sanitized_bare.speakers.get(&sp).expect("project speaker preserved");
        assert_eq!(profile.custom_voice, None, "custom_voice cleared for {sid}");
        assert!(!profile.overrides_defaults, "overrides_defaults cleared for {sid}");
    }
}
