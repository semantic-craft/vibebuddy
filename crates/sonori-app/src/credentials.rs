use crate::messages::{EventSender, RuntimeCommand, RuntimeEvent};
use sonori_contract::{CredentialReadStatus, ProviderConnectionState, VoiceProvider};
use sonori_macos_sys::{BundleRefreshResult, CredentialVault, InMemoryKeychainBackend};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(debug_assertions)]
pub(crate) fn collect_dev_env_provider_secrets(
    rt: &sonori_macos_sys::VerificationRuntime,
    env_map: &BTreeMap<String, String>,
) -> Option<BTreeMap<VoiceProvider, String>> {
    if !rt.allow_development_env_credentials {
        return None;
    }
    let mut seeded = BTreeMap::new();
    for (provider, vars) in [
        (VoiceProvider::Openai, &["OPENAI_API_KEY"][..]),
        (VoiceProvider::Gemini, &["GEMINI_API_KEY", "GOOGLE_API_KEY"][..]),
        (VoiceProvider::Qwen, &["DASHSCOPE_API_KEY", "QWEN_API_KEY"][..]),
        (VoiceProvider::Deepseek, &["DEEPSEEK_API_KEY"][..]),
        (VoiceProvider::Minimax, &["MINIMAX_API_KEY"][..]),
        (VoiceProvider::Doubao, &["VOLCENGINE_API_KEY", "DOUBAO_API_KEY"][..]),
    ] {
        if let Some(secret) = vars
            .iter()
            .find_map(|var| rt.resolve_environment_fallback(env_map, var))
        {
            seeded.insert(provider, secret);
        }
    }
    Some(seeded)
}

#[cfg(debug_assertions)]
fn try_init_dev_env_vault(is_isolated: bool) -> Option<(CredentialVault, BTreeMap<VoiceProvider, String>)> {
    if is_isolated {
        return None;
    }
    let rt = sonori_macos_sys::VerificationRuntime::detect_current_process();
    let env_map: BTreeMap<String, String> = std::env::vars().collect();
    let seeded = collect_dev_env_provider_secrets(&rt, &env_map)?;
    let vault = CredentialVault::with_memory_backend(
        InMemoryKeychainBackend::new(),
        Duration::from_millis(250),
    );
    for (&provider, secret) in &seeded {
        let _ = vault.save_voice_key(provider, secret);
    }
    Some((vault, seeded))
}

#[cfg(not(debug_assertions))]
fn try_init_dev_env_vault(_is_isolated: bool) -> Option<(CredentialVault, BTreeMap<VoiceProvider, String>)> {
    None
}

pub fn spawn_credential_worker(
    cred_shutdown: Arc<AtomicBool>,
    cred_rx: mpsc::Receiver<(u64, RuntimeCommand)>,
    cred_event_tx: impl Into<EventSender>,
    cred_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    cred_gens: Arc<Mutex<BTreeMap<VoiceProvider, (u64, u64)>>>,
    is_isolated: bool,
) -> std::io::Result<JoinHandle<()>> {
    let cred_event_tx = cred_event_tx.into();
    let (vault, env_managed) = if let Some((dev_vault, seeded)) = try_init_dev_env_vault(is_isolated) {
        for (provider, secret) in seeded {
            cred_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(provider, secret);
            let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                provider,
                state: ProviderConnectionState::Verified { env_managed: true },
                error: None,
            });
        }
        (dev_vault, true)
    } else if is_isolated {
        let mem = CredentialVault::with_memory_backend(
            InMemoryKeychainBackend::new(),
            Duration::from_millis(250),
        );
        (mem, false)
    } else {
        (CredentialVault::new_for_current_process(), false)
    };
    spawn_credential_worker_loop(CredentialWorkerConfig {
        cred_shutdown,
        cred_rx: CredRecv::Tagged(cred_rx),
        cred_event_tx,
        cred_cache,
        cred_gens: Some(cred_gens),
        vault,
        env_managed,
        initial_refresh: !is_isolated && !env_managed,
    })
}

