use crate::keychain::*;
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn test_host_defaults_to_memory_credentials_and_blocks_unauthorized_env_keys() {
    let vault = CredentialVault::new_for_current_process();
    assert!(vault.uses_memory_backend());
    assert_eq!(
        KeychainStoragePolicy::detect_for_current_process(),
        KeychainStoragePolicy::legacy_default()
    );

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
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_read_delay(&bundle_loc, Some(Duration::from_millis(200)));

    let vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(30),
    );
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Grok),
        CredentialReadStatus::TimedOut
    );

    backend.set_read_delay(&bundle_loc, None);
    let start = Instant::now();
    vault
        .save_voice_key(VoiceProvider::Qwen, "qwen-fast-key")
        .expect("mutation must not wait on timed-out raw read");
    assert!(
        start.elapsed() < Duration::from_millis(120),
        "mutation blocked by timed-out read: {:?}",
        start.elapsed()
    );
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Qwen),
        CredentialReadStatus::Loaded("qwen-fast-key".to_string())
    );
}

#[test]
fn test_duplicate_voice_mutation_is_rejected_until_save_finishes_then_delete_wins() {
    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_write_delay(&bundle_loc, Some(Duration::from_millis(80)));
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
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Missing
    );
}

#[test]
fn test_synthesis_waits_for_pending_voice_save_and_uses_confirmed_key() {
    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_write_delay(&bundle_loc, Some(Duration::from_millis(60)));
    let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));

    let v_save = vault.clone();
    let writer = std::thread::spawn(move || {
        v_save.save_voice_key(VoiceProvider::Gemini, "confirmed-gemini-key")
    });

    std::thread::sleep(Duration::from_millis(10));
    let read_status = vault.read_voice_key(VoiceProvider::Gemini);
    assert_eq!(writer.join().unwrap(), Ok(()));
    assert_eq!(
        read_status,
        CredentialReadStatus::Loaded("confirmed-gemini-key".to_string())
    );
}

#[test]
fn test_single_bundle_roundtrip_and_delete_plus_add_acl_replacement() {
    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_raw_record(
        &bundle_loc,
        r#"{"version":1,"voice":{"openai":"old-oa"}}"#,
        Some("LegacyLabel"),
    );

    assert_eq!(
        backend.add(&bundle_loc, BUNDLE_LABEL, "{}"),
        Err(ERR_SEC_DUPLICATE_ITEM)
    );

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    vault
        .save_voice_key(VoiceProvider::Qwen, "qw-1")
        .expect("save should delete and re-add bundle");

    let record = backend.raw_record(&bundle_loc).expect("bundle must exist");
    assert_eq!(record.label.as_deref(), Some(BUNDLE_LABEL));
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Loaded("old-oa".to_string())
    );
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Qwen),
        CredentialReadStatus::Loaded("qw-1".to_string())
    );

    vault
        .save_voice_keys_batch(&[
            (VoiceProvider::Grok, Some("gk-1")),
            (VoiceProvider::Openai, None),
        ])
        .expect("batch update should apply atomically");

    let refresh = vault.refresh_voice_bundle(None);
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Missing)
    );
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Qwen),
        Some(&CredentialReadStatus::Loaded("qw-1".to_string()))
    );
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Grok),
        Some(&CredentialReadStatus::Loaded("gk-1".to_string()))
    );
}

