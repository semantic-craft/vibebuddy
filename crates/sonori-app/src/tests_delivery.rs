use crate::{AsyncResidentRuntime, AsyncResidentRuntimeConfig, LiveHostSession, RuntimeCommand};
use sonori_contract::{
    CoreReducer, DomainCommand, DomainEffect, EditorialRequest, GenerationId, SpeakerIdentity,
    SummaryForm, SummaryProvider, UserIntent,
};
use sonori_domain::CoreState;

#[test]
fn runtime_dispatch_uses_persisted_delivery_and_summary_values() {
    let core = CoreState::default();
    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
    });
    let mut session = LiveHostSession::new(core, runtime, None);
    let speaker = SpeakerIdentity::platform_speaker("codex");
    for intent in [
        UserIntent::SetSpeakerRate { speaker: speaker.clone(), rate_milli: 1350 },
        UserIntent::SetSpeakerVolume { speaker: speaker.clone(), volume_milli: 650 },
        UserIntent::SelectSummaryProvider { provider: SummaryProvider::Grok },
        UserIntent::SelectSummaryForm { form: SummaryForm::Detailed },
    ] {
        session.apply_user_intent(intent);
    }
    let effect = DomainEffect::SynthesizeAndSpeak {
        report_id: "report".to_string(),
        speaker: speaker.clone(),
        text: "完成检查".to_string(),
        task_context: None,
        generation: GenerationId(1),
    };
    match session.runtime_command_for_effect(&effect).unwrap() {
        RuntimeCommand::SynthesizeAndPlay { rate, volume, summary_provider, summary_form, .. } => {
            assert_eq!(rate, 1.35);
            assert_eq!(volume, 0.65);
            assert_eq!(summary_provider, SummaryProvider::Grok);
            assert_eq!(summary_form, SummaryForm::Detailed);
        }
        other => panic!("expected speech dispatch, got {other:?}"),
    }
    session.apply_user_intent(UserIntent::SelectReadingShape { speaker: speaker.clone(), shape: SummaryForm::Standard });
    let request = EditorialRequest {
        report_id: "report".to_string(),
        conversation_key: sonori_contract::ConversationKey::new("codex", "session"),
        speaker: speaker.clone(),
        raw_text: "完成检查".to_string(),
        task_context: None,
        style_preset: session.core.settings.bulletin.style_preset,
        style_prompt: String::new(),
        generation: GenerationId(1),
        refine_bulletin: true,
        speak_audio: true,
    };
    match session.runtime_command_for_effect(&DomainEffect::PrepareEditorial(request.clone())).unwrap() {
        RuntimeCommand::RunEditorial { summary_form, summary_provider, voice_target: Some(target), .. } => {
            assert_eq!(summary_form, SummaryForm::Standard);
            assert_eq!(summary_provider, SummaryProvider::Grok);
            assert_eq!(target.rate, 1.35);
            assert_eq!(target.volume, 0.65);
        }
        other => panic!("expected editorial speech dispatch, got {other:?}"),
    }
    session.apply_user_intent(UserIntent::SetSpeakerMuted { speaker, muted: true });
    assert!(session.runtime_command_for_effect(&effect).is_none());
    match session.runtime_command_for_effect(&DomainEffect::PrepareEditorial(request)).unwrap() {
        RuntimeCommand::RunEditorial { request, voice_target, .. } => {
            assert!(!request.speak_audio);
            assert!(request.refine_bulletin);
            assert!(voice_target.is_none());
        }
        other => panic!("expected text editorial dispatch, got {other:?}"),
    }
    session.shutdown();
}

#[test]
fn rate_only_edit_inherits_summary_form_and_explicit_standard_survives_reload() {
    let speaker = SpeakerIdentity::platform_speaker("codex");
    let mut core = CoreState::default();
    assert_eq!(core.settings.reading_shape(&speaker), SummaryForm::Short);
    core.apply(DomainCommand::Intent(UserIntent::SetSpeakerRate { speaker: speaker.clone(), rate_milli: 1200 }), 100);
    core.apply(DomainCommand::Intent(UserIntent::SelectSummaryForm { form: SummaryForm::Detailed }), 101);
    let raw = serde_json::to_string(&core.stored_settings()).unwrap();
    let mut reloaded = CoreState::from_settings(sonori_domain::DomainSettings::from_raw_state_json(&raw).unwrap());
    assert_eq!(reloaded.settings.reading_shape(&speaker), SummaryForm::Detailed);
    assert_eq!(reloaded.settings.resolve_delivery(&speaker).rate_milli, 1200);
    reloaded.apply(DomainCommand::Intent(UserIntent::SelectReadingShape { speaker: speaker.clone(), shape: SummaryForm::Standard }), 102);
    let raw = serde_json::to_string(&reloaded.stored_settings()).unwrap();
    let settings = sonori_domain::DomainSettings::from_raw_state_json(&raw).unwrap();
    assert_eq!(settings.reading_shape(&speaker), SummaryForm::Standard);
    assert_eq!(settings.summary_form(), SummaryForm::Detailed);
}