pub(crate) type CredGenMap = Arc<Mutex<BTreeMap<VoiceProvider, (u64, u64)>>>;

struct CredentialWorkerConfig {
    cred_shutdown: Arc<AtomicBool>,
    cred_rx: CredRecv,
    cred_event_tx: EventSender,
    cred_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    cred_gens: Option<CredGenMap>,
    vault: CredentialVault,
    env_managed: bool,
    initial_refresh: bool,
}

enum CredRecv {
    Tagged(mpsc::Receiver<(u64, RuntimeCommand)>),
    Untyped(mpsc::Receiver<RuntimeCommand>),
}

impl CredRecv {
    fn recv(&self) -> Result<(u64, RuntimeCommand), mpsc::RecvError> {
        match self {
            Self::Tagged(rx) => rx.recv(),
            Self::Untyped(rx) => rx.recv().map(|c| (0, c)),
        }
    }
}

fn apply_read_status(
    cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    provider: VoiceProvider,
    env_managed: bool,
    status: CredentialReadStatus,
) -> (ProviderConnectionState, Option<String>) {
    match status {
        CredentialReadStatus::Loaded(secret) if !secret.trim().is_empty() => {
            cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(provider, secret);
            (ProviderConnectionState::Verified { env_managed }, None)
        }
        CredentialReadStatus::Loaded(_) | CredentialReadStatus::Missing => {
            cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&provider);
            (ProviderConnectionState::NotConnected, None)
        }
        CredentialReadStatus::Denied(code) => {
            cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&provider);
            (
                ProviderConnectionState::KeychainReadDenied,
                Some(format!(
                    "读取 {} 钥匙串密钥被拒绝 (OSStatus {code})",
                    provider.slug()
                )),
            )
        }
        CredentialReadStatus::TimedOut => {
            cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&provider);
            (
                ProviderConnectionState::KeychainTimedOut,
                Some(format!("读取 {} 钥匙串密钥超时", provider.slug())),
            )
        }
    }
}

fn mutation_failed_event(
    vault: &CredentialVault,
    cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    provider: VoiceProvider,
    op_label: &str,
    err: sonori_contract::CredentialMutationError,
    env_managed: bool,
) -> RuntimeEvent {
    let derived_status = match err {
        sonori_contract::CredentialMutationError::Denied(code) => {
            CredentialReadStatus::Denied(code)
        }
        sonori_contract::CredentialMutationError::TimedOut => CredentialReadStatus::TimedOut,
        sonori_contract::CredentialMutationError::Failed(_)
        | sonori_contract::CredentialMutationError::InProgress
        | sonori_contract::CredentialMutationError::Superseded => vault
            .cached_voice_status(provider)
            .unwrap_or(CredentialReadStatus::Missing),
    };
    let (st, read_err) = apply_read_status(cache, provider, env_managed, derived_status);
    let detail = read_err.map_or_else(
        || format!("{op_label} {} 密钥失败 ({err:?})", provider.slug()),
        |re| format!("{op_label} {} 密钥失败 ({err:?})；{re}", provider.slug()),
    );
    RuntimeEvent::CredentialStatusUpdated {
        provider,
        state: st,
        error: Some(detail),
    }
}

pub fn spawn_credential_worker_with_vault(
    cred_shutdown: Arc<AtomicBool>,
    cred_rx: mpsc::Receiver<RuntimeCommand>,
    cred_event_tx: impl Into<EventSender>,
    cred_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    vault: CredentialVault,
    env_managed: bool,
    initial_refresh: bool,
) -> std::io::Result<JoinHandle<()>> {
    spawn_credential_worker_loop(CredentialWorkerConfig {
        cred_shutdown,
        cred_rx: CredRecv::Untyped(cred_rx),
        cred_event_tx: cred_event_tx.into(),
        cred_cache,
        cred_gens: None,
        vault,
        env_managed,
        initial_refresh,
    })
}