#[test]
fn test_sibling_protection_blocks_overwrite_on_denied_timeout_or_corrupt_bundle() {
    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    let initial_json = r#"{"version":1,"voice":{"openai":"sibling-oa"}}"#;
    backend.set_raw_record(&bundle_loc, initial_json, Some(BUNDLE_LABEL));

    for code in [
        ERR_SEC_USER_CANCELED,
        ERR_SEC_AUTH_FAILED,
        ERR_SEC_INTERACTION_NOT_ALLOWED,
    ] {
        backend.set_read_status_override(&bundle_loc, Some(code));
        let vault = CredentialVault::with_memory_backend(
            Arc::clone(&backend),
            Duration::from_millis(50),
        );
        assert_eq!(
            vault.save_voice_key(VoiceProvider::Grok, "gk-new"),
            Err(CredentialMutationError::Denied(code))
        );
        assert_eq!(
            backend.raw_record(&bundle_loc).unwrap().value,
            initial_json
        );
    }
    backend.set_read_status_override(&bundle_loc, None);

    backend.set_read_delay(&bundle_loc, Some(Duration::from_millis(120)));
    let timeout_vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(20),
    );
    assert_eq!(
        timeout_vault.save_voice_key(VoiceProvider::Grok, "gk-new"),
        Err(CredentialMutationError::TimedOut)
    );
    assert_eq!(
        backend.raw_record(&bundle_loc).unwrap().value,
        initial_json
    );
    backend.set_read_delay(&bundle_loc, None);

    backend.set_raw_record(&bundle_loc, "{not-valid-json", Some(BUNDLE_LABEL));
    let corrupt_vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(50),
    );
    assert_eq!(
        corrupt_vault.save_voice_key(VoiceProvider::Grok, "gk-new"),
        Err(CredentialMutationError::Failed(ERR_SEC_DECODE))
    );
    assert_eq!(
        backend.raw_record(&bundle_loc).unwrap().value,
        "{not-valid-json"
    );

    backend.set_raw_record(&bundle_loc, r#"{"version":99,"voice":{}}"#, Some(BUNDLE_LABEL));
    let bad_ver_vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(50),
    );
    assert_eq!(
        bad_ver_vault.delete_voice_key(VoiceProvider::Openai),
        Err(CredentialMutationError::Failed(ERR_SEC_DECODE))
    );
    assert_eq!(
        backend.raw_record(&bundle_loc).unwrap().value,
        r#"{"version":99,"voice":{}}"#
    );
}

#[test]
fn test_partial_add_failure_rolls_back_and_recovers_siblings() {
    struct FailFirstAddBackend {
        inner: Arc<InMemoryKeychainBackend>,
        add_calls: AtomicUsize,
    }

    impl KeychainBackend for FailFirstAddBackend {
        fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
            self.inner.copy_matching(locator)
        }
        fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32> {
            self.inner.item_exists(locator)
        }
        fn add(&self, locator: &KeychainItemLocator, label: &str, value: &str) -> Result<(), i32> {
            if self.add_calls.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(ERR_SEC_AUTH_FAILED);
            }
            self.inner.add(locator, label, value)
        }
        fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32> {
            self.inner.delete(locator)
        }
    }

    let inner = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    inner.set_raw_record(
        &bundle_loc,
        r#"{"version":1,"voice":{"openai":"oa-keep"}}"#,
        Some(BUNDLE_LABEL),
    );
    let wrapper = Arc::new(FailFirstAddBackend {
        inner: Arc::clone(&inner),
        add_calls: AtomicUsize::new(0),
    });
    let rollback_vault = CredentialVault::with_backend(wrapper, Duration::from_secs(1));
    assert_eq!(
        rollback_vault.save_voice_key(VoiceProvider::Qwen, "qw-fail"),
        Err(CredentialMutationError::Denied(ERR_SEC_AUTH_FAILED))
    );
    assert_eq!(
        rollback_vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Loaded("oa-keep".to_string())
    );
    assert_eq!(
        rollback_vault.read_voice_key(VoiceProvider::Qwen),
        CredentialReadStatus::Missing
    );

    let backend = InMemoryKeychainBackend::new();
    let rec_vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    rec_vault.save_voice_key(VoiceProvider::Openai, "oa-1").unwrap();

    backend.set_add_status_override(&bundle_loc, Some(ERR_SEC_AUTH_FAILED));
    assert_eq!(
        rec_vault.save_voice_key(VoiceProvider::Qwen, "qw-2"),
        Err(CredentialMutationError::Denied(ERR_SEC_AUTH_FAILED))
    );
    assert!(backend.raw_record(&bundle_loc).is_none());

    let recovery_refresh = rec_vault.refresh_voice_bundle(None);
    assert_eq!(
        recovery_refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("oa-1".to_string()))
    );

    backend.set_add_status_override(&bundle_loc, None);
    rec_vault.save_voice_key(VoiceProvider::Qwen, "qw-2").unwrap();
    assert_eq!(
        rec_vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Loaded("oa-1".to_string())
    );
    assert_eq!(
        rec_vault.read_voice_key(VoiceProvider::Qwen),
        CredentialReadStatus::Loaded("qw-2".to_string())
    );
}

