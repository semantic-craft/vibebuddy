use crate::keychain::{
    KeychainItemLocator, KeychainPartition, ERR_SEC_ITEM_NOT_FOUND,
};
use sonori_contract::{CredentialReadStatus, VoiceProvider};
use std::collections::BTreeMap;

use super::sync::{lock_or_recover, BundleBlockReason, BundleKnowledge, BundleProbe};
use super::CredentialVault;

impl CredentialVault {
    fn promote_legacy_bundle_if_needed(&self, interactive: bool) -> BundleProbe {
        let legacy_bundle = KeychainItemLocator::bundle(KeychainPartition::LegacyFile);
        match self.backend.item_exists(&legacy_bundle) {
            Ok(false) => return BundleProbe::Empty,
            Ok(true) => {}
            Err(code) => return BundleProbe::Blocked(BundleBlockReason::Denied(code)),
        }

        let legacy_map = match self
            .probe_raw_bundle_with_timeout(&legacy_bundle, self.read_timeout_for(interactive))
        {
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

    fn persist_imported_legacy_bundle(
        &self,
        legacy_map: BTreeMap<VoiceProvider, String>,
    ) -> BundleProbe {
        let updates: Vec<(VoiceProvider, Option<&str>)> = legacy_map
            .iter()
            .map(|(provider, secret)| (*provider, Some(secret.as_str())))
            .collect();

        if let Err(err) = self.apply_bundle_deltas_internal(&updates, true, false) {
            return BundleProbe::Blocked(Self::mutation_error_to_block_reason(err));
        }

        let imported = match &lock_or_recover(&self.sync_state.0).knowledge {
            BundleKnowledge::Loaded(map) | BundleKnowledge::UncommittedRecovery(map) => map.clone(),
            _ => legacy_map,
        };
        BundleProbe::Loaded(imported)
    }

    pub(super) fn import_legacy_sonori_bundle_if_needed(&self, interactive: bool) -> BundleProbe {
        if self.policy.data_protection_entitled {
            let dp_legacy =
                KeychainItemLocator::legacy_sonori_bundle(KeychainPartition::DataProtection);
            match self.backend.item_exists(&dp_legacy) {
                Ok(true) => match self
                    .probe_raw_bundle_with_timeout(&dp_legacy, self.read_timeout_for(interactive))
                {
                    BundleProbe::Loaded(map) if !map.is_empty() => {
                        return self.persist_imported_legacy_bundle(map);
                    }
                    BundleProbe::Loaded(_) | BundleProbe::Empty => {}
                    other => return other,
                },
                Ok(false) => {}
                Err(code) => return BundleProbe::Blocked(BundleBlockReason::Denied(code)),
            }
        }

        let legacy_file = KeychainItemLocator::legacy_sonori_bundle(KeychainPartition::LegacyFile);
        match self.backend.item_exists(&legacy_file) {
            Ok(false) => BundleProbe::Empty,
            Err(code) => BundleProbe::Blocked(BundleBlockReason::Denied(code)),
            Ok(true) => {
                // LegacyFile reads trigger macOS SecurityAgent prompts; defer until explicit user action.
                if !interactive {
                    return BundleProbe::LegacySonoriPending;
                }
                match self.probe_raw_bundle_with_timeout(&legacy_file, self.interactive_read_timeout)
                {
                    BundleProbe::Loaded(map) if !map.is_empty() => {
                        self.persist_imported_legacy_bundle(map)
                    }
                    BundleProbe::Loaded(_) => {
                        if let Err(code) = self.backend.delete(&legacy_file) {
                            return BundleProbe::Blocked(BundleBlockReason::Denied(code));
                        }
                        BundleProbe::Empty
                    }
                    BundleProbe::Empty => BundleProbe::Empty,
                    other => other,
                }
            }
        }
    }

    pub(super) fn read_or_promote_bundle(&self, interactive: bool) -> BundleProbe {
        match self.read_or_recover_bundle(interactive) {
            BundleProbe::Empty => {
                if self.policy.primary_partition == KeychainPartition::DataProtection {
                    match self.promote_legacy_bundle_if_needed(interactive) {
                        BundleProbe::Empty => {
                            self.import_legacy_sonori_bundle_if_needed(interactive)
                        }
                        other => other,
                    }
                } else {
                    self.import_legacy_sonori_bundle_if_needed(interactive)
                }
            }
            other => other,
        }
    }

    pub(super) fn migrate_single_legacy_slot(
        &self,
        provider: VoiceProvider,
        interactive: bool,
    ) -> Result<Option<String>, CredentialReadStatus> {
        for locator in Self::legacy_locators(provider) {
            match self.backend.item_exists(&locator) {
                Ok(false) => continue,
                Err(code) => return Err(Self::map_read_error(code)),
                Ok(true) => {}
            }

            let raw = self.raw_read_off_queue(&locator, self.read_timeout_for(interactive));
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
}