#[test]
fn state_bootstrap_persists_playback_policy_to_state_json_and_surfaces_load_save_errors() {
    let root = std::env::temp_dir().join(format!(
        "sonori-app-playback-persist-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let state_path = root.join("state.json");

    let core = CoreState::default();
    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: Some(root.clone()),
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
    });
    let mut session = LiveHostSession::new(core, runtime, Some(state_path.clone()));
    for intent in [
        UserIntent::SetLaunchAtLogin { enabled: true },
        UserIntent::SetShowTopCapsule { enabled: false },
        UserIntent::SetShowMenuBar { show: false },
        UserIntent::SetAutomaticSpeech { enabled: false },
        UserIntent::SetQuietHours {
            enabled: true,
            start_hour: 22,
            end_hour: 7,
        },
        UserIntent::SetAnnouncesTurnFinish { enabled: false },
        UserIntent::SetPrefixMode {
            mode: sonori_contract::PrefixMode::Custom,
            custom_prefix: "【播报】".to_string(),
        },
        UserIntent::SetGlobalPersona {
            persona_id: Some("sajiao".to_string()),
        },
        UserIntent::CompleteOnboarding,
    ] {
        session.apply_user_intent(intent);
    }
    assert!(session.last_error.is_none());
    assert!(state_path.exists());
    assert!(!root.join("settings.json").exists());
    session.shutdown();

    let mut reloaded = CoreState::default();
    crate::StateBootstrap::load_from_path_if_exists(&state_path, &mut reloaded).unwrap();
    let p = &reloaded.settings.playback;
    assert!(p.launch_at_login);
    assert!(!p.show_top_capsule);
    assert!(!p.show_menu_bar);
    assert!(!p.automatic_speech);
    assert!(p.quiet_hours_enabled);
    assert_eq!(p.quiet_hours_start, 22);
    assert_eq!(p.quiet_hours_end, 7);
    assert!(!p.announces_turn_finish);
    assert!(!p.announces_turn_start);
    assert!(!p.introduces_sessions);
    assert_eq!(p.prefix_mode, sonori_contract::PrefixMode::Custom);
    assert_eq!(p.custom_prefix, "【播报】");
    assert_eq!(p.global_persona_id.as_deref(), Some("sajiao"));
    assert!(p.onboarding_completed);

    std::fs::write(&state_path, "{ not valid json").unwrap();
    let mut corrupt_core = CoreState::default();
    let err = crate::StateBootstrap::load_from_path_if_exists(&state_path, &mut corrupt_core)
        .unwrap_err();
    assert!(!err.is_empty());

    let blocked_dir = root.join("not-a-directory");
    std::fs::write(&blocked_dir, b"occupied").unwrap();
    let unsaveable_path = blocked_dir.join("state.json");
    let runtime2 = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: corrupt_core.settings.preferences.clone(),
    });
    let mut failing_session = LiveHostSession::new(corrupt_core, runtime2, Some(unsaveable_path));
    failing_session.apply_user_intent(UserIntent::SetAutomaticSpeech { enabled: false });
    assert!(failing_session.last_error.is_some());
    failing_session.shutdown();

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn speaker_audition_uses_resolved_platform_and_project_rate_and_volume() {
    let mut core = CoreState::default();
    let platform = SpeakerIdentity::platform_speaker("codex");
    let project = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/sonori".to_string(),
    };
    core.settings
        .speakers
        .insert(project.clone(), sonori_contract::SpeakerProfile::new(project.clone()));
    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: core.settings.preferences.clone(),
    });
    let mut session = LiveHostSession::new(core, runtime, None);
    session.apply_user_intent(UserIntent::SetSpeakerRate {
        speaker: platform.clone(),
        rate_milli: 1400,
    });
    session.apply_user_intent(UserIntent::SetSpeakerVolume {
        speaker: platform.clone(),
        volume_milli: 600,
    });
    session.apply_user_intent(UserIntent::SetSpeakerRate {
        speaker: project.clone(),
        rate_milli: 1750,
    });

    match session.audition_command_for_speaker(&platform, "平台试听".to_string()) {
        RuntimeCommand::AuditionVoice { rate, volume, .. } => {
            assert!((rate - 1.4).abs() < 0.001);
            assert!((volume - 0.6).abs() < 0.001);
        }
        other => panic!("expected AuditionVoice, got {other:?}"),
    }
    match session.audition_command_for_speaker(&project, "项目试听".to_string()) {
        RuntimeCommand::AuditionVoice { rate, volume, .. } => {
            assert!((rate - 1.75).abs() < 0.001);
            assert!((volume - 0.6).abs() < 0.001);
        }
        other => panic!("expected AuditionVoice, got {other:?}"),
    }
    session.shutdown();
}
