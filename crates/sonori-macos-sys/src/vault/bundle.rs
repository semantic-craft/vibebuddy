use crate::keychain::{
    CredentialBundlePayload, KeychainItemLocator, BUNDLE_LABEL, ERR_SEC_INTERACTION_NOT_ALLOWED,
};
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};

use super::sync::{
    lock_or_recover, wait_or_recover, BaseBundleSource, BundleBlockReason, BundleKnowledge,
    BundleProbe, MutationGuard,
};
use super::{BundleRefreshResult, CredentialVault};

impl CredentialVault {
    pub(super) fn bundle_locator(&self) -> KeychainItemLocator {
        KeychainItemLocator::bundle(self.policy.primary_partition)
    }

    pub(super) fn build_refresh_result(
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

        let mut state = lock_or_recover(&self.sync_state.0);
        for (provider, status) in &statuses {
            state.cached_voice_status.insert(*provider, status.clone());
        }

        BundleRefreshResult {
            statuses,
            pending_legacy_migrations,
            pending_legacy_sonori_bundle: false,
        }
    }

    fn blocked_refresh_result(&self, reason: BundleBlockReason) -> BundleRefreshResult {
        let blocked_status = Self::block_reason_to_read_status(reason);
        let mut statuses = BTreeMap::new();
        let mut state = lock_or_recover(&self.sync_state.0);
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
            pending_legacy_sonori_bundle: false,
        }
    }

    fn legacy_sonori_pending_refresh_result(&self) -> BundleRefreshResult {
        let mut statuses = BTreeMap::new();
        let mut pending_legacy_migrations = BTreeSet::new();
        let mut state = lock_or_recover(&self.sync_state.0);
        for provider in VoiceProvider::ALL {
            if !provider.requires_api_key() {
                continue;
            }
            statuses.insert(provider, CredentialReadStatus::Missing);
            pending_legacy_migrations.insert(provider);
            state
                .cached_voice_status
                .insert(provider, CredentialReadStatus::Missing);
        }
        BundleRefreshResult {
            statuses,
            pending_legacy_migrations,
            pending_legacy_sonori_bundle: true,
        }
    }

    pub fn refresh_voice_bundle(
        &self,
        preferred_legacy: Option<VoiceProvider>,
    ) -> BundleRefreshResult {
        match self.read_or_promote_bundle(false) {
            BundleProbe::Blocked(reason) => self.blocked_refresh_result(reason),
            BundleProbe::LegacySonoriPending => self.legacy_sonori_pending_refresh_result(),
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

                self.migrate_target_and_build_refresh(target, BTreeMap::new(), false)
            }
        }
    }

    pub fn retry_provider_read(&self, provider: VoiceProvider) -> BundleRefreshResult {
        if !provider.requires_api_key() {
            return BundleRefreshResult {
                statuses: BTreeMap::new(),
                pending_legacy_migrations: BTreeSet::new(),
                pending_legacy_sonori_bundle: false,
            };
        }

        match self.read_or_promote_bundle(true) {
            BundleProbe::Blocked(reason) => self.blocked_refresh_result(reason),
            BundleProbe::LegacySonoriPending => self.legacy_sonori_pending_refresh_result(),
            BundleProbe::Loaded(map) if map.contains_key(&provider) => {
                self.build_refresh_result(&map, None)
            }
            BundleProbe::Loaded(map) => match self.import_legacy_sonori_bundle_if_needed(true) {
                BundleProbe::Blocked(reason) => self.blocked_refresh_result(reason),
                BundleProbe::LegacySonoriPending => self.legacy_sonori_pending_refresh_result(),
                BundleProbe::Loaded(merged) if merged.contains_key(&provider) => {
                    self.build_refresh_result(&merged, None)
                }
                BundleProbe::Loaded(merged) => {
                    self.migrate_target_and_build_refresh(provider, merged, true)
                }
                BundleProbe::Empty => self.migrate_target_and_build_refresh(provider, map, true),
            },
            BundleProbe::Empty => {
                self.migrate_target_and_build_refresh(provider, BTreeMap::new(), true)
            }
        }
    }

    pub fn read_voice_key(&self, provider: VoiceProvider) -> CredentialReadStatus {
        if !provider.requires_api_key() {
            return CredentialReadStatus::Missing;
        }
        {
            let (lock, cvar) = &*self.sync_state;
            let mut state = lock_or_recover(lock);
            while state.bundle_mutating || state.active_voice_mutations.contains(&provider) {
                state = wait_or_recover(cvar, state);
            }
        }

        let status = match self.read_or_promote_bundle(false) {
            BundleProbe::Blocked(reason) => Self::block_reason_to_read_status(reason),
            BundleProbe::LegacySonoriPending => {
                CredentialReadStatus::Denied(ERR_SEC_INTERACTION_NOT_ALLOWED)
            }
            BundleProbe::Loaded(map) if map.contains_key(&provider) => {
                CredentialReadStatus::Loaded(map[&provider].clone())
            }
            BundleProbe::Empty | BundleProbe::Loaded(_) => {
                match self.first_existing_legacy_locator(provider) {
                    Ok(Some(_)) => match self.migrate_single_legacy_slot(provider, false) {
                        Ok(Some(val)) => CredentialReadStatus::Loaded(val),
                        Ok(None) => CredentialReadStatus::Missing,
                        Err(err_status) => err_status,
                    },
                    Ok(None) => CredentialReadStatus::Missing,
                    Err(code) => Self::map_read_error(code),
                }
            }
        };

        lock_or_recover(&self.sync_state.0)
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

    pub(super) fn apply_bundle_deltas_internal(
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
            let mut state = lock_or_recover(&self.sync_state.0);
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
        let _queue_guard = lock_or_recover(&self.mutation_queue_lock);

        let current_knowledge = {
            let mut state = lock_or_recover(&self.sync_state.0);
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
                    BundleProbe::Empty | BundleProbe::LegacySonoriPending => {
                        BaseBundleSource::Empty
                    }
                    BundleProbe::Blocked(reason) => {
                        lock_or_recover(&self.sync_state.0).knowledge =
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
            lock_or_recover(&self.sync_state.0).knowledge = BundleKnowledge::Loaded(base_map);
        } else if next_map.is_empty() {
            if had_existing {
                if let Err(code) = self.backend.delete(&bundle_locator) {
                    return Err(Self::map_mutation_error(code));
                }
            }
            lock_or_recover(&self.sync_state.0).knowledge = BundleKnowledge::ConfirmedEmpty;
        } else {
            if let Err(code) = self.backend.delete(&bundle_locator) {
                return Err(Self::map_mutation_error(code));
            }

            let encoded = CredentialBundlePayload::encode(&next_map);
            if let Err(add_err) = self.backend.add(&bundle_locator, BUNDLE_LABEL, &encoded) {
                let mut state = lock_or_recover(&self.sync_state.0);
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
            lock_or_recover(&self.sync_state.0).knowledge =
                BundleKnowledge::Loaded(next_map.clone());
        }

        if cleanup_legacy_targets {
            self.cleanup_legacy_locators(&targets)?;
        }

        let mut state = lock_or_recover(&self.sync_state.0);
        for provider in &targets {
            let status = match next_map.get(provider) {
                Some(secret) => CredentialReadStatus::Loaded(secret.clone()),
                None => CredentialReadStatus::Missing,
            };
            state.cached_voice_status.insert(*provider, status);
        }
        Ok(())
    }
}
