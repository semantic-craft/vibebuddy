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
        UserIntent::SelectSummaryProvider { provider: SummaryProvider::Deepseek },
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
        prepared_status: false,
    };
    match session.runtime_command_for_effect(&effect).unwrap() {
        RuntimeCommand::SynthesizeAndPlay { rate, volume, summary_provider, summary_form, .. } => {
            assert_eq!(rate, 1.35);
            assert_eq!(volume, 0.65);
            assert_eq!(summary_provider, SummaryProvider::Deepseek);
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
        persona_id: None,
        style_prompt: String::new(),
        custom_delivery_cue: String::new(),
        generation: GenerationId(1),
        refine_bulletin: true,
        speak_audio: true,
        prepared_status: false,
    };
    match session.runtime_command_for_effect(&DomainEffect::PrepareEditorial(request.clone())).unwrap() {
        RuntimeCommand::RunEditorial { summary_form, summary_provider, voice_target: Some(target), .. } => {
            assert_eq!(summary_form, SummaryForm::Standard);
            assert_eq!(summary_provider, SummaryProvider::Deepseek);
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

#[test]
fn credential_read_and_delete_errors_surface_explicitly() {
    use sonori_contract::{ProviderConnectionState, VoiceProvider};
    use sonori_macos_sys::{
        CredentialSlot, CredentialVault, KeychainBackend, KeychainRecord,
        ERR_SEC_AUTH_FAILED, ERR_SEC_INTERACTION_NOT_ALLOWED, ERR_SEC_ITEM_NOT_FOUND,
    };
    use std::collections::BTreeMap;
    use std::sync::{mpsc, Arc, Mutex};
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    struct FailingVaultBackend {
        values: Mutex<BTreeMap<String, String>>,
    }

    impl KeychainBackend for FailingVaultBackend {
        fn copy_matching(&self, service: &str, _account: &str) -> Result<KeychainRecord, i32> {
            if service.ends_with(".openai") {
                Err(ERR_SEC_INTERACTION_NOT_ALLOWED)
            } else if service.ends_with(".gemini") {
                std::thread::sleep(Duration::from_millis(80));
                Err(ERR_SEC_ITEM_NOT_FOUND)
            } else if let Some(val) = self.values.lock().unwrap().get(service) {
                Ok(KeychainRecord {
                    value: val.clone(),
                    label: Some(CredentialSlot::EXPECTED_LABEL.to_string()),
                })
            } else {
                Err(ERR_SEC_ITEM_NOT_FOUND)
            }
        }

        fn upsert(&self, service: &str, _a: &str, _l: &str, _v: &str) -> Result<(), i32> {
            if service.ends_with(".deepseek") {
                Err(ERR_SEC_AUTH_FAILED)
            } else {
                Ok(())
            }
        }

        fn delete(&self, service: &str, _account: &str) -> Result<(), i32> {
            if service.ends_with(".grok") {
                Err(ERR_SEC_AUTH_FAILED)
            } else {
                self.values.lock().unwrap().remove(service);
                Ok(())
            }
        }
    }

    let mut initial = BTreeMap::new();
    initial.insert(
        CredentialSlot::Voice(VoiceProvider::Grok).service(),
        "xai-persisted".to_string(),
    );
    let backend = Arc::new(FailingVaultBackend {
        values: Mutex::new(initial),
    });
    let vault = CredentialVault::with_backend(backend, Duration::from_millis(20));

    let shutdown = Arc::new(AtomicBool::new(false));
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let cache = Arc::new(Mutex::new(BTreeMap::new()));
    let worker = crate::credentials::spawn_credential_worker_with_vault(
        Arc::clone(&shutdown),
        cmd_rx,
        ev_tx,
        cache,
        vault,
        false,
        true,
    )
    .unwrap();

    cmd_tx
        .send(RuntimeCommand::DeleteProviderSecret {
            provider: VoiceProvider::Grok,
        })
        .unwrap();
    cmd_tx
        .send(RuntimeCommand::SaveProviderSecret {
            provider: VoiceProvider::Deepseek,
            secret: "sk-fail".to_string(),
        })
        .unwrap();
    cmd_tx.send(RuntimeCommand::Shutdown).unwrap();
    worker.join().unwrap();

    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: Default::default(),
    });
    let mut session = LiveHostSession::new(CoreState::default(), runtime, None);
    while let Ok(ev) = ev_rx.try_recv() {
        session.apply_runtime_event(ev, 200);
    }

    assert_eq!(
        session.provider_states.get(&VoiceProvider::Openai),
        Some(&ProviderConnectionState::KeychainReadDenied)
    );
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Gemini),
        Some(&ProviderConnectionState::KeychainTimedOut)
    );
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Grok),
        Some(&ProviderConnectionState::Verified { env_managed: false })
    );
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Deepseek),
        Some(&ProviderConnectionState::NotConnected)
    );
    assert!(session.credential_error(VoiceProvider::Openai).is_some());
    assert!(session.credential_error(VoiceProvider::Gemini).is_some());
    assert!(session.credential_error(VoiceProvider::Grok).is_some());
    assert!(session.credential_error(VoiceProvider::Deepseek).is_some());
    assert!(session.last_error.is_some());
    session.clear_credential_error(VoiceProvider::Openai);
    assert!(session.credential_error(VoiceProvider::Openai).is_none());
    assert!(session.last_error.is_some());
    session.clear_credential_error(VoiceProvider::Gemini);
    session.clear_credential_error(VoiceProvider::Grok);
    session.clear_credential_error(VoiceProvider::Deepseek);
    assert_eq!(session.last_error, None);
    session.shutdown();
}

