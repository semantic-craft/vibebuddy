use crate::keychain::{
    CredentialBundlePayload, KeychainBackend, KeychainItemLocator, KeychainRecord,
    ERR_SEC_DECODE, ERR_SEC_INTERACTION_NOT_ALLOWED, ERR_SEC_ITEM_NOT_FOUND,
};
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use super::CredentialVault;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BundleBlockReason {
    Denied(i32),
    TimedOut,
    Corrupt,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum BundleKnowledge {
    #[default]
    Unknown,
    ConfirmedEmpty,
    Loaded(BTreeMap<VoiceProvider, String>),
    UncommittedRecovery(BTreeMap<VoiceProvider, String>),
    Blocked(BundleBlockReason),
}

pub(super) enum BundleProbe {
    Loaded(BTreeMap<VoiceProvider, String>),
    Empty,
    LegacySonoriPending,
    Blocked(BundleBlockReason),
}

pub(super) enum BaseBundleSource {
    Persisted(BTreeMap<VoiceProvider, String>),
    UncommittedRecovery(BTreeMap<VoiceProvider, String>),
    Empty,
}

#[derive(Default)]
pub(super) struct VaultSyncState {
    #[cfg(test)]
    pub(super) reader_waiting: Option<mpsc::Sender<()>>,
    #[cfg(test)]
    pub(super) read_latency: Option<(KeychainItemLocator, Duration)>,
    pub(super) active_voice_mutations: BTreeSet<VoiceProvider>,
    pub(super) bundle_mutating: bool,
    pub(super) write_revision: u64,
    pub(super) knowledge: BundleKnowledge,
    pub(super) cached_voice_status: BTreeMap<VoiceProvider, CredentialReadStatus>,
}

pub(super) struct MutationGuard<'a> {
    pub(super) sync_state: &'a (Mutex<VaultSyncState>, Condvar),
    pub(super) targets: BTreeSet<VoiceProvider>,
}

impl Drop for MutationGuard<'_> {
    fn drop(&mut self) {
        let (lock, cvar) = self.sync_state;
        // Recover from poisoned state so Drop never double-panics and always clears active flags.
        let mut state = lock_or_recover(lock);
        state.bundle_mutating = false;
        for provider in &self.targets {
            state.active_voice_mutations.remove(provider);
        }
        state.write_revision += 1;
        cvar.notify_all();
    }
}

