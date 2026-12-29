use crate::keychain::*;
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::BTreeSet;
use std::sync::{mpsc, Arc};
use std::time::Duration;

#[test]
fn test_bounded_legacy_discovery_migration_and_short_circuit_on_blocked_bundle() {
    let backend = InMemoryKeychainBackend::new();
    let oa_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Openai);
    let qw_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Qwen);
    let ds_legacy = KeychainItemLocator::legacy_voice(VoiceProvider::Deepseek);

    backend.set_raw_record(&oa_legacy, "legacy-oa", Some("Sonori"));
    backend.set_raw_record(&qw_legacy, "legacy-qw", Some("Sonori"));
    backend.set_raw_record(&ds_legacy, "legacy-ds", Some("Sonori"));
    backend.set_read_status_override(&qw_legacy, Some(ERR_SEC_USER_CANCELED));
    backend.set_read_status_override(&ds_legacy, Some(ERR_SEC_USER_CANCELED));

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    let refresh = vault.refresh_voice_bundle(Some(VoiceProvider::Openai));

    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("legacy-oa".to_string()))
    );
    assert_eq!(
        refresh.pending_legacy_migrations,
        BTreeSet::from([VoiceProvider::Qwen, VoiceProvider::Deepseek])
    );
    assert!(backend.raw_record(&oa_legacy).is_none());
    assert!(backend.raw_record(&qw_legacy).is_some());
    assert!(backend.raw_record(&ds_legacy).is_some());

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
        BTreeSet::from([VoiceProvider::Deepseek])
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

    let retry_blocked = vault.retry_provider_read(VoiceProvider::Deepseek);
    assert_eq!(
        retry_blocked.statuses.get(&VoiceProvider::Deepseek),
        Some(&CredentialReadStatus::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED))
    );
    assert!(backend.raw_record(&ds_legacy).is_some());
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
        r#"{"version":1,"voice":{"deepseek":"ds-dp"}}"#,
        Some(BUNDLE_LABEL),
    );
    let vault_retry = CredentialVault::with_backend_and_policy(
        Arc::clone(&backend_retry) as Arc<dyn KeychainBackend>,
        dp_policy,
        Duration::from_secs(1),
    );
    let retry = vault_retry.retry_provider_read(VoiceProvider::Deepseek);
    assert_eq!(
        retry.statuses.get(&VoiceProvider::Deepseek),
        Some(&CredentialReadStatus::Loaded("ds-dp".to_string()))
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

fn retry_with_slow_read(
    vault: &CredentialVault,
    backend: &InMemoryKeychainBackend,
    locator: &KeychainItemLocator,
    provider: VoiceProvider,
) -> BundleRefreshResult {
    let (entered, release) = backend.hold_next_read(locator);
    let (done, result) = mpsc::channel();
    let vault = vault.clone();
    let worker = std::thread::spawn(move || {
        let _ = done.send(vault.retry_provider_read(provider));
    });
    entered
        .recv_timeout(Duration::from_secs(1))
        .expect("read never started");
    // Hold the actual backend past the 50 ms silent budget, within the 500 ms retry budget.
    assert_eq!(
        result.recv_timeout(Duration::from_millis(120)),
        Err(mpsc::RecvTimeoutError::Timeout),
        "interactive retry returned while the read was still blocked"
    );
    release.send(()).unwrap();
    let retry = result
        .recv_timeout(Duration::from_secs(1))
        .expect("retry did not finish");
    worker.join().unwrap();
    retry
}

#[test]
fn legacy_sonori_bundle_imports_zero_loss_into_vibebuddy_bundle() {
    let backend = InMemoryKeychainBackend::new();
    let legacy_sonori = KeychainItemLocator::legacy_sonori_bundle(KeychainPartition::LegacyFile);
    let vibebuddy_bundle = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    assert_eq!(legacy_sonori.service, "com.sonori.agentvoice.credentials");
    assert_eq!(vibebuddy_bundle.service, "com.vibebuddy.mac.credentials");

    backend.set_raw_record(
        &legacy_sonori,
        r#"{"version":1,"voice":{"openai":"oa-from-sonori","gemini":"gm-from-sonori"}}"#,
        Some("Sonori Credentials"),
    );
    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_millis(50))
        .with_interactive_read_timeout(Duration::from_millis(500));

    let silent = vault.refresh_voice_bundle(None);
    assert!(silent.pending_legacy_sonori_bundle);
    let expected_key_providers: BTreeSet<VoiceProvider> = VoiceProvider::ALL
        .into_iter()
        .filter(|p| p.requires_api_key())
        .collect();
    assert_eq!(silent.pending_legacy_migrations, expected_key_providers);
    assert!(silent
        .statuses
        .values()
        .all(|status| *status == CredentialReadStatus::Missing));
    assert_eq!(
        vault.cached_voice_status(VoiceProvider::Openai),
        Some(CredentialReadStatus::Missing)
    );
    assert!(backend.raw_record(&vibebuddy_bundle).is_none());
    assert_eq!(
        vault.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED)
    );

    let interactive = retry_with_slow_read(&vault, &backend, &legacy_sonori, VoiceProvider::Openai);
    assert!(!interactive.pending_legacy_sonori_bundle);
    assert!(interactive.pending_legacy_migrations.is_empty());
    assert_eq!(
        interactive.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("oa-from-sonori".to_string()))
    );
    assert_eq!(
        interactive.statuses.get(&VoiceProvider::Gemini),
        Some(&CredentialReadStatus::Loaded("gm-from-sonori".to_string()))
    );

    let migrated = backend
        .raw_record(&vibebuddy_bundle)
        .expect("new VibeBuddy bundle must be populated");
    assert_eq!(migrated.label.as_deref(), Some(BUNDLE_LABEL));
    assert!(migrated.value.contains("oa-from-sonori"));
    assert!(migrated.value.contains("gm-from-sonori"));

    // Subsequent reads use the new VibeBuddy bundle without touching the legacy bundle.
    backend.set_read_status_override(&legacy_sonori, Some(ERR_SEC_USER_CANCELED));
    let restarted =
        CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    assert_eq!(
        restarted.read_voice_key(VoiceProvider::Openai),
        CredentialReadStatus::Loaded("oa-from-sonori".to_string())
    );
}