#[test]
fn test_bounded_legacy_discovery_migration_and_short_circuit_on_blocked_bundle() {
    let backend = InMemoryKeychainBackend::new();
    let oa_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Openai);
    let qw_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Qwen);
    let gk_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Grok);

    backend.set_raw_record(&oa_legacy, "legacy-oa", Some("Sonori"));
    backend.set_raw_record(&qw_legacy, "legacy-qw", Some("Sonori"));
    backend.set_raw_record(&gk_legacy, "legacy-gk", Some("Sonori"));
    backend.set_read_status_override(&qw_legacy, Some(ERR_SEC_USER_CANCELED));
    backend.set_read_status_override(&gk_legacy, Some(ERR_SEC_USER_CANCELED));

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    let refresh = vault.refresh_voice_bundle(Some(VoiceProvider::Openai));

    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("legacy-oa".to_string()))
    );
    assert_eq!(
        refresh.pending_legacy_migrations,
        BTreeSet::from([VoiceProvider::Qwen, VoiceProvider::Grok])
    );
    assert!(backend.raw_record(&oa_legacy).is_none());
    assert!(backend.raw_record(&qw_legacy).is_some());
    assert!(backend.raw_record(&gk_legacy).is_some());

    backend.set_read_status_override(&qw_legacy, None);
    let retry_qw = vault.retry_provider_read(VoiceProvider::Qwen);
    assert_eq!(
        retry_qw.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("legacy-oa".to_string()))
    );
    assert_eq!(
        retry_qw.statuses.get(&VoiceProvider::Qwen),
        Some(&CredentialReadStatus::Loaded("legacy-qw".to_string()))
    );
    assert_eq!(
        retry_qw.pending_legacy_migrations,
        BTreeSet::from([VoiceProvider::Grok])
    );
    assert!(backend.raw_record(&qw_legacy).is_none());

    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_read_status_override(&bundle_loc, Some(ERR_SEC_INTERACTION_NOT_ALLOWED));
    let blocked = vault.refresh_voice_bundle(None);
    assert_eq!(
        blocked.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED))
    );
    assert!(blocked.pending_legacy_migrations.is_empty());

    let retry_blocked = vault.retry_provider_read(VoiceProvider::Grok);
    assert_eq!(
        retry_blocked.statuses.get(&VoiceProvider::Grok),
        Some(&CredentialReadStatus::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED))
    );
    assert!(backend.raw_record(&gk_legacy).is_some());
}

