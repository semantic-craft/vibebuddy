use crate::keychain::*;
use sonori_contract::{
    CredentialMutationError, CredentialReadStatus, RepairOutcome, VoiceProvider,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn test_host_defaults_to_memory_credentials_and_blocks_unauthorized_env_keys() {
    let vault = CredentialVault::new_for_current_process();
    assert!(vault.uses_memory_backend());

    let mut env = BTreeMap::new();
    env.insert("SONORI_DEVELOPMENT_CREDENTIALS".to_string(), "1".to_string());
    env.insert("QWEN_API_KEY".to_string(), "env-secret-key".to_string());

    let test_rt = VerificationRuntime::detect(&[], &env, true);
    assert!(test_rt.use_memory_credentials);
    assert!(!test_rt.allow_development_env_credentials);
    assert_eq!(test_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"), None);

    let release_rt = VerificationRuntime::detect(&[], &env, false);
    assert!(!release_rt.use_memory_credentials);
    assert!(!release_rt.allow_development_env_credentials);
    assert_eq!(
        release_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"),
        None
    );

    let smoke_rt =
        VerificationRuntime::detect(&["--ui-smoke-test".to_string()], &env, false);
    assert!(smoke_rt.use_memory_credentials);
    assert_eq!(
        smoke_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"),
        None
    );

    env.insert(
        "SONORI_ALLOW_DEV_ENV_CREDENTIALS".to_string(),
        "1".to_string(),
    );
    let dev_rt = VerificationRuntime::detect(&[], &env, false);
    assert!(dev_rt.allow_development_env_credentials);
    assert_eq!(
        dev_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"),
        Some("env-secret-key".to_string())
    );
}

#[test]
fn test_timed_out_raw_read_does_not_hold_subsequent_mutation_queue() {
    let backend = InMemoryKeychainBackend::new();
    let slow_slot = CredentialSlot::Voice(VoiceProvider::Grok);
    backend.set_read_delay(&slow_slot, Some(Duration::from_millis(200)));

    let vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(30),
    );
    assert_eq!(vault.read(&slow_slot), CredentialReadStatus::TimedOut);

    let start = Instant::now();
    vault
        .save_voice_key(VoiceProvider::Qwen, "qwen-fast-key")
        .expect("mutation must not wait on timed-out raw read");
    assert!(
        start.elapsed() < Duration::from_millis(80),
        "mutation blocked by timed-out read: {:?}",
        start.elapsed()
    );
    assert_eq!(
        vault.read(&CredentialSlot::Voice(VoiceProvider::Qwen)),
        CredentialReadStatus::Loaded("qwen-fast-key".to_string())
    );
}

#[test]
fn test_duplicate_voice_mutation_is_rejected_until_save_finishes_then_delete_wins() {
    let backend = InMemoryKeychainBackend::new();
    let slot = CredentialSlot::Voice(VoiceProvider::Openai);
    backend.set_write_delay(&slot, Some(Duration::from_millis(80)));
    let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));

    let v_save = vault.clone();
    let handle = std::thread::spawn(move || {
        v_save.save_voice_key(VoiceProvider::Openai, "openai-k1")
    });

    std::thread::sleep(Duration::from_millis(15));
    assert_eq!(
        vault.save_voice_key(VoiceProvider::Openai, "openai-k2"),
        Err(CredentialMutationError::InProgress)
    );
    assert_eq!(
        vault.delete_voice_key(VoiceProvider::Openai),
        Err(CredentialMutationError::InProgress)
    );

    assert_eq!(handle.join().unwrap(), Ok(()));
    assert_eq!(vault.delete_voice_key(VoiceProvider::Openai), Ok(()));
    assert_eq!(vault.read(&slot), CredentialReadStatus::Missing);
}

#[test]
fn test_synthesis_waits_for_pending_voice_save_and_uses_confirmed_key() {
    let backend = InMemoryKeychainBackend::new();
    let slot = CredentialSlot::Voice(VoiceProvider::Gemini);
    backend.set_write_delay(&slot, Some(Duration::from_millis(60)));
    let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));

    let v_save = vault.clone();
    let writer = std::thread::spawn(move || {
        v_save.save_voice_key(VoiceProvider::Gemini, "confirmed-gemini-key")
    });

    std::thread::sleep(Duration::from_millis(10));
    let read_status = vault.read(&slot);
    assert_eq!(writer.join().unwrap(), Ok(()));
    assert_eq!(
        read_status,
        CredentialReadStatus::Loaded("confirmed-gemini-key".to_string())
    );
}

#[test]
fn test_summary_read_cannot_observe_half_applied_key_change() {
    let backend = InMemoryKeychainBackend::new();
    let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));
    vault
        .update_summary_keys(
            ("qwen-primary", Some("old-primary")),
            (GEMINI_CREDENTIAL_ID, Some("old-fallback")),
            None,
        )
        .unwrap();

    let v_update = vault.clone();
    let updater = std::thread::spawn(move || {
        v_update.update_summary_keys(
            ("qwen-primary", Some("new-primary")),
            (GEMINI_CREDENTIAL_ID, Some("new-fallback")),
            Some(Duration::from_millis(60)),
        )
    });

    std::thread::sleep(Duration::from_millis(15));
    let (p, f) = vault.read_summary_snapshot("qwen-primary", GEMINI_CREDENTIAL_ID);
    assert_eq!(updater.join().unwrap(), Ok(()));
    assert_eq!(
        (p, f),
        (
            CredentialReadStatus::Loaded("new-primary".to_string()),
            CredentialReadStatus::Loaded("new-fallback".to_string())
        )
    );
}

