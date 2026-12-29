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
        auto_check_updates: true,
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
        RuntimeCommand::SynthesizeAndPlay(p) => {
            assert_eq!(p.rate, 1.35);
            assert_eq!(p.volume, 0.65);
            assert_eq!(p.summary_provider, SummaryProvider::Deepseek);
            assert_eq!(p.summary_form, SummaryForm::Detailed);
        }
        other => panic!("expected speech dispatch, got {other:?}"),
    }
    session.apply_user_intent(UserIntent::SelectReadingShape { speaker: speaker.clone(), shape: SummaryForm::Standard });
    let request = Box::new(EditorialRequest {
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
    });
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
        auto_check_updates: true,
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
    session.flush_settings();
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
        auto_check_updates: true,
    });
    let mut failing_session = LiveHostSession::new(corrupt_core, runtime2, Some(unsaveable_path));
    failing_session.set_persistence_error(Some(err.clone()));
    failing_session.flush_settings();
    assert_eq!(failing_session.last_error.as_deref(), Some(err.as_str()));
    failing_session.apply_user_intent(UserIntent::SetAutomaticSpeech { enabled: false });
    failing_session.flush_settings();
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
        auto_check_updates: true,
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
        RuntimeCommand::AuditionVoice(p) => {
            assert!((p.rate - 1.4).abs() < 0.001);
            assert!((p.volume - 0.6).abs() < 0.001);
        }
        other => panic!("expected AuditionVoice, got {other:?}"),
    }
    match session.audition_command_for_speaker(&project, "项目试听".to_string()) {
        RuntimeCommand::AuditionVoice(p) => {
            assert!((p.rate - 1.75).abs() < 0.001);
            assert!((p.volume - 0.6).abs() < 0.001);
        }
        other => panic!("expected AuditionVoice, got {other:?}"),
    }
    session.shutdown();
}