#[test]
fn test_gemini_legacy_text_service_migration_and_delete_cleanup() {
    let backend = InMemoryKeychainBackend::new();
    let gemini_voice = KeychainItemLocator::legacy_voice(VoiceProvider::Gemini);
    let gemini_text = KeychainItemLocator::legacy_text_service(GEMINI_CREDENTIAL_ID);
    backend.set_raw_record(&gemini_text, "gemini-text-key", Some("Sonori"));

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    let refresh = vault.refresh_voice_bundle(Some(VoiceProvider::Gemini));
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Gemini),
        Some(&CredentialReadStatus::Loaded("gemini-text-key".to_string()))
    );
    assert!(refresh.pending_legacy_migrations.is_empty());
    assert!(backend.raw_record(&gemini_text).is_none());

    let backend2 = InMemoryKeychainBackend::new();
    backend2.set_raw_record(&gemini_voice, "gemini-voice-key", Some("Sonori"));
    backend2.set_raw_record(&gemini_text, "gemini-text-stale", Some("Sonori"));
    let vault2 = CredentialVault::with_memory_backend(Arc::clone(&backend2), Duration::from_secs(1));
    let refresh2 = vault2.refresh_voice_bundle(Some(VoiceProvider::Gemini));
    assert_eq!(
        refresh2.statuses.get(&VoiceProvider::Gemini),
        Some(&CredentialReadStatus::Loaded("gemini-voice-key".to_string()))
    );
    assert!(backend2.raw_record(&gemini_voice).is_none());
    assert!(backend2.raw_record(&gemini_text).is_none());

    backend2.set_raw_record(&gemini_text, "gemini-leftover", Some("Sonori"));
    vault2.delete_voice_key(VoiceProvider::Gemini).unwrap();
    assert!(backend2.raw_record(&gemini_text).is_none());
    assert_eq!(
        vault2.read_voice_key(VoiceProvider::Gemini),
        CredentialReadStatus::Missing
    );
}

#[test]
fn test_data_protection_partition_rejected_when_unentitled() {
    let keychain = SecurityFrameworkKeychain::new(KeychainStoragePolicy::legacy_default());
    let dp_locator = KeychainItemLocator::bundle(KeychainPartition::DataProtection);

    assert_eq!(
        keychain.copy_matching(&dp_locator),
        Err(ERR_SEC_MISSING_ENTITLEMENT)
    );
    assert_eq!(
        keychain.item_exists(&dp_locator),
        Err(ERR_SEC_MISSING_ENTITLEMENT)
    );
    assert_eq!(
        keychain.add(&dp_locator, BUNDLE_LABEL, "{}"),
        Err(ERR_SEC_MISSING_ENTITLEMENT)
    );
    assert_eq!(
        keychain.delete(&dp_locator),
        Err(ERR_SEC_MISSING_ENTITLEMENT)
    );
}

#[test]
fn uncommitted_recovery_persists_during_concurrent_legacy_migration() {
    use std::sync::{Condvar, Mutex};

    struct GateBackend {
        inner: Arc<InMemoryKeychainBackend>,
        target: KeychainItemLocator,
        state: (Mutex<(bool, bool)>, Condvar),
    }

    impl KeychainBackend for GateBackend {
        fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
            if locator == &self.target {
                let (lock, cvar) = &self.state;
                let mut guard = lock.lock().unwrap();
                guard.0 = true;
                cvar.notify_all();
                while !guard.1 {
                    guard = cvar.wait(guard).unwrap();
                }
            }
            self.inner.copy_matching(locator)
        }

        fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32> {
            self.inner.item_exists(locator)
        }

        fn add(&self, locator: &KeychainItemLocator, label: &str, value: &str) -> Result<(), i32> {
            self.inner.add(locator, label, value)
        }

        fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32> {
            self.inner.delete(locator)
        }
    }

    let inner = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    let oa_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Openai);
    inner.set_raw_record(&oa_legacy, "oa-legacy", Some("Sonori"));

    let gate = Arc::new(GateBackend {
        inner: Arc::clone(&inner),
        target: oa_legacy.clone(),
        state: (Mutex::new((false, false)), Condvar::new()),
    });
    let vault = CredentialVault::with_backend(Arc::clone(&gate) as Arc<dyn KeychainBackend>, Duration::from_secs(2));

    let v_migrate = vault.clone();
    let migrator = std::thread::spawn(move || v_migrate.retry_provider_read(VoiceProvider::Openai));

    {
        let (lock, cvar) = &gate.state;
        let mut guard = lock.lock().unwrap();
        while !guard.0 {
            guard = cvar.wait(guard).unwrap();
        }
    }

    vault.save_voice_key(VoiceProvider::Openai, "oa-live").unwrap();
    inner.set_add_status_override(&bundle_loc, Some(ERR_SEC_AUTH_FAILED));
    assert_eq!(
        vault.save_voice_key(VoiceProvider::Qwen, "qw-fail"),
        Err(CredentialMutationError::Denied(ERR_SEC_AUTH_FAILED))
    );
    assert!(inner.raw_record(&bundle_loc).is_none());

    inner.set_add_status_override(&bundle_loc, None);
    {
        let (lock, cvar) = &gate.state;
        let mut guard = lock.lock().unwrap();
        guard.1 = true;
        cvar.notify_all();
    }

    let refresh = migrator.join().unwrap();
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("oa-live".to_string()))
    );
    assert!(inner.raw_record(&oa_legacy).is_none());
    assert!(inner.raw_record(&bundle_loc).is_some());

    let restarted_vault = CredentialVault::with_memory_backend(Arc::clone(&inner), Duration::from_secs(1));
    assert_eq!(
        restarted_vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Loaded("oa-live".to_string())
    );
}