fn mark_applied_and_check_latest(
    cred_gens: &Option<CredGenMap>,
    provider: VoiceProvider,
    gen: u64,
) -> bool {
    let Some(gens) = cred_gens else { return true };
    let mut map = gens.lock().unwrap_or_else(|e| e.into_inner());
    let entry = map.entry(provider).or_insert((0, 0));
    entry.1 = entry.1.max(gen);
    entry.0 == gen
}

fn snapshot_cred_gens(cred_gens: &Option<CredGenMap>) -> BTreeMap<VoiceProvider, (u64, u64)> {
    let Some(gens) = cred_gens else {
        return BTreeMap::new();
    };
    gens.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn cred_gen_changed(
    cred_gens: &Option<CredGenMap>,
    start: &BTreeMap<VoiceProvider, (u64, u64)>,
    provider: VoiceProvider,
) -> bool {
    let Some(gens) = cred_gens else {
        return false;
    };
    let map = gens.lock().unwrap_or_else(|e| e.into_inner());
    let current = map.get(&provider).copied().unwrap_or((0, 0));
    let initial = start.get(&provider).copied().unwrap_or((0, 0));
    current.0 != current.1 || current != initial
}

fn apply_bundle_refresh(
    cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    tx: &EventSender,
    gens: &Option<CredGenMap>,
    start_gens: &BTreeMap<VoiceProvider, (u64, u64)>,
    env_managed: bool,
    refresh: BundleRefreshResult,
) {
    for provider in VoiceProvider::ALL {
        if !provider.requires_api_key() || cred_gen_changed(gens, start_gens, provider) {
            continue;
        }
        let (state, error) = if refresh.pending_legacy_sonori_bundle {
            cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&provider);
            (
                ProviderConnectionState::KeychainReadDenied,
                Some("检测到旧版 Sonori 密钥包，请点击「一键迁入」并批准系统钥匙串提示".to_string()),
            )
        } else if refresh.pending_legacy_migrations.contains(&provider) {
            cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&provider);
            (
                ProviderConnectionState::KeychainReadDenied,
                Some(format!(
                    "检测到 {} 旧版钥匙串凭据，请点击“重新读取”迁移",
                    provider.slug()
                )),
            )
        } else {
            let status = refresh
                .statuses
                .get(&provider)
                .cloned()
                .unwrap_or(CredentialReadStatus::Missing);
            apply_read_status(cache, provider, env_managed, status)
        };
        let _ = tx.send(RuntimeEvent::CredentialStatusUpdated {
            provider,
            state,
            error,
        });
    }
}