#[test]
fn test_repair_ticket_expiration_superseding_revision_and_started_completion() {
    let backend = InMemoryKeychainBackend::new();
    let slot = CredentialSlot::Voice(VoiceProvider::Doubao);
    backend.set_raw_record(&slot, "legacy-doubao-key", Some("LegacyLabel"));
    let vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_secs(1),
    );

    let rev_before_save = vault.current_write_revision();
    vault
        .save_voice_key(VoiceProvider::Doubao, "newer-doubao-key")
        .unwrap();
    let superseded = vault.run_legacy_repair(
        VoiceProvider::Doubao,
        "legacy-doubao-key",
        rev_before_save,
        CredentialRepairTicket::new(),
        Duration::from_millis(100),
    );
    assert_eq!(superseded, RepairOutcome::Superseded);
    assert_eq!(
        vault.read(&slot),
        CredentialReadStatus::Loaded("newer-doubao-key".to_string())
    );

    backend.set_raw_record(&slot, "legacy-to-expire", Some("LegacyLabel"));
    let block_slot = CredentialSlot::Voice(VoiceProvider::Minimax);
    backend.set_write_delay(&block_slot, Some(Duration::from_millis(100)));
    let v_blocker = vault.clone();
    let blocker = std::thread::spawn(move || {
        v_blocker.save_voice_key(VoiceProvider::Minimax, "minimax-key")
    });
    std::thread::sleep(Duration::from_millis(10));
    let rev_during_block = vault.current_write_revision();
    let expired = vault.run_legacy_repair(
        VoiceProvider::Doubao,
        "legacy-to-expire",
        rev_during_block,
        CredentialRepairTicket::new(),
        Duration::from_millis(15),
    );
    assert_eq!(expired, RepairOutcome::ExpiredBeforeStart);
    let _ = blocker.join().unwrap();
    assert_eq!(
        backend.raw_record(&slot).unwrap().label.as_deref(),
        Some("LegacyLabel"),
        "expired repair must not mutate record after queue becomes available"
    );

    backend.set_write_delay(&slot, Some(Duration::from_millis(50)));
    let valid_rev = vault.current_write_revision();
    let repaired = vault.run_legacy_repair(
        VoiceProvider::Doubao,
        "legacy-to-expire",
        valid_rev,
        CredentialRepairTicket::new(),
        Duration::from_millis(20),
    );
    assert_eq!(repaired, RepairOutcome::Repaired);
    assert_eq!(
        backend.raw_record(&slot).unwrap().label.as_deref(),
        Some(CredentialSlot::EXPECTED_LABEL)
    );
}

#[test]
fn test_denied_error_codes_and_batch_refresh_circuit_breaker() {
    let backend = InMemoryKeychainBackend::new();
    let slot_grok = CredentialSlot::Voice(VoiceProvider::Grok);
    for code in [
        ERR_SEC_USER_CANCELED,
        ERR_SEC_AUTH_FAILED,
        ERR_SEC_INTERACTION_NOT_ALLOWED,
    ] {
        backend.set_status_override(&slot_grok, Some(code));
        let vault = CredentialVault::with_memory_backend(
            Arc::clone(&backend),
            Duration::from_millis(50),
        );
        assert_eq!(vault.read(&slot_grok), CredentialReadStatus::Denied(code));
    }
    backend.set_status_override(&slot_grok, None);

    backend.set_read_delay(&slot_grok, Some(Duration::from_millis(150)));
    let slot_qwen = CredentialSlot::Voice(VoiceProvider::Qwen);
    backend.set_read_delay(&slot_qwen, Some(Duration::from_millis(150)));
    let vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(25),
    );
    vault.set_cached_voice_status(
        VoiceProvider::Openai,
        CredentialReadStatus::Loaded("cached-openai".to_string()),
    );

    let start = Instant::now();
    let statuses = vault.refresh_voice_providers(&[
        VoiceProvider::Grok,
        VoiceProvider::Qwen,
        VoiceProvider::Openai,
        VoiceProvider::EdgeTTS,
    ]);
    assert!(
        start.elapsed() < Duration::from_millis(100),
        "circuit breaker must settle remaining providers without cascading timeouts"
    );
    assert_eq!(statuses.get(&VoiceProvider::Grok), Some(&CredentialReadStatus::TimedOut));
    assert_eq!(statuses.get(&VoiceProvider::Qwen), Some(&CredentialReadStatus::TimedOut));
    assert_eq!(
        statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("cached-openai".to_string()))
    );
    assert_eq!(statuses.get(&VoiceProvider::EdgeTTS), None);
}