#[test]
fn delete_voice_key_surfaces_legacy_delete_error() {
    struct FailItemExistsBackend {
        inner: Arc<InMemoryKeychainBackend>,
        fail_locator: KeychainItemLocator,
    }

    impl KeychainBackend for FailItemExistsBackend {
        fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
            self.inner.copy_matching(locator)
        }
        fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32> {
            if locator == &self.fail_locator {
                return Err(ERR_SEC_INTERACTION_NOT_ALLOWED);
            }
            self.inner.item_exists(locator)
        }
        fn add(&self, locator: &KeychainItemLocator, label: &str, value: &str) -> Result<(), i32> {
            self.inner.add(locator, label, value)
        }
        fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32> {
            self.inner.delete(locator)
        }
    }

    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    let oa_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Openai);
    backend.set_raw_record(&bundle_loc, r#"{"version":1,"voice":{"openai":"oa-bundle"}}"#, Some(BUNDLE_LABEL));
    backend.set_raw_record(&oa_legacy, "oa-legacy", Some("Sonori"));
    backend.set_delete_status_override(&oa_legacy, Some(ERR_SEC_AUTH_FAILED));

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    assert_eq!(
        vault.delete_voice_key(VoiceProvider::Openai),
        Err(CredentialMutationError::Denied(ERR_SEC_AUTH_FAILED))
    );
    assert!(backend.raw_record(&oa_legacy).is_some());

    backend.set_delete_status_override(&oa_legacy, None);
    vault.delete_voice_key(VoiceProvider::Openai).unwrap();
    assert!(backend.raw_record(&oa_legacy).is_none());
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Missing
    );

    let exists_fail_vault = CredentialVault::with_backend(
        Arc::new(FailItemExistsBackend {
            inner: Arc::clone(&backend),
            fail_locator: oa_legacy,
        }),
        Duration::from_secs(1),
    );
    assert_eq!(
        exists_fail_vault.delete_voice_key(VoiceProvider::Openai),
        Err(CredentialMutationError::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED))
    );
}

