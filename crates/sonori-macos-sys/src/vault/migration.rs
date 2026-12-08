use crate::keychain::{
    KeychainItemLocator, KeychainPartition, ERR_SEC_ITEM_NOT_FOUND, GEMINI_CREDENTIAL_ID,
};
use sonori_contract::{CredentialMutationError, CredentialReadStatus, VoiceProvider};
use std::collections::{BTreeMap, BTreeSet};

use super::sync::{lock_or_recover, BundleBlockReason, BundleKnowledge, BundleProbe};
use super::{BundleRefreshResult, CredentialVault};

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

    pub(super) fn cleanup_legacy_locators(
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

        let promoted = match &lock_or_recover(&self.sync_state.0).knowledge {
            BundleKnowledge::Loaded(map) | BundleKnowledge::UncommittedRecovery(map) => map.clone(),
            _ => legacy_map,
        };
        BundleProbe::Loaded(promoted)
    }

    fn import_legacy_sonori_bundle_if_needed(&self) -> BundleProbe {
        let mut candidates = Vec::with_capacity(2);
        if self.policy.data_protection_entitled {
            candidates.push(KeychainItemLocator::legacy_sonori_bundle(
                KeychainPartition::DataProtection,
            ));
        }
        candidates.push(KeychainItemLocator::legacy_sonori_bundle(
            KeychainPartition::LegacyFile,
        ));

        for legacy_bundle in candidates {
            match self.backend.item_exists(&legacy_bundle) {
                Ok(false) => continue,
                Ok(true) => {}
                Err(code) => return BundleProbe::Blocked(BundleBlockReason::Denied(code)),
            }

            let legacy_map = match self.probe_raw_bundle(&legacy_bundle) {
                BundleProbe::Loaded(map) => map,
                BundleProbe::Empty => continue,
                other => return other,
            };

            if legacy_map.is_empty() {
                continue;
            }

            let updates: Vec<(VoiceProvider, Option<&str>)> = legacy_map
                .iter()
                .map(|(provider, secret)| (*provider, Some(secret.as_str())))
                .collect();

            if let Err(err) = self.apply_bundle_deltas_internal(&updates, true, false) {
                return BundleProbe::Blocked(Self::mutation_error_to_block_reason(err));
            }

            let imported = match &lock_or_recover(&self.sync_state.0).knowledge {
                BundleKnowledge::Loaded(map) | BundleKnowledge::UncommittedRecovery(map) => {
                    map.clone()
                }
                _ => legacy_map,
            };
            return BundleProbe::Loaded(imported);
        }

        BundleProbe::Empty
    }

    pub(super) fn read_or_promote_bundle(&self) -> BundleProbe {
        match self.read_or_recover_bundle() {
            BundleProbe::Empty => {
                if self.policy.primary_partition == KeychainPartition::DataProtection {
                    match self.promote_legacy_bundle_if_needed() {
                        BundleProbe::Empty => self.import_legacy_sonori_bundle_if_needed(),
                        other => other,
                    }
                } else {
                    self.import_legacy_sonori_bundle_if_needed()
                }
            }
            other => other,
        }
    }

    pub(super) fn migrate_single_legacy_slot(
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
                    let effective = match &lock_or_recover(&self.sync_state.0).knowledge {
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

    pub(super) fn migrate_target_and_build_refresh(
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
            lock_or_recover(&self.sync_state.0).knowledge
        {
            base_map = current.clone();
        }

        self.build_refresh_result(&base_map, failed_provider)
    }
}