pub(super) fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn wait_or_recover<'a, T>(cvar: &Condvar, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    cvar.wait(guard).unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl CredentialVault {
    pub(super) fn bundle_locator(&self) -> KeychainItemLocator {
        KeychainItemLocator::bundle(self.policy.primary_partition)
    }

    pub(super) fn raw_read_off_queue(
        &self,
        locator: &KeychainItemLocator,
        timeout: Duration,
    ) -> Result<Result<KeychainRecord, i32>, ()> {
        #[cfg(test)]
        if lock_or_recover(&self.sync_state.0).read_latency.as_ref()
            .is_some_and(|(key, latency)| key == locator && *latency >= timeout)
        {
            return Err(());
        }
        let backend: Arc<dyn KeychainBackend> = Arc::clone(&self.backend);
        let locator = locator.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let res = backend.copy_matching(&locator);
            let _ = tx.send(res);
        });
        rx.recv_timeout(timeout).map_err(|_| ())
    }

    pub(super) fn block_reason_to_read_status(reason: BundleBlockReason) -> CredentialReadStatus {
        match reason {
            BundleBlockReason::Denied(code) => Self::map_read_error(code),
            BundleBlockReason::TimedOut => CredentialReadStatus::TimedOut,
            BundleBlockReason::Corrupt => CredentialReadStatus::Denied(ERR_SEC_DECODE),
        }
    }

    pub(super) fn block_reason_to_mutation_error(
        reason: BundleBlockReason,
    ) -> CredentialMutationError {
        match reason {
            BundleBlockReason::Denied(code) => Self::map_mutation_error(code),
            BundleBlockReason::TimedOut => CredentialMutationError::TimedOut,
            BundleBlockReason::Corrupt => CredentialMutationError::Failed(ERR_SEC_DECODE),
        }
    }

    pub(super) fn mutation_error_to_block_reason(
        err: CredentialMutationError,
    ) -> BundleBlockReason {
        match err {
            CredentialMutationError::Denied(code) => BundleBlockReason::Denied(code),
            CredentialMutationError::TimedOut => BundleBlockReason::TimedOut,
            CredentialMutationError::Failed(ERR_SEC_DECODE) => BundleBlockReason::Corrupt,
            CredentialMutationError::Failed(code) => BundleBlockReason::Denied(code),
            CredentialMutationError::InProgress | CredentialMutationError::Superseded => {
                BundleBlockReason::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED)
            }
        }
    }

    pub(super) fn read_timeout_for(&self, interactive: bool) -> Duration {
        if interactive {
            self.interactive_read_timeout
        } else {
            self.read_timeout
        }
    }

    pub(super) fn probe_raw_bundle(&self, locator: &KeychainItemLocator) -> BundleProbe {
        self.probe_raw_bundle_with_timeout(locator, self.read_timeout)
    }

    pub(super) fn probe_raw_bundle_with_timeout(
        &self,
        locator: &KeychainItemLocator,
        timeout: Duration,
    ) -> BundleProbe {
        match self.raw_read_off_queue(locator, timeout) {
            Ok(Ok(record)) => match CredentialBundlePayload::parse(&record.value) {
                Ok(map) => BundleProbe::Loaded(map),
                Err(()) => BundleProbe::Blocked(BundleBlockReason::Corrupt),
            },
            Ok(Err(ERR_SEC_ITEM_NOT_FOUND)) => BundleProbe::Empty,
            Ok(Err(code)) => BundleProbe::Blocked(BundleBlockReason::Denied(code)),
            Err(()) => BundleProbe::Blocked(BundleBlockReason::TimedOut),
        }
    }

    pub(super) fn wait_idle_or_uncommitted(
        &self,
    ) -> Result<BundleProbe, MutexGuard<'_, VaultSyncState>> {
        let (lock, cvar) = &*self.sync_state;
        let mut state = lock_or_recover(lock);
        while state.bundle_mutating {
            state = wait_or_recover(cvar, state);
        }
        if let BundleKnowledge::UncommittedRecovery(ref map) = state.knowledge {
            return Ok(BundleProbe::Loaded(map.clone()));
        }
        Err(state)
    }

    pub(super) fn read_or_recover_bundle(&self, interactive: bool) -> BundleProbe {
        let rev_before = match self.wait_idle_or_uncommitted() {
            Ok(probe) => return probe,
            Err(state) => state.write_revision,
        };

        let probe = self.probe_raw_bundle_with_timeout(
            &self.bundle_locator(),
            self.read_timeout_for(interactive),
        );

        let mut state = match self.wait_idle_or_uncommitted() {
            Ok(probe) => return probe,
            Err(state) => state,
        };
        if state.write_revision != rev_before {
            match &state.knowledge {
                BundleKnowledge::Loaded(map) | BundleKnowledge::UncommittedRecovery(map) => {
                    return BundleProbe::Loaded(map.clone());
                }
                BundleKnowledge::ConfirmedEmpty => return BundleProbe::Empty,
                BundleKnowledge::Blocked(reason) => return BundleProbe::Blocked(*reason),
                BundleKnowledge::Unknown => {}
            }
        }

        state.knowledge = match &probe {
            BundleProbe::Loaded(map) => BundleKnowledge::Loaded(map.clone()),
            BundleProbe::Empty | BundleProbe::LegacySonoriPending => {
                BundleKnowledge::ConfirmedEmpty
            }
            BundleProbe::Blocked(reason) => BundleKnowledge::Blocked(*reason),
        };
        probe
    }
}
