use crate::runtime::{RuntimeCommand, RuntimeEvent};
use sonori_contract::{
    CredentialReadStatus, ProviderConnectionState, SpeechErrorCode, VoiceProvider,
};
use sonori_macos_sys::{CredentialSlot, CredentialVault, InMemoryKeychainBackend};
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
        (VoiceProvider::Grok, &["XAI_API_KEY", "GROK_API_KEY"][..]),
        (VoiceProvider::Gemini, &["GEMINI_API_KEY", "GOOGLE_API_KEY"][..]),
        (VoiceProvider::Qwen, &["DASHSCOPE_API_KEY", "QWEN_API_KEY"][..]),
        (VoiceProvider::Deepseek, &["DEEPSEEK_API_KEY"][..]),
        (VoiceProvider::Minimax, &["MINIMAX_API_KEY"][..]),
        (VoiceProvider::Doubao, &["VOLCENGINE_API_KEY", "DOUBAO_API_KEY"][..]),
        (VoiceProvider::Mimo, &["MIMO_API_KEY"][..]),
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
    cred_rx: mpsc::Receiver<RuntimeCommand>,
    cred_event_tx: mpsc::Sender<RuntimeEvent>,
    cred_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    is_isolated: bool,
) -> std::io::Result<JoinHandle<()>> {
    let (vault, env_managed) = if let Some((dev_vault, seeded)) = try_init_dev_env_vault(is_isolated) {
        for (provider, secret) in seeded {
            cred_cache.lock().unwrap().insert(provider, secret);
            let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                provider,
                connected: true,
                env_managed: true,
                state: None,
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
    spawn_credential_worker_with_vault(
        cred_shutdown,
        cred_rx,
        cred_event_tx,
        cred_cache,
        vault,
        env_managed,
        !is_isolated && !env_managed,
    )
}

fn read_status_event(
    vault: &CredentialVault,
    cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    provider: VoiceProvider,
    env_managed: bool,
) -> (bool, ProviderConnectionState, Option<String>) {
    match vault.read(&CredentialSlot::Voice(provider)) {
        CredentialReadStatus::Loaded(secret) if !secret.trim().is_empty() => {
            cache.lock().unwrap().insert(provider, secret);
            (
                true,
                ProviderConnectionState::Verified { env_managed },
                None,
            )
        }
        CredentialReadStatus::Loaded(_) | CredentialReadStatus::Missing => {
            cache.lock().unwrap().remove(&provider);
            (false, ProviderConnectionState::NotConnected, None)
        }
        CredentialReadStatus::Denied(code) => {
            cache.lock().unwrap().remove(&provider);
            (
                false,
                ProviderConnectionState::KeychainReadDenied,
                Some(format!(
                    "读取 {} 钥匙串密钥被拒绝 (OSStatus {code})",
                    provider.slug()
                )),
            )
        }
        CredentialReadStatus::TimedOut => {
            cache.lock().unwrap().remove(&provider);
            (
                false,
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
    let (connected, mut st, read_err) = read_status_event(vault, cache, provider, env_managed);
    if !connected && read_err.is_none() {
        st = ProviderConnectionState::TestFailed {
            reason: SpeechErrorCode::Credentials,
            env_managed,
        };
    }
    let detail = read_err.map_or_else(
        || format!("{op_label} {} 密钥失败 ({err:?})", provider.slug()),
        |re| format!("{op_label} {} 密钥失败 ({err:?})；{re}", provider.slug()),
    );
    RuntimeEvent::CredentialStatusUpdated {
        provider,
        connected,
        env_managed,
        state: Some(st),
        error: Some(detail),
    }
}

pub fn spawn_credential_worker_with_vault(
    cred_shutdown: Arc<AtomicBool>,
    cred_rx: mpsc::Receiver<RuntimeCommand>,
    cred_event_tx: mpsc::Sender<RuntimeEvent>,
    cred_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    vault: CredentialVault,
    env_managed: bool,
    initial_refresh: bool,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("sonori-credential-worker".to_string())
        .spawn(move || {
            let refresh_all = |vault: &CredentialVault,
                               cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
                               tx: &mpsc::Sender<RuntimeEvent>,
                               managed: bool| {
                for p in VoiceProvider::ALL {
                    if !p.requires_api_key() {
                        continue;
                    }
                    let (connected, st, error) = read_status_event(vault, cache, p, managed);
                    let _ = tx.send(RuntimeEvent::CredentialStatusUpdated {
                        provider: p,
                        connected,
                        env_managed: managed,
                        state: Some(st),
                        error,
                    });
                }
            };

            if initial_refresh {
                refresh_all(&vault, &cred_cache, &cred_event_tx, env_managed);
            }

            while !cred_shutdown.load(Ordering::SeqCst) {
                match cred_rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(RuntimeCommand::SaveProviderSecret { provider, secret }) => {
                        match vault.save_voice_key(provider, &secret) {
                            Ok(()) => {
                                cred_cache.lock().unwrap().insert(provider, secret);
                                let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                                    provider,
                                    connected: true,
                                    env_managed,
                                    state: None,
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
                    Ok(RuntimeCommand::DeleteProviderSecret { provider }) => {
                        match vault.delete_voice_key(provider) {
                            Ok(()) => {
                                cred_cache.lock().unwrap().remove(&provider);
                                let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                                    provider,
                                    connected: false,
                                    env_managed: false,
                                    state: Some(ProviderConnectionState::NotConnected),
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
                                    false,
                                ));
                            }
                        }
                    }
                    Ok(RuntimeCommand::RefreshCredentials) => {
                        refresh_all(&vault, &cred_cache, &cred_event_tx, env_managed);
                    }
                    Ok(RuntimeCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    _ => {}
                }
            }
        })
}
