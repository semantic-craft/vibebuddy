use crate::keychain::*;
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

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
    let (entered, release) = backend.hold_next_read(&bundle_loc);

    let vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(30),
    );
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Deepseek),
        CredentialReadStatus::TimedOut
    );

    entered.recv_timeout(Duration::from_secs(1)).unwrap();
    let (done, result) = std::sync::mpsc::channel();
    let writer = vault.clone();
    let handle = std::thread::spawn(move || {
        done.send(writer.save_voice_key(VoiceProvider::Qwen, "qwen-fast-key")).unwrap();
    });
    result.recv_timeout(Duration::from_millis(120))
        .expect("mutation blocked by timed-out read")
        .expect("mutation must not wait on timed-out raw read");
    handle.join().unwrap();
    drop(release);
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Qwen),
        CredentialReadStatus::Loaded("qwen-fast-key".to_string())
    );
}

#[test]
fn test_duplicate_voice_mutation_is_rejected_until_save_finishes_then_delete_wins() {
    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    let (entered, release) = backend.hold_next_write(&bundle_loc);
    let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));

    let v_save = vault.clone();
    let handle = std::thread::spawn(move || {
        v_save.save_voice_key(VoiceProvider::Openai, "openai-k1")
    });

    entered.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(
        vault.save_voice_key(VoiceProvider::Openai, "openai-k2"),
        Err(CredentialMutationError::InProgress)
    );
    assert_eq!(
        vault.delete_voice_key(VoiceProvider::Openai),
        Err(CredentialMutationError::InProgress)
    );

    drop(release);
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
    let (entered, release) = backend.hold_next_write(&bundle_loc);
    let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));

    let v_save = vault.clone();
    let writer = std::thread::spawn(move || {
        v_save.save_voice_key(VoiceProvider::Gemini, "confirmed-gemini-key")
    });

    entered.recv_timeout(Duration::from_secs(1)).unwrap();
    let waiting = vault.observe_reader_wait();
    let reader = std::thread::spawn(move || vault.read_voice_key(VoiceProvider::Gemini));
    waiting.recv_timeout(Duration::from_secs(1)).expect("read must wait on save");
    drop(release);
    let read_status = reader.join().unwrap();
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
            (VoiceProvider::Deepseek, Some("ds-1")),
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
        refresh.statuses.get(&VoiceProvider::Deepseek),
        Some(&CredentialReadStatus::Loaded("ds-1".to_string()))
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
            vault.save_voice_key(VoiceProvider::Deepseek, "ds-new"),
            Err(CredentialMutationError::Denied(code))
        );
        assert_eq!(
            backend.raw_record(&bundle_loc).unwrap().value,
            initial_json
        );
    }
    backend.set_read_status_override(&bundle_loc, None);

    let (entered, release) = backend.hold_next_read(&bundle_loc);
    let timeout_vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(20),
    );
    assert_eq!(
        timeout_vault.save_voice_key(VoiceProvider::Deepseek, "ds-new"),
        Err(CredentialMutationError::TimedOut)
    );
    assert_eq!(
        backend.raw_record(&bundle_loc).unwrap().value,
        initial_json
    );
    entered.recv_timeout(Duration::from_secs(1)).unwrap();
    drop(release);

    backend.set_raw_record(&bundle_loc, "{not-valid-json", Some(BUNDLE_LABEL));
    let corrupt_vault = CredentialVault::with_memory_backend(
        Arc::clone(&backend),
        Duration::from_millis(50),
    );
    assert_eq!(
        corrupt_vault.save_voice_key(VoiceProvider::Deepseek, "ds-new"),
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
fn test_bundle_parse_ignores_retired_grok_and_mimo_keys_but_rejects_unknown_keys() {
    let mixed = r#"{"version":1,"voice":{"openai":"sk-live","grok":"xai-old","mimo":"mimo-old"}}"#;
    assert_eq!(
        CredentialBundlePayload::parse(mixed),
        Ok(BTreeMap::from([(VoiceProvider::Openai, "sk-live".to_string())]))
    );

    let retired_only = r#"{"version":1,"voice":{"grok":"xai-old","mimo":"mimo-old"}}"#;
    assert_eq!(
        CredentialBundlePayload::parse(retired_only),
        Ok(BTreeMap::new())
    );

    let retired_mixed_case_and_null =
        r#"{"version":1,"voice":{"openai":"sk-live","Grok":null,"MIMO":123," mimo ":"old"}}"#;
    assert_eq!(
        CredentialBundlePayload::parse(retired_mixed_case_and_null),
        Ok(BTreeMap::from([(VoiceProvider::Openai, "sk-live".to_string())]))
    );

    let active_non_string = r#"{"version":1,"voice":{"openai":123}}"#;
    assert_eq!(CredentialBundlePayload::parse(active_non_string), Err(()));
    let active_null = r#"{"version":1,"voice":{"openai":null}}"#;
    assert_eq!(CredentialBundlePayload::parse(active_null), Err(()));

    let bogus = r#"{"version":1,"voice":{"openai":"sk-live","bogus":"nope"}}"#;
    assert_eq!(CredentialBundlePayload::parse(bogus), Err(()));

    let backend = InMemoryKeychainBackend::new();
    let bundle_loc = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_raw_record(&bundle_loc, mixed, Some(BUNDLE_LABEL));
    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    let refresh = vault.refresh_voice_bundle(None);
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("sk-live".to_string()))
    );
    vault.save_voice_key(VoiceProvider::Qwen, "qw-live").unwrap();
    let rewritten = backend.raw_record(&bundle_loc).unwrap().value;
    assert!(!rewritten.contains("xai-old"));
    assert!(!rewritten.contains("mimo-old"));
    assert!(rewritten.contains("sk-live"));
    assert!(rewritten.contains("qw-live"));

    let retired_backend = InMemoryKeychainBackend::new();
    retired_backend.set_raw_record(&bundle_loc, retired_only, Some(BUNDLE_LABEL));
    let retired_vault =
        CredentialVault::with_memory_backend(Arc::clone(&retired_backend), Duration::from_secs(1));
    let retired_refresh = retired_vault.refresh_voice_bundle(None);
    assert_eq!(
        retired_refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Missing)
    );
    retired_vault
        .save_voice_key(VoiceProvider::Openai, "sk-fresh")
        .expect("bundle with only retired keys must not fail as Corrupt");

    let bogus_backend = InMemoryKeychainBackend::new();
    bogus_backend.set_raw_record(&bundle_loc, bogus, Some(BUNDLE_LABEL));
    let bogus_vault =
        CredentialVault::with_memory_backend(Arc::clone(&bogus_backend), Duration::from_secs(1));
    assert_eq!(
        bogus_vault.save_voice_key(VoiceProvider::Qwen, "qw-blocked"),
        Err(CredentialMutationError::Failed(ERR_SEC_DECODE))
    );
}