#[test]
fn hook_bind_and_install_failures_surface_in_last_error() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = listener.local_addr().unwrap().port();
    let root = std::env::temp_dir().join(format!("sonori-err-vis-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let gemini_dir = root.join(".gemini/config");
    std::fs::create_dir_all(&gemini_dir).unwrap();
    std::fs::write(gemini_dir.join("hooks.json"), "{ not valid json").unwrap();

    let mut core = CoreState::default();
    let _ = sonori_domain::set_platform_enabled(
        "antigravity",
        true,
        &mut core.settings.preferences,
    );
    let state_path = root.join("state.json");
    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: Some(busy_port),
        hook_token_file: None,
        data_directory: Some(root.clone()),
        preview_mode: false,
        source_preferences: core.settings.preferences.clone(),
    });
    let mut session = LiveHostSession::new(core, runtime, Some(state_path));

    assert!(session.drain_runtime_events());
    let bind_err = session.last_error.clone().expect("bind failure expected");
    assert!(bind_err.contains(&busy_port.to_string()));

    session.apply_user_intent(UserIntent::SetAutomaticSpeech { enabled: false });
    assert_eq!(session.last_error.as_deref(), Some(bind_err.as_str()));

    drop(listener);
    let runtime2 = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: Some(root.clone()),
        preview_mode: true,
        source_preferences: session.core.settings.preferences.clone(),
    });
    let mut install_session = LiveHostSession::new(
        CoreState::default(),
        runtime2,
        Some(root.join("state2.json")),
    );
    install_session.apply_user_intent(UserIntent::SetPlatformEnabled {
        platform_id: "antigravity".to_string(),
        enabled: true,
    });
    install_session.apply_user_intent(UserIntent::InstallPlatformHook {
        platform_id: "antigravity".to_string(),
    });
    let install_err = install_session
        .last_error
        .clone()
        .expect("hook install error should survive PersistSettingsOnly");
    assert!(install_err.contains("antigravity"));

    install_session.shutdown();
    session.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn serious_persona_title_subtitle_preview_and_cloud_tts_instructions() {
    use sonori_audio::{build_provider_request, ProviderSynthesisConfig};
    use sonori_contract::{persona_display_title, BroadcastStyle, VoiceProvider};

    assert_eq!(persona_display_title(Some("serious")), "新闻联播");
    assert!(BroadcastStyle::Serious.subtitle().contains("中国《新闻联播》"));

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
    session.apply_user_intent(UserIntent::PreviewPersona {
        persona_id: "serious".to_string(),
    });

    let (preview_text, preview_instructions) = match session.preview_persona_command("serious") {
        RuntimeCommand::AuditionVoice {
            text,
            instructions: Some(instr),
            ..
        } => {
            assert_eq!(
                text,
                "据最新工作进展显示，当前工程各项重点改动已全面落地，全套自动化核验均顺利通过，整体运行平稳有序。"
            );
            assert!(instr.contains("《新闻联播》"));
            (text, instr)
        }
        other => panic!("expected AuditionVoice with instructions, got {other:?}"),
    };

    let openai_spec = build_provider_request(&ProviderSynthesisConfig {
        provider: VoiceProvider::Openai,
        voice_id: "marin".to_string(),
        text: preview_text.clone(),
        api_key: Some("sk-test".to_string()),
        target_language: "zh-CN".to_string(),
        catalog_voice_language: Some("zh-CN".to_string()),
        model: None,
        instructions: Some(preview_instructions.clone()),
        speed: 1.0,
        pitch_steps: 0,
        volume_percent: 100,
        qwen_endpoint: None,
        request_id: None,
        edge_now_unix_secs: None,
        edge_clock_skew_secs: None,
    })
    .expect("openai wire spec");
    assert_eq!(
        openai_spec.body_json.as_ref().unwrap()["instructions"],
        serde_json::Value::String(preview_instructions.clone())
    );

    let gemini_spec = build_provider_request(&ProviderSynthesisConfig {
        provider: VoiceProvider::Gemini,
        voice_id: "Kore".to_string(),
        text: preview_text,
        api_key: Some("gm-test".to_string()),
        target_language: "zh-CN".to_string(),
        catalog_voice_language: Some("zh-CN".to_string()),
        model: None,
        instructions: Some(preview_instructions.clone()),
        speed: 1.0,
        pitch_steps: 0,
        volume_percent: 100,
        qwen_endpoint: None,
        request_id: None,
        edge_now_unix_secs: None,
        edge_clock_skew_secs: None,
    })
    .expect("gemini wire spec");
    let gemini_ann = &gemini_spec.body_json.as_ref().unwrap()["input"][0]["content"][0]["annotations"][0];
    assert_eq!(gemini_ann["type"], "speech_metadata");
    assert_eq!(gemini_ann["style"], preview_instructions);

    let mut preview_samples = std::collections::BTreeSet::new();
    for style in BroadcastStyle::ALL {
        match session.preview_persona_command(style.slug()) {
            RuntimeCommand::AuditionVoice {
                text,
                instructions,
                ..
            } => {
                assert!(preview_samples.insert(text));
                assert_eq!(instructions.is_some(), style != BroadcastStyle::Standard);
            }
            other => panic!("expected AuditionVoice, got {other:?}"),
        }
    }
    for retired in ["coquettish", "sultry"] {
        match session.preview_persona_command(retired) {
            RuntimeCommand::AuditionVoice {
                text,
                instructions,
                ..
            } => {
                assert_eq!(text, BroadcastStyle::Standard.preview_sample());
                assert!(instructions.is_none());
            }
            other => panic!("expected AuditionVoice, got {other:?}"),
        }
    }

    let speaker = SpeakerIdentity::platform_speaker("codex");
    session.apply_user_intent(UserIntent::SetBulletinStyle {
        prompt: "先报耗时".to_string(),
    });
    session.apply_user_intent(UserIntent::SetSpeakerPersona {
        speaker: speaker.clone(),
        persona_id: Some("butler".to_string()),
    });
    session.apply_user_intent(UserIntent::SetCustomDeliveryCue {
        speaker: speaker.clone(),
        cue: "语速从容".to_string(),
    });
    let voice_effect = DomainEffect::SynthesizeAndSpeak {
        report_id: "rep-custom".to_string(),
        speaker,
        text: "测试全绿".to_string(),
        task_context: None,
        generation: GenerationId(2),
        prepared_status: false,
    };
    match session.runtime_command_for_effect(&voice_effect).unwrap() {
        RuntimeCommand::SynthesizeAndPlay {
            persona_id,
            style_prompt,
            custom_delivery_cue,
            instructions: Some(instr),
            ..
        } => {
            assert_eq!(persona_id.as_deref(), Some("butler"));
            assert_eq!(style_prompt, "先报耗时");
            assert_eq!(custom_delivery_cue, "语速从容");
            assert!(instr.contains("私邸管家"));
            assert!(instr.contains("先报耗时；语速从容"));
        }
        other => panic!("expected SynthesizeAndPlay, got {other:?}"),
    }

    session.shutdown();
}

