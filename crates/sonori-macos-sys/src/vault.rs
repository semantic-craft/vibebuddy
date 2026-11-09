use crate::keychain::*;
use sonori_contract::{
    CredentialMutationError, CredentialReadStatus, RepairOutcome, VoiceProvider,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

#[derive(Default)]
struct VaultSyncState {
    active_voice_mutations: BTreeSet<VoiceProvider>,
    summary_mutating: bool,
    write_revision: u64,
    cached_voice_status: BTreeMap<VoiceProvider, CredentialReadStatus>,
}

#[derive(Clone)]
pub struct CredentialVault {
    backend: Arc<dyn KeychainBackend>,
    read_timeout: Duration,
    uses_memory_backend: bool,
    mutation_queue_lock: Arc<Mutex<()>>,
    sync_state: Arc<(Mutex<VaultSyncState>, Condvar)>,
}

impl CredentialVault {
    pub const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(5);

    pub fn new_for_current_process() -> Self {
        let runtime = VerificationRuntime::detect_current_process();
        if runtime.use_memory_credentials {
            Self::with_memory_backend(InMemoryKeychainBackend::new(), Self::DEFAULT_READ_TIMEOUT)
        } else {
            Self::with_backend(Arc::new(SecurityFrameworkKeychain), Self::DEFAULT_READ_TIMEOUT)
        }
    }

    pub fn with_memory_backend(
        backend: Arc<InMemoryKeychainBackend>,
        read_timeout: Duration,
    ) -> Self {
        Self {
            backend,
            read_timeout,
            uses_memory_backend: true,
            mutation_queue_lock: Arc::new(Mutex::new(())),
            sync_state: Arc::new((Mutex::new(VaultSyncState::default()), Condvar::new())),
        }
    }

    pub fn with_backend(backend: Arc<dyn KeychainBackend>, read_timeout: Duration) -> Self {
        Self {
            backend,
            read_timeout,
            uses_memory_backend: false,
            mutation_queue_lock: Arc::new(Mutex::new(())),
            sync_state: Arc::new((Mutex::new(VaultSyncState::default()), Condvar::new())),
        }
    }

    pub fn uses_memory_backend(&self) -> bool {
        self.uses_memory_backend
    }

    pub fn current_write_revision(&self) -> u64 {
        self.sync_state.0.lock().unwrap().write_revision
    }

    pub fn set_cached_voice_status(&self, provider: VoiceProvider, status: CredentialReadStatus) {
        self.sync_state
            .0
            .lock()
            .unwrap()
            .cached_voice_status
            .insert(provider, status);
    }

    pub fn read(&self, slot: &CredentialSlot) -> CredentialReadStatus {
        match slot {
            CredentialSlot::Voice(provider) => {
                let (lock, cvar) = &*self.sync_state;
                let mut state = lock.lock().unwrap();
                while state.active_voice_mutations.contains(provider) {
                    state = cvar.wait(state).unwrap();
                }
            }
            CredentialSlot::TextService(_) => {
                let (lock, cvar) = &*self.sync_state;
                let mut state = lock.lock().unwrap();
                while state.summary_mutating {
                    state = cvar.wait(state).unwrap();
                }
            }
        }

        let raw = self.raw_read_off_queue(slot, self.read_timeout);
        let status = match raw {
            Ok(Ok(record)) => CredentialReadStatus::Loaded(record.value),
            Ok(Err(code)) => Self::map_read_error(code),
            Err(()) => CredentialReadStatus::TimedOut,
        };

        if let CredentialSlot::Voice(provider) = slot {
            self.sync_state
                .0
                .lock()
                .unwrap()
                .cached_voice_status
                .insert(*provider, status.clone());
        }
        status
    }

    fn raw_read_off_queue(
        &self,
        slot: &CredentialSlot,
        timeout: Duration,
    ) -> Result<Result<KeychainRecord, i32>, ()> {
        let backend = Arc::clone(&self.backend);
        let service = slot.service();
        let account = slot.account().to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let res = backend.copy_matching(&service, &account);
            let _ = tx.send(res);
        });
        rx.recv_timeout(timeout).map_err(|_| ())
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

    pub fn save_voice_key(
        &self,
        provider: VoiceProvider,
        key: &str,
    ) -> Result<(), CredentialMutationError> {
        {
            let (lock, _) = &*self.sync_state;
            let mut state = lock.lock().unwrap();
            if state.active_voice_mutations.contains(&provider) {
                return Err(CredentialMutationError::InProgress);
            }
            state.active_voice_mutations.insert(provider);
            state.write_revision += 1;
        }

        let slot = CredentialSlot::Voice(provider);
        let result = {
            let _queue_guard = self.mutation_queue_lock.lock().unwrap();
            self.backend
                .upsert(
                    &slot.service(),
                    slot.account(),
                    CredentialSlot::EXPECTED_LABEL,
                    key,
                )
                .map_err(Self::map_mutation_error)
        };

        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        state.write_revision += 1;
        if result.is_ok() {
            state
                .cached_voice_status
                .insert(provider, CredentialReadStatus::Loaded(key.to_string()));
        }
        state.active_voice_mutations.remove(&provider);
        cvar.notify_all();
        result
    }

    pub fn delete_voice_key(&self, provider: VoiceProvider) -> Result<(), CredentialMutationError> {
        {
            let (lock, _) = &*self.sync_state;
            let mut state = lock.lock().unwrap();
            if state.active_voice_mutations.contains(&provider) {
                return Err(CredentialMutationError::InProgress);
            }
            state.active_voice_mutations.insert(provider);
            state.write_revision += 1;
        }

        let slot = CredentialSlot::Voice(provider);
        let result = {
            let _queue_guard = self.mutation_queue_lock.lock().unwrap();
            self.backend
                .delete(&slot.service(), slot.account())
                .map_err(Self::map_mutation_error)
        };

        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        state.write_revision += 1;
        if result.is_ok() {
            state
                .cached_voice_status
                .insert(provider, CredentialReadStatus::Missing);
        }
        state.active_voice_mutations.remove(&provider);
        cvar.notify_all();
        result
    }

    pub fn update_summary_keys(
        &self,
        primary: (&str, Option<&str>),
        fallback: (&str, Option<&str>),
        inter_key_delay: Option<Duration>,
    ) -> Result<(), CredentialMutationError> {
        {
            let (lock, cvar) = &*self.sync_state;
            let mut state = lock.lock().unwrap();
            while state.summary_mutating {
                state = cvar.wait(state).unwrap();
            }
            state.summary_mutating = true;
            state.write_revision += 1;
        }

        let result = {
            let _queue_guard = self.mutation_queue_lock.lock().unwrap();
            let p_slot = CredentialSlot::TextService(primary.0.to_string());
            let f_slot = CredentialSlot::TextService(fallback.0.to_string());

            let r1 = match primary.1 {
                Some(val) => self.backend.upsert(
                    &p_slot.service(),
                    p_slot.account(),
                    CredentialSlot::EXPECTED_LABEL,
                    val,
                ),
                None => self.backend.delete(&p_slot.service(), p_slot.account()),
            };
            if let Err(code) = r1 {
                Err(Self::map_mutation_error(code))
            } else {
                if let Some(d) = inter_key_delay {
                    std::thread::sleep(d);
                }
                let r2 = match fallback.1 {
                    Some(val) => self.backend.upsert(
                        &f_slot.service(),
                        f_slot.account(),
                        CredentialSlot::EXPECTED_LABEL,
                        val,
                    ),
                    None => self.backend.delete(&f_slot.service(), f_slot.account()),
                };
                r2.map_err(Self::map_mutation_error)
            }
        };

        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        state.write_revision += 1;
        state.summary_mutating = false;
        cvar.notify_all();
        result
    }

    pub fn read_summary_snapshot(
        &self,
        primary_id: &str,
        fallback_id: &str,
    ) -> (CredentialReadStatus, CredentialReadStatus) {
        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        while state.summary_mutating {
            state = cvar.wait(state).unwrap();
        }
        let p_slot = CredentialSlot::TextService(primary_id.to_string());
        let f_slot = CredentialSlot::TextService(fallback_id.to_string());
        let p_res = match self.raw_read_off_queue(&p_slot, self.read_timeout) {
            Ok(Ok(rec)) => CredentialReadStatus::Loaded(rec.value),
            Ok(Err(code)) => Self::map_read_error(code),
            Err(()) => CredentialReadStatus::TimedOut,
        };
        let f_res = match self.raw_read_off_queue(&f_slot, self.read_timeout) {
            Ok(Ok(rec)) => CredentialReadStatus::Loaded(rec.value),
            Ok(Err(code)) => Self::map_read_error(code),
            Err(()) => CredentialReadStatus::TimedOut,
        };
        drop(state);
        (p_res, f_res)
    }

    pub fn run_legacy_repair(
        &self,
        provider: VoiceProvider,
        expected_value: &str,
        scheduled_revision: u64,
        ticket: Arc<CredentialRepairTicket>,
        queue_wait_budget: Duration,
    ) -> RepairOutcome {
        let vault = self.clone();
        let expected = expected_value.to_string();
        let worker_ticket = Arc::clone(&ticket);
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel::<RepairOutcome>();

        std::thread::spawn(move || {
            let _queue_guard = vault.mutation_queue_lock.lock().unwrap();
            if !worker_ticket.begin() {
                let _ = done_tx.send(RepairOutcome::ExpiredBeforeStart);
                return;
            }
            let _ = started_tx.send(());

            if vault.current_write_revision() != scheduled_revision {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::Superseded);
                return;
            }

            let slot = CredentialSlot::Voice(provider);
            let current = vault.backend.copy_matching(&slot.service(), slot.account());
            let record = match current {
                Ok(rec) => rec,
                Err(ERR_SEC_ITEM_NOT_FOUND) => {
                    worker_ticket.finish();
                    let _ = done_tx.send(RepairOutcome::Superseded);
                    return;
                }
                Err(code) => {
                    worker_ticket.finish();
                    let _ = done_tx.send(RepairOutcome::Failed(code));
                    return;
                }
            };

            if vault.current_write_revision() != scheduled_revision || record.value != expected {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::Superseded);
                return;
            }

            if record.label.as_deref() == Some(CredentialSlot::EXPECTED_LABEL) {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::NotNeeded);
                return;
            }

            if let Err(code) = vault.backend.delete(&slot.service(), slot.account()) {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::Failed(code));
                return;
            }
            let outcome = match vault.backend.upsert(
                &slot.service(),
                slot.account(),
                CredentialSlot::EXPECTED_LABEL,
                &record.value,
            ) {
                Ok(()) => RepairOutcome::Repaired,
                Err(code) => RepairOutcome::Failed(code),
            };
            worker_ticket.finish();
            let _ = done_tx.send(outcome);
        });

        let deadline = Instant::now() + queue_wait_budget;
        loop {
            if started_rx.try_recv().is_ok() || ticket.state() != CredentialRepairTicket::STATE_PENDING {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                if ticket.cancel_if_pending() {
                    return RepairOutcome::ExpiredBeforeStart;
                }
                break;
            }
            let remaining = (deadline - now).min(Duration::from_millis(5));
            if started_rx.recv_timeout(remaining).is_ok() {
                break;
            }
        }

        done_rx.recv().unwrap_or(RepairOutcome::ExpiredBeforeStart)
    }

    pub fn refresh_voice_providers(
        &self,
        providers: &[VoiceProvider],
    ) -> BTreeMap<VoiceProvider, CredentialReadStatus> {
        let mut results = BTreeMap::new();
        let mut timed_out = false;

        for &provider in providers {
            if !provider.requires_api_key() {
                continue;
            }
            if timed_out {
                let fallback = self
                    .sync_state
                    .0
                    .lock()
                    .unwrap()
                    .cached_voice_status
                    .get(&provider)
                    .cloned()
                    .unwrap_or(CredentialReadStatus::TimedOut);
                results.insert(provider, fallback);
                continue;
            }

            let status = self.read(&CredentialSlot::Voice(provider));
            if status == CredentialReadStatus::TimedOut {
                timed_out = true;
            }
            results.insert(provider, status);
        }

        results
    }
}
