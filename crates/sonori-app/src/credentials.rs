use crate::cli::ALL_VOICE_PROVIDERS;
use crate::runtime::{RuntimeCommand, RuntimeEvent};
use sonori_contract::{CredentialReadStatus, VoiceProvider};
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
    thread::Builder::new()
        .name("sonori-credential-worker".to_string())
        .spawn(move || {
            let (vault, env_managed) = if let Some((dev_vault, seeded)) = try_init_dev_env_vault(is_isolated) {
                for (provider, secret) in seeded {
                    cred_cache.lock().unwrap().insert(provider, secret);
                    let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                        provider,
                        connected: true,
                        env_managed: true,
                        error: None,
                    });
                }
                (dev_vault, true)
            } else if is_isolated {
                let mem = CredentialVault::with_memory_backend(InMemoryKeychainBackend::new(), Duration::from_millis(250));
                (mem, false)
            } else {
                (CredentialVault::new_for_current_process(), false)
            };

            let refresh_all = |vault: &CredentialVault,
                               cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
                               tx: &mpsc::Sender<RuntimeEvent>,
                               managed: bool| {
                for p in ALL_VOICE_PROVIDERS {
                    if !p.requires_api_key() { continue; }
                    if let CredentialReadStatus::Loaded(secret) = vault.read(&CredentialSlot::Voice(p)) {
                        if !secret.trim().is_empty() {
                            cache.lock().unwrap().insert(p, secret);
                            let _ = tx.send(RuntimeEvent::CredentialStatusUpdated {
                                provider: p,
                                connected: true,
                                env_managed: managed,
                                error: None,
                            });
                        }
                    }
                }
            };

            if !is_isolated && !env_managed {
                refresh_all(&vault, &cred_cache, &cred_event_tx, false);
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
                                    error: None,
                                });
                            }
                            Err(err) => {
                                let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                                    provider,
                                    connected: false,
                                    env_managed,
                                    error: Some(format!("{err:?}")),
                                });
                            }
                        }
                    }
                    Ok(RuntimeCommand::DeleteProviderSecret { provider }) => {
                        let _ = vault.delete_voice_key(provider);
                        cred_cache.lock().unwrap().remove(&provider);
                        let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                            provider,
                            connected: false,
                            env_managed: false,
                            error: None,
                        });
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