#[test]
fn five_broadcast_tiers_triage_prompt_and_tts_instructions_matrix() {
    use crate::editorial::resolve_spoken_tts_instructions;
    use sonori_audio::{
        build_broadcast_briefing_prompt, plan_locally, BroadcastTier, SummaryJob,
    };
    use sonori_contract::SummaryForm;

    let make_job = |text: &str, ctx: Option<&str>, persona: Option<&str>| {
        let plan = plan_locally(text, ctx, false);
        SummaryJob {
            report_id: "test-tier".to_string(),
            speaker_title: "sonori".to_string(),
            is_opening: false,
            manual_retry: false,
            raw_body: text.to_string(),
            task_context: ctx.unwrap_or("").to_string(),
            persona_prompt: String::new(),
            persona_id: persona.map(str::to_string),
            triage_plan: Some(plan),
            reading_mode_original_language: false,
            target_lang: "zh-CN".to_string(),
            voice_locale: Some("zh-CN".to_string()),
            form: SummaryForm::Standard,
            primary_provider: sonori_contract::SummaryProvider::Openai,
            fallback_provider: None,
            cancelled: false,
        }
    };

    let wire_job = make_job("修改已提交。", None, None);
    assert_eq!(wire_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::WireFlash);
    let wire_prompt = build_broadcast_briefing_prompt(&wire_job);
    assert!(wire_prompt.contains(BroadcastTier::WireFlash.display_name()));
    let wire_instr = resolve_spoken_tts_instructions(None, None, BroadcastTier::WireFlash);
    assert!(wire_instr.unwrap().contains("专业新闻主播与电台导播"));

    let exec_job = make_job("发现两个候选方案，请确认要采用哪一个？", None, None);
    assert_eq!(exec_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::ExecutiveBrief);
    let exec_prompt = build_broadcast_briefing_prompt(&exec_job);
    assert!(exec_prompt.contains(BroadcastTier::ExecutiveBrief.display_name()));
    let exec_instr = resolve_spoken_tts_instructions(Some("action"), None, BroadcastTier::ExecutiveBrief);
    assert!(exec_instr.unwrap().contains("专业新闻主播与电台导播"));

    let bt_job = make_job(
        "报错已解决，卡点已解，全绿顺利通过！",
        Some("会话轮次=第2轮 | 本轮指令=排查报错"),
        None,
    );
    assert_eq!(bt_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::UpbeatBreakthrough);
    let bt_prompt = build_broadcast_briefing_prompt(&bt_job);
    assert!(bt_prompt.contains(BroadcastTier::UpbeatBreakthrough.display_name()));
    let bt_instr = resolve_spoken_tts_instructions(Some("upbeat"), None, BroadcastTier::UpbeatBreakthrough);
    assert!(bt_instr.unwrap().contains("晨间科技捷报主播腔调"));

    let desk_job = make_job(
        "构建阻塞报错：连接后端服务超时，目前正在逐步排查网络路由与端口监听配置，已定位到初步诱因，但仍需进一步核验。",
        None,
        None,
    );
    assert_eq!(desk_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::EveningDesk);
    let desk_prompt = build_broadcast_briefing_prompt(&desk_job);
    assert!(desk_prompt.contains(BroadcastTier::EveningDesk.display_name()));
    let desk_instr = resolve_spoken_tts_instructions(Some("desk"), None, BroadcastTier::EveningDesk);
    assert!(desk_instr.unwrap().contains("专业新闻主播与电台导播"));

    let milestone_text = "里程碑总结：四家撰稿模型的请求体改造、预分诊开关、人设语调注入以及全量离线黄金测试均已完成验证，各模块行数与无障碍指标均在预算内，整体架构演进顺利收口。";
    let lianbo_job = make_job(milestone_text, Some("会话轮次=第4轮 | 立项初衷=重构播报"), None);
    assert_eq!(lianbo_job.triage_plan.as_ref().unwrap().tier, BroadcastTier::XinwenLianbo);
    let lianbo_prompt = build_broadcast_briefing_prompt(&lianbo_job);
    assert!(lianbo_prompt.contains("《新闻联播》"));
    assert!(lianbo_prompt.contains("四字格节奏"));
    let lianbo_instr = resolve_spoken_tts_instructions(Some("serious"), None, BroadcastTier::XinwenLianbo);
    assert!(lianbo_instr.unwrap().contains("《新闻联播》资深男女主播"));

    let huola_instr_none = resolve_spoken_tts_instructions(Some("huola"), None, BroadcastTier::XinwenLianbo);
    assert_eq!(huola_instr_none, None);

    let huola_instr_custom = resolve_spoken_tts_instructions(
        Some("huola"),
        Some("火辣热情口吻".to_string()),
        BroadcastTier::UpbeatBreakthrough,
    );
    assert_eq!(huola_instr_custom.as_deref(), Some("火辣热情口吻"));
}
