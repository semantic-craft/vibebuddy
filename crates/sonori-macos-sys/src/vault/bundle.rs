use crate::keychain::ERR_SEC_INTERACTION_NOT_ALLOWED;
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};

use super::sync::{lock_or_recover, wait_or_recover, BundleBlockReason, BundleKnowledge, BundleProbe};
use super::{BundleRefreshResult, CredentialVault};

impl CredentialVault {
    fn migrate_target_and_build_refresh(
        &self,
        target: VoiceProvider,
        mut base_map: BTreeMap<VoiceProvider, String>,
        interactive: bool,
    ) -> BundleRefreshResult {
        let mut failed_provider = None;
        match self.first_existing_legacy_locator(target) {
            Ok(Some(_)) => match self.migrate_single_legacy_slot(target, interactive) {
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
            lock_or_recover(&self.sync_state.0).knowledge
        {
            base_map = current.clone();
        }

        self.build_refresh_result(&base_map, failed_provider)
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
                #[cfg(test)]
                if let Some(waiting) = state.reader_waiting.take() {
                    let _ = waiting.send(());
                }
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
}
