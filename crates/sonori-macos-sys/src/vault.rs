use crate::keychain::*;
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BundleBlockReason {
    Denied(i32),
    TimedOut,
    Corrupt,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum BundleKnowledge {
    #[default]
    Unknown,
    ConfirmedEmpty,
    Loaded(BTreeMap<VoiceProvider, String>),
    UncommittedRecovery(BTreeMap<VoiceProvider, String>),
    Blocked(BundleBlockReason),
}

enum BundleProbe {
    Loaded(BTreeMap<VoiceProvider, String>),
    Empty,
    Blocked(BundleBlockReason),
}

enum BaseBundleSource {
    Persisted(BTreeMap<VoiceProvider, String>),
    UncommittedRecovery(BTreeMap<VoiceProvider, String>),
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleRefreshResult {
    pub statuses: BTreeMap<VoiceProvider, CredentialReadStatus>,
    pub pending_legacy_migrations: BTreeSet<VoiceProvider>,
}

#[derive(Default)]
struct VaultSyncState {
    active_voice_mutations: BTreeSet<VoiceProvider>,
    bundle_mutating: bool,
    write_revision: u64,
    knowledge: BundleKnowledge,
    cached_voice_status: BTreeMap<VoiceProvider, CredentialReadStatus>,
}

struct MutationGuard<'a> {
    sync_state: &'a (Mutex<VaultSyncState>, Condvar),
    targets: BTreeSet<VoiceProvider>,
}

impl Drop for MutationGuard<'_> {
    fn drop(&mut self) {
        let (lock, cvar) = self.sync_state;
        let mut state = lock.lock().unwrap();
        state.bundle_mutating = false;
        for provider in &self.targets {
            state.active_voice_mutations.remove(provider);
        }
        state.write_revision += 1;
        cvar.notify_all();
    }
}