#[test]
fn data_protection_legacy_sonori_bundle_imports_silently_when_entitled() {
    let dp_policy = KeychainStoragePolicy {
        primary_partition: KeychainPartition::DataProtection,
        data_protection_entitled: true,
    };
    let backend = InMemoryKeychainBackend::new();
    let dp_legacy_sonori =
        KeychainItemLocator::legacy_sonori_bundle(KeychainPartition::DataProtection);
    let dp_vibebuddy = KeychainItemLocator::bundle(KeychainPartition::DataProtection);
    backend.set_raw_record(
        &dp_legacy_sonori,
        r#"{"version":1,"voice":{"openai":"oa-dp-sonori"}}"#,
        Some("Sonori Credentials"),
    );

    let vault = CredentialVault::with_backend_and_policy(
        Arc::clone(&backend) as Arc<dyn KeychainBackend>,
        dp_policy,
        Duration::from_secs(1),
    );
    let refresh = vault.refresh_voice_bundle(None);
    assert!(!refresh.pending_legacy_sonori_bundle);
    assert!(refresh.pending_legacy_migrations.is_empty());
    assert_eq!(
        refresh.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("oa-dp-sonori".to_string()))
    );
    assert!(backend.raw_record(&dp_vibebuddy).is_some());
}

#[test]
fn saving_key_before_migration_still_merges_legacy_sonori_without_overwriting_new_key() {
    let backend = InMemoryKeychainBackend::new();
    let legacy_sonori = KeychainItemLocator::legacy_sonori_bundle(KeychainPartition::LegacyFile);
    backend.set_raw_record(
        &legacy_sonori,
        r#"{"version":1,"voice":{"openai":"oa-from-sonori","deepseek":"ds-old-sonori"}}"#,
        Some("Sonori Credentials"),
    );

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    vault
        .save_voice_key(VoiceProvider::Deepseek, "ds-new-vibebuddy")
        .unwrap();

    let retry = vault.retry_provider_read(VoiceProvider::Openai);
    assert!(!retry.pending_legacy_sonori_bundle);
    assert_eq!(
        retry.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("oa-from-sonori".to_string()))
    );
    assert_eq!(
        retry.statuses.get(&VoiceProvider::Deepseek),
        Some(&CredentialReadStatus::Loaded("ds-new-vibebuddy".to_string()))
    );
}

