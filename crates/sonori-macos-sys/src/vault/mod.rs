mod bundle;
mod migration;
mod storage;
mod sync;

use crate::keychain::{
    InMemoryKeychainBackend, KeychainBackend, KeychainStoragePolicy, SecurityFrameworkKeychain,
    VerificationRuntime, ERR_SEC_AUTH_FAILED, ERR_SEC_INTERACTION_NOT_ALLOWED,
    ERR_SEC_ITEM_NOT_FOUND, ERR_SEC_USER_CANCELED,
};
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use sync::{lock_or_recover, VaultSyncState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleRefreshResult {
    pub statuses: BTreeMap<VoiceProvider, CredentialReadStatus>,
    pub pending_legacy_migrations: BTreeSet<VoiceProvider>,
    pub pending_legacy_sonori_bundle: bool,
}

#[derive(Clone)]
pub struct CredentialVault {
    backend: Arc<dyn KeychainBackend>,
    policy: KeychainStoragePolicy,
    read_timeout: Duration,
    interactive_read_timeout: Duration,
    uses_memory_backend: bool,
    mutation_queue_lock: Arc<Mutex<()>>,
    sync_state: Arc<(Mutex<VaultSyncState>, Condvar)>,
}

impl CredentialVault {
    pub const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(5);
    pub const DEFAULT_INTERACTIVE_READ_TIMEOUT: Duration = Duration::from_secs(60);

    pub fn new_for_current_process() -> Self {
        let runtime = VerificationRuntime::detect_current_process();
        if runtime.use_memory_credentials {
            Self::with_memory_backend(InMemoryKeychainBackend::new(), Self::DEFAULT_READ_TIMEOUT)
                .with_interactive_read_timeout(Self::DEFAULT_INTERACTIVE_READ_TIMEOUT)
        } else {
            let policy = KeychainStoragePolicy::detect_for_current_process();
            Self::with_backend_and_policy(
                Arc::new(SecurityFrameworkKeychain::new(policy)),
                policy,
                Self::DEFAULT_READ_TIMEOUT,
            )
            .with_interactive_read_timeout(Self::DEFAULT_INTERACTIVE_READ_TIMEOUT)
        }
    }

    pub fn with_memory_backend(
        backend: Arc<InMemoryKeychainBackend>,
        read_timeout: Duration,
    ) -> Self {
        let mut vault = Self::with_backend_and_policy(
            backend,
            KeychainStoragePolicy::legacy_default(),
            read_timeout,
        );
        vault.uses_memory_backend = true;
        vault
    }

    pub fn with_backend(backend: Arc<dyn KeychainBackend>, read_timeout: Duration) -> Self {
        Self::with_backend_and_policy(backend, KeychainStoragePolicy::legacy_default(), read_timeout)
    }

    pub fn with_backend_and_policy(
        backend: Arc<dyn KeychainBackend>,
        policy: KeychainStoragePolicy,
        read_timeout: Duration,
    ) -> Self {
        Self {
            backend,
            policy,
            read_timeout,
            interactive_read_timeout: read_timeout,
            uses_memory_backend: false,
            mutation_queue_lock: Arc::new(Mutex::new(())),
            sync_state: Arc::new((Mutex::new(VaultSyncState::default()), Condvar::new())),
        }
    }

    pub fn with_interactive_read_timeout(mut self, timeout: Duration) -> Self {
        self.interactive_read_timeout = timeout;
        self
    }

    #[cfg(test)]
    pub(crate) fn observe_reader_wait(&self) -> std::sync::mpsc::Receiver<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        lock_or_recover(&self.sync_state.0).reader_waiting = Some(tx);
        rx
    }

    #[cfg(test)]
    pub(crate) fn simulate_read_latency(&self, key: &crate::KeychainItemLocator, latency: Duration) {
        lock_or_recover(&self.sync_state.0).read_latency = Some((key.clone(), latency));
    }

    pub fn uses_memory_backend(&self) -> bool {
        self.uses_memory_backend
    }

    pub fn cached_voice_status(&self, provider: VoiceProvider) -> Option<CredentialReadStatus> {
        lock_or_recover(&self.sync_state.0)
            .cached_voice_status
            .get(&provider)
            .cloned()
    }

    pub fn map_read_error(status: i32) -> CredentialReadStatus {
        match status {
            ERR_SEC_ITEM_NOT_FOUND => CredentialReadStatus::Missing,
            ERR_SEC_USER_CANCELED | ERR_SEC_AUTH_FAILED | ERR_SEC_INTERACTION_NOT_ALLOWED => {
                CredentialReadStatus::Denied(status)
            }
            other => CredentialReadStatus::Denied(other),
        }
    }

    pub fn map_mutation_error(status: i32) -> CredentialMutationError {
        match status {
            ERR_SEC_USER_CANCELED | ERR_SEC_AUTH_FAILED | ERR_SEC_INTERACTION_NOT_ALLOWED => {
                CredentialMutationError::Denied(status)
            }
            other => CredentialMutationError::Failed(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::{KeychainItemLocator, KeychainRecord};

    #[test]
    fn poisoned_sync_mutex_and_panicking_mutation_guard_recover_without_abort() {
        struct PanicOnDeleteBackend;

        impl KeychainBackend for PanicOnDeleteBackend {
            fn copy_matching(&self, _locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
                Err(ERR_SEC_ITEM_NOT_FOUND)
            }
            fn item_exists(&self, _locator: &KeychainItemLocator) -> Result<bool, i32> {
                Ok(false)
            }
            fn add(&self, _locator: &KeychainItemLocator, _label: &str, _value: &str) -> Result<(), i32> {
                Ok(())
            }
            fn delete(&self, _locator: &KeychainItemLocator) -> Result<(), i32> {
                panic!("simulated backend panic while MutationGuard is active");
            }
        }

        let vault = CredentialVault::with_backend(
            Arc::new(PanicOnDeleteBackend),
            Duration::from_millis(200),
        );

        // Poison sync_state directly in a panicking thread before running a mutation.
        let sync_ref = Arc::clone(&vault.sync_state);
        let poisoner = std::thread::spawn(move || {
            let _guard = sync_ref.0.lock().unwrap();
            panic!("intentional poison");
        });
        assert!(poisoner.join().is_err());
        assert!(vault.sync_state.0.is_poisoned());

        // MutationGuard::drop must not double-panic during unwinding even on poisoned mutex.
        let vault_panic = vault.clone();
        let panic_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _ = vault_panic.save_voice_key(VoiceProvider::Openai, "sk-test");
        }));
        assert!(panic_res.is_err());

        // After unwinding, flags are cleared and subsequent reads do not panic.
        let mem_vault =
            CredentialVault::with_memory_backend(InMemoryKeychainBackend::new(), Duration::from_millis(200));
        let mem_sync = Arc::clone(&mem_vault.sync_state);
        let _ = std::thread::spawn(move || {
            let _g = mem_sync.0.lock().unwrap();
            panic!("poison mem vault");
        })
        .join();
        assert_eq!(
            mem_vault.save_voice_key(VoiceProvider::Openai, "sk-recovered"),
            Ok(())
        );
        assert_eq!(
            mem_vault.read_voice_key(VoiceProvider::Openai),
            CredentialReadStatus::Loaded("sk-recovered".to_string())
        );
        assert_eq!(
            mem_vault.cached_voice_status(VoiceProvider::Openai),
            Some(CredentialReadStatus::Loaded("sk-recovered".to_string()))
        );
    }
}