#[test]
fn credential_read_and_delete_errors_surface_explicitly() {
    use sonori_contract::{ProviderConnectionState, VoiceProvider};
    use sonori_macos_sys::{
        CredentialVault, KeychainBackend, KeychainItemLocator, KeychainPartition, KeychainRecord,
        BUNDLE_LABEL, ERR_SEC_AUTH_FAILED, ERR_SEC_DECODE, ERR_SEC_DUPLICATE_ITEM,
        ERR_SEC_INTERACTION_NOT_ALLOWED, ERR_SEC_ITEM_NOT_FOUND,
    };
    use std::collections::BTreeMap;
    use std::sync::{mpsc, Arc, Mutex};
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    struct FailingVaultBackend {
        values: Mutex<BTreeMap<KeychainItemLocator, String>>,
        read_override: Mutex<Option<i32>>,
        read_gate: Mutex<Option<mpsc::Receiver<()>>>,
        fail_next_add: Mutex<Option<i32>>,
        fail_delete: Mutex<Option<i32>>,
        read_calls: Mutex<Vec<KeychainItemLocator>>,
    }

    impl KeychainBackend for FailingVaultBackend {
        fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
            self.read_calls.lock().unwrap().push(locator.clone());
            let gate = self.read_gate.lock().unwrap().take();
            if let Some(resume) = gate {
                resume.recv_timeout(Duration::from_secs(2)).unwrap();
            }
            if let Some(code) = *self.read_override.lock().unwrap() {
                return Err(code);
            }
            self.values
                .lock()
                .unwrap()
                .get(locator)
                .cloned()
                .map(|value| KeychainRecord {
                    value,
                    label: Some(BUNDLE_LABEL.to_string()),
                })
                .ok_or(ERR_SEC_ITEM_NOT_FOUND)
        }

        fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32> {
            Ok(self.values.lock().unwrap().contains_key(locator))
        }

        fn add(
            &self,
            locator: &KeychainItemLocator,
            _label: &str,
            value: &str,
        ) -> Result<(), i32> {
            if let Some(code) = self.fail_next_add.lock().unwrap().take() {
                return Err(code);
            }
            let mut guard = self.values.lock().unwrap();
            if guard.contains_key(locator) {
                return Err(ERR_SEC_DUPLICATE_ITEM);
            }
            guard.insert(locator.clone(), value.to_string());
            Ok(())
        }

        fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32> {
            if let Some(code) = *self.fail_delete.lock().unwrap() {
                return Err(code);
            }
            self.values.lock().unwrap().remove(locator);
            Ok(())
        }
    }

    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    let openai_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Openai);
    let mut initial = BTreeMap::new();
    initial.insert(
        bundle_loc.clone(),
        r#"{"version":1,"voice":{"qwen":"qwen-persisted"}}"#.to_string(),
    );
    initial.insert(openai_legacy.clone(), "legacy-oa".to_string());
    let (release, resume) = mpsc::channel();
    let backend = Arc::new(FailingVaultBackend {
        values: Mutex::new(initial),
        read_override: Mutex::new(None),
        read_gate: Mutex::new(Some(resume)),
        fail_next_add: Mutex::new(None),
        fail_delete: Mutex::new(None),
        read_calls: Mutex::new(Vec::new()),
    });
    let vault = CredentialVault::with_backend(Arc::clone(&backend) as Arc<dyn KeychainBackend>, Duration::from_millis(20));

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

    let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: None,
        preview_mode: true,
        source_preferences: Default::default(),
        auto_check_updates: true,
    });
    let mut session = LiveHostSession::new(CoreState::default(), runtime, None);

    let receive_refresh = |session: &mut LiveHostSession| {
        for _ in VoiceProvider::ALL.into_iter().filter(|p| p.requires_api_key()) {
            let event = ev_rx.recv_timeout(Duration::from_secs(2)).expect("provider status");
            session.apply_runtime_event(event, 200);
        }
    };
    receive_refresh(&mut session);
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Openai),
        Some(&ProviderConnectionState::KeychainTimedOut)
    );
    assert_eq!(
        backend.read_calls.lock().unwrap().as_slice(),
        std::slice::from_ref(&bundle_loc)
    );

    release.send(()).unwrap();
    *backend.read_override.lock().unwrap() = Some(ERR_SEC_INTERACTION_NOT_ALLOWED);
    cmd_tx.send(RuntimeCommand::RefreshCredentials).unwrap();
    receive_refresh(&mut session);
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Qwen),
        Some(&ProviderConnectionState::KeychainReadDenied)
    );
    assert_eq!(
        backend.read_calls.lock().unwrap().as_slice(),
        &[bundle_loc.clone(), bundle_loc.clone()]
    );

    *backend.read_override.lock().unwrap() = None;
    cmd_tx
        .send(RuntimeCommand::RetryProviderCredential {
            provider: VoiceProvider::Qwen,
        })
        .unwrap();
    receive_refresh(&mut session);
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Qwen),
        Some(&ProviderConnectionState::Verified { env_managed: false })
    );
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Openai),
        Some(&ProviderConnectionState::KeychainReadDenied)
    );
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Deepseek),
        Some(&ProviderConnectionState::NotConnected)
    );

    *backend.fail_delete.lock().unwrap() = Some(ERR_SEC_DECODE);
    cmd_tx
        .send(RuntimeCommand::DeleteProviderSecret {
            provider: VoiceProvider::Qwen,
        })
        .unwrap();
    let deleted = ev_rx.recv_timeout(Duration::from_secs(2)).expect("delete failure");
    session.apply_runtime_event(deleted, 200);
    *backend.fail_delete.lock().unwrap() = None;
    *backend.fail_next_add.lock().unwrap() = Some(ERR_SEC_AUTH_FAILED);
    cmd_tx
        .send(RuntimeCommand::SaveProviderSecret {
            provider: VoiceProvider::Deepseek,
            secret: "sk-fail".to_string(),
        })
        .unwrap();
    cmd_tx.send(RuntimeCommand::Shutdown).unwrap();
    worker.join().unwrap();

    while let Ok(ev) = ev_rx.try_recv() {
        session.apply_runtime_event(ev, 200);
    }

    assert_eq!(
        session.provider_states.get(&VoiceProvider::Qwen),
        Some(&ProviderConnectionState::Verified { env_managed: false })
    );
    assert_eq!(
        session.provider_states.get(&VoiceProvider::Deepseek),
        Some(&ProviderConnectionState::KeychainReadDenied)
    );
    assert!(
        backend
            .values
            .lock()
            .unwrap()
            .get(&bundle_loc)
            .is_some_and(|raw| raw.contains("qwen-persisted"))
    );
    assert!(session.credential_error(VoiceProvider::Openai).is_some());
    assert!(session.credential_error(VoiceProvider::Qwen).is_some());
    assert!(session.credential_error(VoiceProvider::Deepseek).is_some());
    assert!(session.last_error.is_some());
    session.clear_credential_error(VoiceProvider::Openai);
    assert!(session.credential_error(VoiceProvider::Openai).is_none());
    assert!(session.last_error.is_some());
    for p in VoiceProvider::ALL {
        session.clear_credential_error(p);
    }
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
    sonori_domain::set_platform_enabled(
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
        auto_check_updates: true,
    });
    let mut session = LiveHostSession::new(core, runtime, Some(state_path));

    assert!(session.drain_runtime_events());
    let bind_err = session.last_error.clone().expect("bind failure expected");
    assert!(bind_err.contains(&busy_port.to_string()));

    session.apply_user_intent(UserIntent::SetAutomaticSpeech { enabled: false });
    session.flush_settings();
    let _ = session.drain_runtime_events();
    assert_eq!(session.last_error.as_deref(), Some(bind_err.as_str()));

    drop(listener);
    let runtime2 = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
        is_isolated: true,
        hook_port: None,
        hook_token_file: None,
        data_directory: Some(root.clone()),
        preview_mode: true,
        source_preferences: session.core.settings.preferences.clone(),
        auto_check_updates: true,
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
    install_session.flush_settings();
    let _ = install_session.drain_runtime_events();
    assert_eq!(install_session.last_error.as_deref(), Some(install_err.as_str()));

    install_session.shutdown();
    session.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}