#[test]
fn interactive_retry_times_out_while_backend_is_still_blocked() {
    let backend = InMemoryKeychainBackend::new();
    let bundle = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    let (entered, release) = backend.hold_next_read(&bundle);
    let vault = CredentialVault::with_memory_backend(backend, Duration::from_millis(50))
        .with_interactive_read_timeout(Duration::from_millis(500));
    let (done, result) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _ = done.send(vault.retry_provider_read(VoiceProvider::Openai));
    });
    entered.recv_timeout(Duration::from_secs(1)).unwrap();
    let retry = result
        .recv_timeout(Duration::from_secs(1))
        .expect("retry ignored its timeout");
    release.send(()).unwrap();
    worker.join().unwrap();
    assert_eq!(
        retry.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::TimedOut)
    );
}

#[test]
fn retry_provider_read_uses_interactive_timeout_for_bundle_and_single_legacy_slot() {
    let backend = InMemoryKeychainBackend::new();
    let vibebuddy_bundle = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
    backend.set_raw_record(
        &vibebuddy_bundle,
        r#"{"version":1,"voice":{"openai":"oa-slow"}}"#,
        Some(BUNDLE_LABEL),
    );
    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_millis(50))
        .with_interactive_read_timeout(Duration::from_millis(500));
    let (entered, release) = backend.hold_next_read(&vibebuddy_bundle);

    let silent = vault.refresh_voice_bundle(None);
    entered.recv_timeout(Duration::from_secs(1)).unwrap();
    release.send(()).unwrap();
    assert_eq!(
        silent.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::TimedOut)
    );

    let retry = retry_with_slow_read(&vault, &backend, &vibebuddy_bundle, VoiceProvider::Openai);
    assert_eq!(
        retry.statuses.get(&VoiceProvider::Openai),
        Some(&CredentialReadStatus::Loaded("oa-slow".to_string()))
    );

    let legacy_backend = InMemoryKeychainBackend::new();
    let legacy_deepseek = KeychainItemLocator::legacy_voice(VoiceProvider::Deepseek);
    legacy_backend.set_raw_record(&legacy_deepseek, "ds-slow-legacy", Some("Sonori"));
    let legacy_vault =
        CredentialVault::with_memory_backend(Arc::clone(&legacy_backend), Duration::from_millis(50))
            .with_interactive_read_timeout(Duration::from_millis(500));
    let retry_legacy = retry_with_slow_read(
        &legacy_vault,
        &legacy_backend,
        &legacy_deepseek,
        VoiceProvider::Deepseek,
    );
    assert_eq!(
        retry_legacy.statuses.get(&VoiceProvider::Deepseek),
        Some(&CredentialReadStatus::Loaded("ds-slow-legacy".to_string()))
    );
    assert!(legacy_backend.raw_record(&legacy_deepseek).is_none());
}

#[test]
fn interactive_retry_deletes_empty_legacy_sonori_bundle_to_prevent_loop() {
    let backend = InMemoryKeychainBackend::new();
    let legacy_sonori = KeychainItemLocator::legacy_sonori_bundle(KeychainPartition::LegacyFile);
    backend.set_raw_record(
        &legacy_sonori,
        r#"{"version":1,"voice":{}}"#,
        Some("Sonori Credentials"),
    );

    let vault = CredentialVault::with_memory_backend(Arc::clone(&backend), Duration::from_secs(1));
    assert!(vault.refresh_voice_bundle(None).pending_legacy_sonori_bundle);

    let retry = vault.retry_provider_read(VoiceProvider::Openai);
    assert!(!retry.pending_legacy_sonori_bundle);
    assert!(backend.raw_record(&legacy_sonori).is_none());

    let next_refresh = vault.refresh_voice_bundle(None);
    assert!(!next_refresh.pending_legacy_sonori_bundle);
    assert!(next_refresh.pending_legacy_migrations.is_empty());
}