fn spawn_credential_worker_loop(
    cfg: CredentialWorkerConfig,
) -> std::io::Result<JoinHandle<()>> {
    let CredentialWorkerConfig {
        cred_shutdown,
        cred_rx,
        cred_event_tx,
        cred_cache,
        cred_gens,
        vault,
        env_managed,
        initial_refresh,
    } = cfg;
    thread::Builder::new()
        .name("sonori-credential-worker".to_string())
        .spawn(move || {
            if initial_refresh {
                let start_gens = snapshot_cred_gens(&cred_gens);
                let refresh = vault.refresh_voice_bundle(None);
                apply_bundle_refresh(
                    &cred_cache,
                    &cred_event_tx,
                    &cred_gens,
                    &start_gens,
                    env_managed,
                    refresh,
                );
            }

            while !cred_shutdown.load(Ordering::SeqCst) {
                match cred_rx.recv() {
                    Ok((gen, RuntimeCommand::SaveProviderSecret { provider, secret })) => {
                        let save_res = vault.save_voice_key(provider, &secret);
                        if !mark_applied_and_check_latest(&cred_gens, provider, gen) {
                            continue;
                        }
                        match save_res {
                            Ok(()) => {
                                cred_cache
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .insert(provider, secret);
                                let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                                    provider,
                                    state: ProviderConnectionState::Verified { env_managed },
                                    error: None,
                                });
                            }
                            Err(err) => {
                                let _ = cred_event_tx.send(mutation_failed_event(
                                    &vault,
                                    &cred_cache,
                                    provider,
                                    "保存",
                                    err,
                                    env_managed,
                                ));
                            }
                        }
                    }
                    Ok((gen, RuntimeCommand::DeleteProviderSecret { provider })) => {
                        let del_res = vault.delete_voice_key(provider);
                        if !mark_applied_and_check_latest(&cred_gens, provider, gen) {
                            continue;
                        }
                        match del_res {
                            Ok(()) => {
                                cred_cache
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .remove(&provider);
                                let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                                    provider,
                                    state: ProviderConnectionState::NotConnected,
                                    error: None,
                                });
                            }
                            Err(err) => {
                                let _ = cred_event_tx.send(mutation_failed_event(
                                    &vault,
                                    &cred_cache,
                                    provider,
                                    "删除",
                                    err,
                                    env_managed,
                                ));
                            }
                        }
                    }
                    Ok((_, RuntimeCommand::RefreshCredentials)) => {
                        let start_gens = snapshot_cred_gens(&cred_gens);
                        let refresh = vault.refresh_voice_bundle(None);
                        apply_bundle_refresh(
                            &cred_cache,
                            &cred_event_tx,
                            &cred_gens,
                            &start_gens,
                            env_managed,
                            refresh,
                        );
                    }
                    Ok((_, RuntimeCommand::RetryProviderCredential { provider })) => {
                        let start_gens = snapshot_cred_gens(&cred_gens);
                        let refresh = vault.retry_provider_read(provider);
                        apply_bundle_refresh(
                            &cred_cache,
                            &cred_event_tx,
                            &cred_gens,
                            &start_gens,
                            env_managed,
                            refresh,
                        );
                    }
                    Ok((_, RuntimeCommand::Shutdown)) | Err(mpsc::RecvError) => break,
                    _ => {}
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_macos_sys::{
        KeychainBackend, KeychainItemLocator, KeychainRecord, BUNDLE_LABEL,
        ERR_SEC_DUPLICATE_ITEM, ERR_SEC_ITEM_NOT_FOUND,
    };

    struct SlowSaveBackend {
        values: Mutex<BTreeMap<KeychainItemLocator, String>>,
        saving: mpsc::Sender<()>,
        resume: Mutex<mpsc::Receiver<()>>,
    }

    impl KeychainBackend for SlowSaveBackend {
        fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
            self.values
                .lock()
                .unwrap()
                .get(locator)
                .cloned()
                .map(|value| KeychainRecord {
                    value,
                    label: Some(BUNDLE_LABEL.to_string()),
                })
                .ok_or(ERR_SEC_ITEM_NOT_FOUND)
        }

        fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32> {
            Ok(self.values.lock().unwrap().contains_key(locator))
        }

        fn add(
            &self,
            locator: &KeychainItemLocator,
            _label: &str,
            value: &str,
        ) -> Result<(), i32> {
            self.saving.send(()).unwrap();
            self.resume.lock().unwrap().recv_timeout(Duration::from_secs(2)).unwrap();
            let mut guard = self.values.lock().unwrap();
            if guard.contains_key(locator) {
                return Err(ERR_SEC_DUPLICATE_ITEM);
            }
            guard.insert(locator.clone(), value.to_string());
            Ok(())
        }

        fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32> {
            self.values.lock().unwrap().remove(locator);
            Ok(())
        }
    }

    #[test]
    fn rapid_save_then_delete_suppresses_stale_verified_event_via_cred_gens() {
        let (saving, started) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let backend = Arc::new(SlowSaveBackend {
            values: Mutex::new(BTreeMap::new()),
            saving,
            resume: Mutex::new(resume),
        });
        let vault = CredentialVault::with_backend(backend, Duration::from_millis(250));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (cred_tx, cred_rx) = mpsc::channel();
        let (raw_ev_tx, ev_rx) = mpsc::channel();
        let cache = Arc::new(Mutex::new(BTreeMap::new()));
        let cred_gens = Arc::new(Mutex::new(BTreeMap::new()));

        let worker = spawn_credential_worker_loop(CredentialWorkerConfig {
            cred_shutdown: Arc::clone(&shutdown),
            cred_rx: CredRecv::Tagged(cred_rx),
            cred_event_tx: EventSender::from(raw_ev_tx),
            cred_cache: Arc::clone(&cache),
            cred_gens: Some(Arc::clone(&cred_gens)),
            vault,
            env_managed: false,
            initial_refresh: false,
        })
        .unwrap();

        cred_gens.lock().unwrap().insert(VoiceProvider::Openai, (1, 0));
        cache.lock().unwrap().insert(VoiceProvider::Openai, "sk-1".to_string());
        cred_tx
            .send((1, RuntimeCommand::SaveProviderSecret { provider: VoiceProvider::Openai, secret: "sk-1".to_string() }))
            .unwrap();

        started.recv_timeout(Duration::from_secs(2)).unwrap();
        cred_gens.lock().unwrap().insert(VoiceProvider::Openai, (2, 0));
        cache.lock().unwrap().remove(&VoiceProvider::Openai);
        cred_tx
            .send((2, RuntimeCommand::DeleteProviderSecret { provider: VoiceProvider::Openai }))
            .unwrap();

        release.send(()).unwrap();
        cred_tx.send((0, RuntimeCommand::Shutdown)).unwrap();
        worker.join().unwrap();

        let events: Vec<_> = ev_rx.try_iter().collect();
        assert_eq!(events.len(), 1);
        match &events[0] {
            RuntimeEvent::CredentialStatusUpdated { provider, state, error } => {
                assert_eq!(*provider, VoiceProvider::Openai);
                assert_eq!(*state, ProviderConnectionState::NotConnected);
                assert!(error.is_none());
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(cache.lock().unwrap().get(&VoiceProvider::Openai).is_none());
    }

    #[test]
    fn pending_legacy_sonori_bundle_emits_migration_prompt_until_explicit_retry() {
        let backend = InMemoryKeychainBackend::new();
        let legacy_sonori =
            KeychainItemLocator::legacy_sonori_bundle(sonori_macos_sys::KeychainPartition::LegacyFile);
        backend.set_raw_record(
            &legacy_sonori,
            r#"{"version":1,"voice":{"openai":"sk-sonori-oa","gemini":"sk-sonori-gm"}}"#,
            Some("Sonori Credentials"),
        );
        let vault = CredentialVault::with_memory_backend(backend, Duration::from_millis(200))
            .with_interactive_read_timeout(Duration::from_millis(500));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (cred_tx, cred_rx) = mpsc::channel();
        let (raw_ev_tx, ev_rx) = mpsc::channel();
        let cache = Arc::new(Mutex::new(BTreeMap::new()));

        let worker = spawn_credential_worker_with_vault(
            Arc::clone(&shutdown),
            cred_rx,
            raw_ev_tx,
            Arc::clone(&cache),
            vault,
            false,
            true,
        )
        .unwrap();

        cred_tx
            .send(RuntimeCommand::RetryProviderCredential {
                provider: VoiceProvider::Openai,
            })
            .unwrap();
        cred_tx.send(RuntimeCommand::Shutdown).unwrap();
        worker.join().unwrap();

        let events: Vec<_> = ev_rx.try_iter().collect();
        let key_provider_count = VoiceProvider::ALL
            .iter()
            .filter(|p| p.requires_api_key())
            .count();
        assert_eq!(events.len(), key_provider_count * 2);

        for ev in &events[..key_provider_count] {
            match ev {
                RuntimeEvent::CredentialStatusUpdated { state, error, .. } => {
                    assert_eq!(*state, ProviderConnectionState::KeychainReadDenied);
                    assert_eq!(
                        error.as_deref(),
                        Some("检测到旧版 Sonori 密钥包，请点击「一键迁入」并批准系统钥匙串提示")
                    );
                }
                other => panic!("unexpected event: {other:?}"),
            }
        }

        let after_retry = cache.lock().unwrap();
        assert_eq!(
            after_retry.get(&VoiceProvider::Openai).map(String::as_str),
            Some("sk-sonori-oa")
        );
        assert_eq!(
            after_retry.get(&VoiceProvider::Gemini).map(String::as_str),
            Some("sk-sonori-gm")
        );
    }
}
