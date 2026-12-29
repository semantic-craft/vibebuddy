use super::sync::{lock_or_recover, BaseBundleSource, BundleKnowledge, BundleProbe, MutationGuard};
use super::CredentialVault;
use crate::keychain::{
    CredentialBundlePayload, KeychainItemLocator, BUNDLE_LABEL, GEMINI_CREDENTIAL_ID,
};
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};

impl CredentialVault {
    pub(super) fn legacy_locators(provider: VoiceProvider) -> Vec<KeychainItemLocator> {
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

    pub(super) fn first_existing_legacy_locator(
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