#[derive(Clone)]
pub struct CredentialVault {
    backend: Arc<dyn KeychainBackend>,
    policy: KeychainStoragePolicy,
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
            let policy = KeychainStoragePolicy::detect_for_current_process();
            Self::with_backend_and_policy(
                Arc::new(SecurityFrameworkKeychain::new(policy)),
                policy,
                Self::DEFAULT_READ_TIMEOUT,
            )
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
            uses_memory_backend: false,
            mutation_queue_lock: Arc::new(Mutex::new(())),
            sync_state: Arc::new((Mutex::new(VaultSyncState::default()), Condvar::new())),
        }
    }

    pub fn uses_memory_backend(&self) -> bool {
        self.uses_memory_backend
    }

    pub fn cached_voice_status(&self, provider: VoiceProvider) -> Option<CredentialReadStatus> {
        self.sync_state
            .0
            .lock()
            .unwrap()
            .cached_voice_status
            .get(&provider)
            .cloned()
    }

    fn bundle_locator(&self) -> KeychainItemLocator {
        KeychainItemLocator::bundle(self.policy.primary_partition)
    }

    fn legacy_locators(provider: VoiceProvider) -> Vec<KeychainItemLocator> {
        if !provider.requires_api_key() {
            return Vec::new();
        }
        if provider == VoiceProvider::Gemini {
            vec![
                KeychainItemLocator::legacy_voice(VoiceProvider::Gemini),
                KeychainItemLocator::legacy_text_service(GEMINI_CREDENTIAL_ID),
            ]
        } else {
            vec![KeychainItemLocator::legacy_voice(provider)]
        }
    }

    fn first_existing_legacy_locator(
        &self,
        provider: VoiceProvider,
    ) -> Result<Option<KeychainItemLocator>, i32> {
        for locator in Self::legacy_locators(provider) {
            if self.backend.item_exists(&locator)? {
                return Ok(Some(locator));
            }
        }
        Ok(None)
    }

    fn cleanup_legacy_locators(
        &self,
        targets: &BTreeSet<VoiceProvider>,
    ) -> Result<(), CredentialMutationError> {
        for &provider in targets {
            for loc in Self::legacy_locators(provider) {
                match self.backend.item_exists(&loc) {
                    Ok(true) => self
                        .backend
                        .delete(&loc)
                        .map_err(Self::map_mutation_error)?,
                    Ok(false) => {}
                    Err(code) => return Err(Self::map_mutation_error(code)),
                }
            }
        }
        Ok(())
    }

    fn raw_read_off_queue(
        &self,
        locator: &KeychainItemLocator,
        timeout: Duration,
    ) -> Result<Result<KeychainRecord, i32>, ()> {
        let backend = Arc::clone(&self.backend);
        let locator = locator.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let res = backend.copy_matching(&locator);
            let _ = tx.send(res);
        });
        rx.recv_timeout(timeout).map_err(|_| ())
    }

    fn block_reason_to_read_status(reason: BundleBlockReason) -> CredentialReadStatus {
        match reason {
            BundleBlockReason::Denied(code) => Self::map_read_error(code),
            BundleBlockReason::TimedOut => CredentialReadStatus::TimedOut,
            BundleBlockReason::Corrupt => CredentialReadStatus::Denied(ERR_SEC_DECODE),
        }
    }

    fn block_reason_to_mutation_error(reason: BundleBlockReason) -> CredentialMutationError {
        match reason {
            BundleBlockReason::Denied(code) => Self::map_mutation_error(code),
            BundleBlockReason::TimedOut => CredentialMutationError::TimedOut,
            BundleBlockReason::Corrupt => CredentialMutationError::Failed(ERR_SEC_DECODE),
        }
    }

    fn mutation_error_to_block_reason(err: CredentialMutationError) -> BundleBlockReason {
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

    fn probe_raw_bundle(&self, locator: &KeychainItemLocator) -> BundleProbe {
        match self.raw_read_off_queue(locator, self.read_timeout) {
            Ok(Ok(record)) => match CredentialBundlePayload::parse(&record.value) {
                Ok(map) => BundleProbe::Loaded(map),
                Err(()) => BundleProbe::Blocked(BundleBlockReason::Corrupt),
            },
            Ok(Err(ERR_SEC_ITEM_NOT_FOUND)) => BundleProbe::Empty,
            Ok(Err(code)) => BundleProbe::Blocked(BundleBlockReason::Denied(code)),
            Err(()) => BundleProbe::Blocked(BundleBlockReason::TimedOut),
        }
    }

    fn wait_idle_or_uncommitted(&self) -> Result<BundleProbe, MutexGuard<'_, VaultSyncState>> {
        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        while state.bundle_mutating {
            state = cvar.wait(state).unwrap();
        }
        if let BundleKnowledge::UncommittedRecovery(ref map) = state.knowledge {
            return Ok(BundleProbe::Loaded(map.clone()));
        }
        Err(state)
    }

    fn read_or_recover_bundle(&self) -> BundleProbe {
        let rev_before = match self.wait_idle_or_uncommitted() {
            Ok(probe) => return probe,
            Err(state) => state.write_revision,
        };

        let probe = self.probe_raw_bundle(&self.bundle_locator());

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
            BundleProbe::Empty => BundleKnowledge::ConfirmedEmpty,
            BundleProbe::Blocked(reason) => BundleKnowledge::Blocked(*reason),
        };
        probe
    }

    fn promote_legacy_bundle_if_needed(&self) -> BundleProbe {
        let legacy_bundle = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
        match self.backend.item_exists(&legacy_bundle) {
            Ok(false) => return BundleProbe::Empty,
            Ok(true) => {}
            Err(code) => return BundleProbe::Blocked(BundleBlockReason::Denied(code)),
        }

        let legacy_map = match self.probe_raw_bundle(&legacy_bundle) {
            BundleProbe::Loaded(map) => map,
            other => return other,
        };

        if legacy_map.is_empty() {
            if let Err(code) = self.backend.delete(&legacy_bundle) {
                return BundleProbe::Blocked(BundleBlockReason::Denied(code));
            }
            return BundleProbe::Empty;
        }

        let updates: Vec<(VoiceProvider, Option<&str>)> = legacy_map
            .iter()
            .map(|(provider, secret)| (*provider, Some(secret.as_str())))
            .collect();

        if let Err(err) = self.apply_bundle_deltas_internal(&updates, true, false) {
            return BundleProbe::Blocked(Self::mutation_error_to_block_reason(err));
        }

        if let Err(code) = self.backend.delete(&legacy_bundle) {
            return BundleProbe::Blocked(BundleBlockReason::Denied(code));
        }

        let promoted = match &self.sync_state.0.lock().unwrap().knowledge {
            BundleKnowledge::Loaded(map) | BundleKnowledge::UncommittedRecovery(map) => map.clone(),
            _ => legacy_map,
        };
        BundleProbe::Loaded(promoted)
    }

    fn read_or_promote_bundle(&self) -> BundleProbe {
        match self.read_or_recover_bundle() {
            BundleProbe::Empty
                if self.policy.primary_partition == KeychainPartition::DataProtection =>
            {
                self.promote_legacy_bundle_if_needed()
            }
            other => other,
        }
    }

    fn migrate_single_legacy_slot(
        &self,
        provider: VoiceProvider,
    ) -> Result<Option<String>, CredentialReadStatus> {
        for locator in Self::legacy_locators(provider) {
            match self.backend.item_exists(&locator) {
                Ok(false) => continue,
                Err(code) => return Err(Self::map_read_error(code)),
                Ok(true) => {}
            }

            let raw = self.raw_read_off_queue(&locator, self.read_timeout);
            let record = match raw {
                Ok(Ok(rec)) => rec,
                Ok(Err(ERR_SEC_ITEM_NOT_FOUND)) => continue,
                Ok(Err(code)) => return Err(Self::map_read_error(code)),
                Err(()) => return Err(CredentialReadStatus::TimedOut),
            };

            let trimmed = record.value.trim().to_string();
            if trimmed.is_empty() {
                let _ = self.backend.delete(&locator);
                continue;
            }

            match self.apply_bundle_deltas_internal(&[(provider, Some(&trimmed))], true, false) {
                Ok(()) => {
                    for loc in Self::legacy_locators(provider) {
                        if let Ok(true) = self.backend.item_exists(&loc) {
                            let _ = self.backend.delete(&loc);
                        }
                    }
                    let effective = match &self.sync_state.0.lock().unwrap().knowledge {
                        BundleKnowledge::Loaded(map)
                        | BundleKnowledge::UncommittedRecovery(map) => {
                            map.get(&provider).cloned().unwrap_or(trimmed)
                        }
                        _ => trimmed,
                    };
                    return Ok(Some(effective));
                }
                Err(err) => {
                    return Err(Self::block_reason_to_read_status(
                        Self::mutation_error_to_block_reason(err),
                    ));
                }
            }
        }
        Ok(None)
    }

    fn build_refresh_result(
        &self,
        map: &BTreeMap<VoiceProvider, String>,
        failed_provider: Option<(VoiceProvider, CredentialReadStatus)>,
    ) -> BundleRefreshResult {
        let mut statuses = BTreeMap::new();
        let mut pending_legacy_migrations = BTreeSet::new();

        for provider in VoiceProvider::ALL {
            if !provider.requires_api_key() {
                continue;
            }
            if let Some((fp, ref err_status)) = failed_provider {
                if fp == provider {
                    statuses.insert(provider, err_status.clone());
                    continue;
                }
            }
            if let Some(secret) = map.get(&provider) {
                statuses.insert(provider, CredentialReadStatus::Loaded(secret.clone()));
            } else {
                match self.first_existing_legacy_locator(provider) {
                    Ok(Some(_)) => {
                        statuses.insert(provider, CredentialReadStatus::Missing);
                        pending_legacy_migrations.insert(provider);
                    }
                    Ok(None) => {
                        statuses.insert(provider, CredentialReadStatus::Missing);
                    }
                    Err(code) => {
                        statuses.insert(provider, Self::map_read_error(code));
                    }
                }
            }
        }

        let mut state = self.sync_state.0.lock().unwrap();
        for (provider, status) in &statuses {
            state.cached_voice_status.insert(*provider, status.clone());
        }

        BundleRefreshResult {
            statuses,
            pending_legacy_migrations,
        }
    }

    fn blocked_refresh_result(&self, reason: BundleBlockReason) -> BundleRefreshResult {
        let blocked_status = Self::block_reason_to_read_status(reason);
        let mut statuses = BTreeMap::new();
        let mut state = self.sync_state.0.lock().unwrap();
        for provider in VoiceProvider::ALL {
            if !provider.requires_api_key() {
                continue;
            }
            statuses.insert(provider, blocked_status.clone());
            state
                .cached_voice_status
                .insert(provider, blocked_status.clone());
        }
        BundleRefreshResult {
            statuses,
            pending_legacy_migrations: BTreeSet::new(),
        }
    }

    fn migrate_target_and_build_refresh(
        &self,
        target: VoiceProvider,
        mut base_map: BTreeMap<VoiceProvider, String>,
    ) -> BundleRefreshResult {
        let mut failed_provider = None;
        match self.first_existing_legacy_locator(target) {
            Ok(Some(_)) => match self.migrate_single_legacy_slot(target) {
                Ok(Some(val)) => {
                    base_map.insert(target, val);
                }
                Ok(None) => {}
                Err(err_status) => {
                    failed_provider = Some((target, err_status));
                }
            },
            Ok(None) => {}
            Err(code) => {
                failed_provider = Some((target, Self::map_read_error(code)));
            }
        }

        if let BundleKnowledge::Loaded(ref current)
        | BundleKnowledge::UncommittedRecovery(ref current) =
            self.sync_state.0.lock().unwrap().knowledge
        {
            base_map = current.clone();
        }

        self.build_refresh_result(&base_map, failed_provider)
    }

    pub fn refresh_voice_bundle(
        &self,
        preferred_legacy: Option<VoiceProvider>,
    ) -> BundleRefreshResult {
        match self.read_or_promote_bundle() {
            BundleProbe::Blocked(reason) => self.blocked_refresh_result(reason),
            BundleProbe::Loaded(map) if !map.is_empty() => self.build_refresh_result(&map, None),
            BundleProbe::Empty | BundleProbe::Loaded(_) => {
                let mut discovered = Vec::new();
                let mut probe_error = None;
                for provider in VoiceProvider::ALL {
                    if !provider.requires_api_key() {
                        continue;
                    }
                    match self.first_existing_legacy_locator(provider) {
                        Ok(Some(_)) => discovered.push(provider),
                        Ok(None) => {}
                        Err(code) => {
                            if probe_error.is_none() {
                                probe_error = Some((provider, Self::map_read_error(code)));
                            }
                        }
                    }
                }

                if discovered.is_empty() {
                    return self.build_refresh_result(&BTreeMap::new(), probe_error);
                }

                let target = preferred_legacy
                    .filter(|p| discovered.contains(p))
                    .unwrap_or(discovered[0]);

                self.migrate_target_and_build_refresh(target, BTreeMap::new())
            }
        }
    }

    pub fn retry_provider_read(&self, provider: VoiceProvider) -> BundleRefreshResult {
        if !provider.requires_api_key() {
            return BundleRefreshResult {
                statuses: BTreeMap::new(),
                pending_legacy_migrations: BTreeSet::new(),
            };
        }

        match self.read_or_promote_bundle() {
            BundleProbe::Blocked(reason) => self.blocked_refresh_result(reason),
            BundleProbe::Loaded(map) if map.contains_key(&provider) => {
                self.build_refresh_result(&map, None)
            }
            BundleProbe::Loaded(map) => self.migrate_target_and_build_refresh(provider, map),
            BundleProbe::Empty => {
                self.migrate_target_and_build_refresh(provider, BTreeMap::new())
            }
        }
    }

    pub fn read_voice_key(&self, provider: VoiceProvider) -> CredentialReadStatus {
        if !provider.requires_api_key() {
            return CredentialReadStatus::Missing;
        }
        {
            let (lock, cvar) = &*self.sync_state;
            let mut state = lock.lock().unwrap();
            while state.bundle_mutating || state.active_voice_mutations.contains(&provider) {
                state = cvar.wait(state).unwrap();
            }
        }

        let status = match self.read_or_promote_bundle() {
            BundleProbe::Blocked(reason) => Self::block_reason_to_read_status(reason),
            BundleProbe::Loaded(map) if map.contains_key(&provider) => {
                CredentialReadStatus::Loaded(map[&provider].clone())
            }
            BundleProbe::Empty | BundleProbe::Loaded(_) => {
                match self.first_existing_legacy_locator(provider) {
                    Ok(Some(_)) => match self.migrate_single_legacy_slot(provider) {
                        Ok(Some(val)) => CredentialReadStatus::Loaded(val),
                        Ok(None) => CredentialReadStatus::Missing,
                        Err(err_status) => err_status,
                    },
                    Ok(None) => CredentialReadStatus::Missing,
                    Err(code) => Self::map_read_error(code),
                }
            }
        };

        self.sync_state
            .0
            .lock()
            .unwrap()
            .cached_voice_status
            .insert(provider, status.clone());
        status
    }

    pub fn save_voice_key(
        &self,
        provider: VoiceProvider,
        key: &str,
    ) -> Result<(), CredentialMutationError> {
        self.apply_bundle_deltas_internal(&[(provider, Some(key))], false, false)
    }

    pub fn save_voice_keys_batch(
        &self,
        updates: &[(VoiceProvider, Option<&str>)],
    ) -> Result<(), CredentialMutationError> {
        self.apply_bundle_deltas_internal(updates, false, false)
    }

    pub fn delete_voice_key(&self, provider: VoiceProvider) -> Result<(), CredentialMutationError> {
        self.apply_bundle_deltas_internal(&[(provider, None)], false, true)
    }

    fn apply_bundle_deltas_internal(
        &self,
        updates: &[(VoiceProvider, Option<&str>)],
        skip_if_present_in_bundle: bool,
        cleanup_legacy_targets: bool,
    ) -> Result<(), CredentialMutationError> {
        let targets: BTreeSet<VoiceProvider> = updates
            .iter()
            .map(|(p, _)| *p)
            .filter(|p| p.requires_api_key())
            .collect();
        if targets.is_empty() {
            return Ok(());
        }

        {
            let mut state = self.sync_state.0.lock().unwrap();
            if targets
                .iter()
                .any(|p| state.active_voice_mutations.contains(p))
            {
                return Err(CredentialMutationError::InProgress);
            }
            for provider in &targets {
                state.active_voice_mutations.insert(*provider);
            }
            state.write_revision += 1;
        }

        let _guard = MutationGuard {
            sync_state: &self.sync_state,
            targets: targets.clone(),
        };
        let _queue_guard = self.mutation_queue_lock.lock().unwrap();

        let current_knowledge = {
            let mut state = self.sync_state.0.lock().unwrap();
            state.bundle_mutating = true;
            state.knowledge.clone()
        };

        let bundle_locator = self.bundle_locator();
        let source = match current_knowledge {
            BundleKnowledge::Loaded(map) => BaseBundleSource::Persisted(map),
            BundleKnowledge::UncommittedRecovery(map) => BaseBundleSource::UncommittedRecovery(map),
            BundleKnowledge::ConfirmedEmpty => BaseBundleSource::Empty,
            BundleKnowledge::Unknown | BundleKnowledge::Blocked(_) => {
                match self.probe_raw_bundle(&bundle_locator) {
                    BundleProbe::Loaded(map) => BaseBundleSource::Persisted(map),
                    BundleProbe::Empty => BaseBundleSource::Empty,
                    BundleProbe::Blocked(reason) => {
                        self.sync_state.0.lock().unwrap().knowledge =
                            BundleKnowledge::Blocked(reason);
                        return Err(Self::block_reason_to_mutation_error(reason));
                    }
                }
            }
        };
        let already_persisted = matches!(source, BaseBundleSource::Persisted(_));
        let had_existing = !matches!(source, BaseBundleSource::Empty);
        let base_map = match source {
            BaseBundleSource::Persisted(map) | BaseBundleSource::UncommittedRecovery(map) => map,
            BaseBundleSource::Empty => BTreeMap::new(),
        };

        let mut next_map = base_map.clone();
        for (provider, value_opt) in updates {
            if !provider.requires_api_key() {
                continue;
            }
            if skip_if_present_in_bundle && next_map.contains_key(provider) {
                continue;
            }
            match value_opt {
                Some(raw) => {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        next_map.remove(provider);
                    } else {
                        next_map.insert(*provider, trimmed.to_string());
                    }
                }
                None => {
                    next_map.remove(provider);
                }
            }
        }

        if already_persisted && next_map == base_map {
            self.sync_state.0.lock().unwrap().knowledge = BundleKnowledge::Loaded(base_map);
        } else if next_map.is_empty() {
            if had_existing {
                if let Err(code) = self.backend.delete(&bundle_locator) {
                    return Err(Self::map_mutation_error(code));
                }
            }
            self.sync_state.0.lock().unwrap().knowledge = BundleKnowledge::ConfirmedEmpty;
        } else {
            if let Err(code) = self.backend.delete(&bundle_locator) {
                return Err(Self::map_mutation_error(code));
            }

            let encoded = CredentialBundlePayload::encode(&next_map);
            if let Err(add_err) = self.backend.add(&bundle_locator, BUNDLE_LABEL, &encoded) {
                let mut state = self.sync_state.0.lock().unwrap();
                if had_existing && !base_map.is_empty() {
                    let base_encoded = CredentialBundlePayload::encode(&base_map);
                    if self
                        .backend
                        .add(&bundle_locator, BUNDLE_LABEL, &base_encoded)
                        .is_ok()
                    {
                        state.knowledge = BundleKnowledge::Loaded(base_map);
                    } else {
                        state.knowledge = BundleKnowledge::UncommittedRecovery(base_map);
                    }
                } else {
                    state.knowledge = BundleKnowledge::ConfirmedEmpty;
                }
                return Err(Self::map_mutation_error(add_err));
            }
            self.sync_state.0.lock().unwrap().knowledge = BundleKnowledge::Loaded(next_map.clone());
        }

        if cleanup_legacy_targets {
            self.cleanup_legacy_locators(&targets)?;
        }

        let mut state = self.sync_state.0.lock().unwrap();
        for provider in &targets {
            let status = match next_map.get(provider) {
                Some(secret) => CredentialReadStatus::Loaded(secret.clone()),
                None => CredentialReadStatus::Missing,
            };
            state.cached_voice_status.insert(*provider, status);
        }
        Ok(())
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