#[test]
fn data_protection_upgrade_promotes_legacy_file_bundle() {
    let dp_policy = KeychainStoragePolicy {
        primary_partition: KeychainPartition::DataProtection,
        data_protection_entitled: true,
    };
    let legacy_bundle = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    let dp_bundle = KeychainItemLocator::bundle(KeychainPartition::DataProtection);

    let backend = InMemoryKeychainBackend::new();
    backend.set_raw_record(
        &legacy_bundle,
        r#"{"version":1,"voice":{"openai":"oa-dp","qwen":"qw-dp"}}"#,
        Some(BUNDLE_LABEL),
    );
    let vault = CredentialVault::with_backend_and_policy(
        Arc::clone(&backend) as Arc<dyn KeychainBackend>,
        dp_policy,
        Duration::from_secs(1),
    );
    let refresh = vault.refresh_voice_bundle(None);
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("oa-dp".to_string()))
    );
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Qwen),
        Some(&CredentialReadStatus::Loaded("qw-dp".to_string()))
    );
    assert!(refresh.pending_legacy_migrations.is_empty());
    assert!(backend.raw_record(&dp_bundle).is_some());
    assert!(backend.raw_record(&legacy_bundle).is_none());

    let backend_read = InMemoryKeychainBackend::new();
    backend_read.set_raw_record(
        &legacy_bundle,
        r#"{"version":1,"voice":{"gemini":"gm-dp"}}"#,
        Some(BUNDLE_LABEL),
    );
    let vault_read = CredentialVault::with_backend_and_policy(
        Arc::clone(&backend_read) as Arc<dyn KeychainBackend>,
        dp_policy,
        Duration::from_secs(1),
    );
    assert_eq!(
        vault_read.read_voice_key(VoiceProvider::Gemini),
        CredentialReadStatus::Loaded("gm-dp".to_string())
    );
    assert!(backend_read.raw_record(&dp_bundle).is_some());
    assert!(backend_read.raw_record(&legacy_bundle).is_none());

    let backend_retry = InMemoryKeychainBackend::new();
    backend_retry.set_raw_record(
        &legacy_bundle,
        r#"{"version":1,"voice":{"grok":"gk-dp"}}"#,
        Some(BUNDLE_LABEL),
    );
    let vault_retry = CredentialVault::with_backend_and_policy(
        Arc::clone(&backend_retry) as Arc<dyn KeychainBackend>,
        dp_policy,
        Duration::from_secs(1),
    );
    let retry = vault_retry.retry_provider_read(VoiceProvider::Grok);
    assert_eq!(
        retry.statuses.get(&VoiceProvider::Grok),
        Some(&CredentialReadStatus::Loaded("gk-dp".to_string()))
    );
    assert!(backend_retry.raw_record(&dp_bundle).is_some());
    assert!(backend_retry.raw_record(&legacy_bundle).is_none());

    let backend_blocked = InMemoryKeychainBackend::new();
    backend_blocked.set_raw_record(
        &legacy_bundle,
        r#"{"version":1,"voice":{"openai":"oa-keep"}}"#,
        Some(BUNDLE_LABEL),
    );
    backend_blocked.set_read_status_override(&legacy_bundle, Some(ERR_SEC_USER_CANCELED));
    let vault_blocked = CredentialVault::with_backend_and_policy(
        Arc::clone(&backend_blocked) as Arc<dyn KeychainBackend>,
        dp_policy,
        Duration::from_secs(1),
    );
    let blocked = vault_blocked.refresh_voice_bundle(None);
    assert_eq!(
        blocked.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Denied(ERR_SEC_USER_CANCELED))
    );
    assert!(backend_blocked.raw_record(&legacy_bundle).is_some());
    assert!(backend_blocked.raw_record(&dp_bundle).is_none());
}

#[test]
fn delete_absent_key_skips_bundle_rewrite() {
    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_raw_record(
        &bundle_loc,
        r#"{"version":1,"voice":{"openai":"oa-keep"}}"#,
        Some(BUNDLE_LABEL),
    );

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    let _ = vault.refresh_voice_bundle(None);

    backend.set_delete_status_override(&bundle_loc, Some(ERR_SEC_AUTH_FAILED));
    backend.set_add_status_override(&bundle_loc, Some(ERR_SEC_AUTH_FAILED));

    assert_eq!(vault.delete_voice_key(VoiceProvider::Qwen), Ok(()));

    let fresh_vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    assert_eq!(fresh_vault.delete_voice_key(VoiceProvider::Qwen), Ok(()));

    backend.set_delete_status_override(&bundle_loc, None);
    backend.set_add_status_override(&bundle_loc, None);
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Loaded("oa-keep".to_string())
    );
}
