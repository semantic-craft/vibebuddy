use crate::audio_worker::{spawn_audio_worker, AudioWorkerCommand, PlaybackCancellation};
use crate::cli::ALL_VOICE_PROVIDERS;
use crate::editorial::{
    spawn_editorial_worker, EditorialCommand, VoiceDispatchTarget,
};
use sonori_contract::{
    BulletinContent, ConversationKey, CredentialReadStatus, EditorialRequest, GenerationId,
    IngestEvent, JumpFailureReason, PlaybackTransition, SessionLocator, SpeakerIdentity,
    SummaryForm, SummaryProvider, VoiceProvider,
};
use sonori_ingest::HookEndpoint;
use sonori_macos_sys::{
    CredentialSlot, CredentialVault, FocusPlan, InMemoryKeychainBackend,
    IsolatedSessionFocusBackend, MacosSessionFocusBackend, SessionFocusBackend,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub enum RuntimeCommand {
    SaveProviderSecret {
        provider: VoiceProvider,
        secret: String,
    },
    DeleteProviderSecret {
        provider: VoiceProvider,
    },
    RefreshCredentials,
    SynthesizeAndPlay {
        report_id: String,
        speaker: SpeakerIdentity,
        provider: Option<VoiceProvider>,
        voice_id: String,
        text: String,
        task_context: Option<String>,
        rate: f32,
        volume: f32,
        generation: GenerationId,
        summary_provider: SummaryProvider,
        summary_form: SummaryForm,
    },
    RunEditorial {
        request: EditorialRequest,
        summary_provider: SummaryProvider,
        summary_form: SummaryForm,
        voice_target: Option<VoiceDispatchTarget>,
    },
    FocusSession {
        conversation_key: ConversationKey,
        locator: SessionLocator,
    },
    AuditionVoice {
        speaker: SpeakerIdentity,
        provider: Option<VoiceProvider>,
        voice_id: String,
        text: String,
    },
    SkipReport {
        report_id: String,
    },
    StopPlayback,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    HookIngest(Vec<IngestEvent>),
    CredentialStatusUpdated {
        provider: VoiceProvider,
        connected: bool,
        error: Option<String>,
    },
    BulletinRefined {
        conversation_key: ConversationKey,
        report_id: String,
        generation: GenerationId,
        content: BulletinContent,
    },
    SessionFocusFinished {
        conversation_key: ConversationKey,
        failure: Option<JumpFailureReason>,
    },
    PlaybackTransition(PlaybackTransition),
}

pub struct AsyncResidentRuntimeConfig {
    pub is_isolated: bool,
    pub hook_port: Option<u16>,
    pub hook_token_file: Option<PathBuf>,
    pub data_directory: Option<PathBuf>,
    pub preview_mode: bool,
    pub source_preferences: sonori_contract::SourcePreferences,
}

pub struct AsyncResidentRuntime {
    shutdown: Arc<AtomicBool>,
    audio_cancel_epoch: Arc<AtomicU64>,
    cancelled_reports: Arc<Mutex<BTreeSet<String>>>,
    cred_tx: mpsc::Sender<RuntimeCommand>,
    editorial_tx: mpsc::Sender<EditorialCommand>,
    audio_tx: mpsc::Sender<AudioWorkerCommand>,
    event_tx: mpsc::Sender<RuntimeEvent>,
    event_rx: mpsc::Receiver<RuntimeEvent>,
    source_prefs: Arc<Mutex<sonori_contract::SourcePreferences>>,
    bound_hook_port: Option<u16>,
    is_isolated: bool,
    data_directory: Option<PathBuf>,
    workers: Vec<JoinHandle<()>>,
}

impl AsyncResidentRuntime {
    pub fn start(config: AsyncResidentRuntimeConfig) -> Self {
        let shutdown = Arc::new(AtomicBool::new(false));
        let audio_cancel_epoch = Arc::new(AtomicU64::new(0));
        let cancelled_reports = Arc::new(Mutex::new(BTreeSet::new()));
        let (event_tx, event_rx) = mpsc::channel::<RuntimeEvent>();
        let (cred_tx, cred_rx) = mpsc::channel::<RuntimeCommand>();
        let (editorial_tx, editorial_rx) = mpsc::channel::<EditorialCommand>();
        let (audio_tx, audio_rx) = mpsc::channel::<AudioWorkerCommand>();
        let key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>> =
            Arc::new(Mutex::new(BTreeMap::new()));
        let source_prefs = Arc::new(Mutex::new(config.source_preferences.clone()));

        let mut workers = Vec::new();
        let mut bound_hook_port = None;

        let target_port = config
            .hook_port
            .or(if !config.is_isolated { Some(9876) } else { None });
        if let Some(port) = target_port {
            if let Ok(listener) = HookEndpoint::bind_loopback(port) {
                bound_hook_port = listener.local_addr().ok().map(|a| a.port());
                let _ = listener.set_nonblocking(true);
                let hook_shutdown = Arc::clone(&shutdown);
                let hook_event_tx = event_tx.clone();
                let mut token_paths = Vec::new();
                if let Some(explicit) = &config.hook_token_file {
                    token_paths.push(explicit.clone());
                }
                if let Some(d) = &config.data_directory {
                    token_paths.push(d.join("hook-token"));
                    token_paths.push(d.join("Library/Application Support/Sonori/hook-token"));
                } else if !config.is_isolated {
                    if let Some(h) = std::env::var_os("HOME") {
                        token_paths.push(
                            PathBuf::from(h)
                                .join("Library/Application Support/Sonori/hook-token"),
                        );
                    }
                }
                let preview_mode = config.preview_mode;
                let hook_prefs = Arc::clone(&source_prefs);
                let hook_is_isolated = config.is_isolated;
                let hook_data_dir = config.data_directory.clone();
                if let Ok(handle) = thread::Builder::new()
                    .name("sonori-hook-worker".to_string())
                    .spawn(move || {
                        let home_dir = if hook_is_isolated {
                            hook_data_dir
                                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
                                .unwrap_or_else(|| PathBuf::from("/Users/test"))
                        } else {
                            std::env::var_os("HOME")
                                .map(PathBuf::from)
                                .or_else(|| hook_data_dir)
                                .unwrap_or_else(|| PathBuf::from("/Users/test"))
                        };
                        let mut endpoint = HookEndpoint {
                            tokens: vec!["sonori-local-token".to_string()],
                            context: sonori_ingest::HookDecodeContext {
                                home_dir,
                                ..Default::default()
                            },
                            preview_mode,
                            ..Default::default()
                        };
                        let mut known_ids = BTreeSet::new();

                        while !hook_shutdown.load(Ordering::SeqCst) {
                            match listener.accept() {
                                Ok((mut stream, _)) => {
                                    let _ = stream.set_nonblocking(false);
                                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                                    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                                    let now_secs = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .unwrap_or_default()
                                        .as_secs() as i64;
                                    for tp in &token_paths {
                                        if let Ok(raw) = fs::read_to_string(tp) {
                                            let t = raw.trim().to_string();
                                            if !t.is_empty() && !endpoint.tokens.contains(&t) {
                                                endpoint.tokens.insert(0, t);
                                            }
                                        }
                                    }
                                    let live_prefs = hook_prefs.lock().unwrap().clone();
                                    if let Ok((_, events)) = endpoint.handle_stream(
                                        &mut stream,
                                        &live_prefs,
                                        &mut known_ids,
                                        now_secs,
                                    ) {
                                        if !events.is_empty() {
                                            let _ =
                                                hook_event_tx.send(RuntimeEvent::HookIngest(events));
                                        }
                                    }
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    thread::sleep(Duration::from_millis(25));
                                }
                                Err(_) => {
                                    thread::sleep(Duration::from_millis(25));
                                }
                            }
                        }
                    })
                {
                    workers.push(handle);
                }
            }
        }

        let cred_shutdown = Arc::clone(&shutdown);
        let cred_event_tx = event_tx.clone();
        let cred_cache = Arc::clone(&key_cache);
        let is_isolated = config.is_isolated;
        if let Ok(handle) = thread::Builder::new()
            .name("sonori-credential-worker".to_string())
            .spawn(move || {
                let vault = if is_isolated {
                    CredentialVault::with_memory_backend(
                        InMemoryKeychainBackend::new(),
                        Duration::from_millis(250),
                    )
                } else {
                    CredentialVault::new_for_current_process()
                };

                let refresh_all = |vault: &CredentialVault,
                                   cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
                                   tx: &mpsc::Sender<RuntimeEvent>| {
                    for p in ALL_VOICE_PROVIDERS {
                        if !p.requires_api_key() {
                            continue;
                        }
                        if let CredentialReadStatus::Loaded(secret) =
                            vault.read(&CredentialSlot::Voice(p))
                        {
                            if !secret.trim().is_empty() {
                                cache.lock().unwrap().insert(p, secret);
                                let _ = tx.send(RuntimeEvent::CredentialStatusUpdated {
                                    provider: p,
                                    connected: true,
                                    error: None,
                                });
                            }
                        }
                    }
                };

                if !is_isolated {
                    refresh_all(&vault, &cred_cache, &cred_event_tx);
                }

                while !cred_shutdown.load(Ordering::SeqCst) {
                    match cred_rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(RuntimeCommand::SaveProviderSecret { provider, secret }) => {
                            match vault.save_voice_key(provider, &secret) {
                                Ok(()) => {
                                    cred_cache.lock().unwrap().insert(provider, secret);
                                    let _ = cred_event_tx.send(
                                        RuntimeEvent::CredentialStatusUpdated {
                                            provider,
                                            connected: true,
                                            error: None,
                                        },
                                    );
                                }
                                Err(err) => {
                                    let _ = cred_event_tx.send(
                                        RuntimeEvent::CredentialStatusUpdated {
                                            provider,
                                            connected: false,
                                            error: Some(format!("{err:?}")),
                                        },
                                    );
                                }
                            }
                        }
                        Ok(RuntimeCommand::DeleteProviderSecret { provider }) => {
                            let _ = vault.delete_voice_key(provider);
                            cred_cache.lock().unwrap().remove(&provider);
                            let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                                provider,
                                connected: false,
                                error: None,
                            });
                        }
                        Ok(RuntimeCommand::RefreshCredentials) => {
                            refresh_all(&vault, &cred_cache, &cred_event_tx);
                        }
                        Ok(RuntimeCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break;
                        }
                        _ => {}
                    }
                }
            })
        {
            workers.push(handle);
        }

        let cancel = PlaybackCancellation {
            shutdown: Arc::clone(&shutdown),
            audio_cancel_epoch: Arc::clone(&audio_cancel_epoch),
            cancelled_reports: Arc::clone(&cancelled_reports),
        };

        if let Ok(ed_handle) = spawn_editorial_worker(
            cancel.clone(),
            editorial_rx,
            audio_tx.clone(),
            event_tx.clone(),
            Arc::clone(&key_cache),
            config.is_isolated,
        ) {
            workers.push(ed_handle);
        }

        if let Ok(handle) = spawn_audio_worker(
            cancel,
            audio_rx,
            event_tx.clone(),
            Arc::clone(&key_cache),
            config.is_isolated,
        ) {
            workers.push(handle);
        }

        Self {
            shutdown,
            audio_cancel_epoch,
            cancelled_reports,
            cred_tx,
            editorial_tx,
            audio_tx,
            event_tx,
            event_rx,
            source_prefs,
            bound_hook_port,
            is_isolated: config.is_isolated,
            data_directory: config.data_directory,
            workers,
        }
    }

    pub fn is_isolated(&self) -> bool {
        self.is_isolated
    }

    pub fn data_directory(&self) -> Option<&Path> {
        self.data_directory.as_deref()
    }

    pub fn bound_hook_port(&self) -> Option<u16> {
        self.bound_hook_port
    }

    pub fn update_source_preferences(&self, prefs: sonori_contract::SourcePreferences) {
        if let Ok(mut guard) = self.source_prefs.lock() {
            *guard = prefs;
        }
    }

    pub fn dispatch(&self, cmd: RuntimeCommand) {
        match cmd {
            RuntimeCommand::SaveProviderSecret { .. }
            | RuntimeCommand::DeleteProviderSecret { .. }
            | RuntimeCommand::RefreshCredentials => {
                let _ = self.cred_tx.send(cmd);
            }
            RuntimeCommand::SynthesizeAndPlay {
                report_id,
                speaker,
                provider,
                voice_id,
                text,
                task_context,
                rate,
                volume,
                generation,
                summary_provider,
                summary_form,
            } => {
                if let Ok(mut guard) = self.cancelled_reports.lock() {
                    guard.remove(&report_id);
                }
                let cancel_epoch = self.audio_cancel_epoch.load(Ordering::SeqCst);
                let request = EditorialRequest {
                    conversation_key: ConversationKey::new(speaker.source.clone(), speaker.session_id.clone()),
                    report_id,
                    speaker,
                    raw_text: text,
                    task_context,
                    style_preset: sonori_contract::BulletinStylePreset::Wire,
                    style_prompt: String::new(),
                    generation,
                    refine_bulletin: false,
                    speak_audio: true,
                };
                let _ = self.editorial_tx.send(EditorialCommand::Process {
                    request,
                    summary_provider,
                    summary_form,
                    voice_target: Some(VoiceDispatchTarget { provider, voice_id, rate, volume }),
                    cancel_epoch,
                });
            }
            RuntimeCommand::RunEditorial {
                request,
                summary_provider,
                summary_form,
                voice_target,
            } => {
                if let Ok(mut guard) = self.cancelled_reports.lock() {
                    guard.remove(&request.report_id);
                }
                let cancel_epoch = self.audio_cancel_epoch.load(Ordering::SeqCst);
                let _ = self.editorial_tx.send(EditorialCommand::Process {
                    request,
                    summary_provider,
                    summary_form,
                    voice_target,
                    cancel_epoch,
                });
            }
            RuntimeCommand::FocusSession {
                conversation_key,
                locator,
            } => {
                let tx = self.event_tx.clone();
                let isolated = self.is_isolated;
                let _ = thread::Builder::new()
                    .name("sonori-focus-task".to_string())
                    .spawn(move || {
                        let plan = FocusPlan::resolve(&locator);
                        let failure = if isolated {
                            let mut backend = IsolatedSessionFocusBackend::default();
                            backend.execute(&plan)
                        } else {
                            let mut backend = MacosSessionFocusBackend;
                            backend.execute(&plan)
                        };
                        let _ = tx.send(RuntimeEvent::SessionFocusFinished {
                            conversation_key,
                            failure,
                        });
                    });
            }
            RuntimeCommand::AuditionVoice {
                speaker,
                provider,
                voice_id,
                text,
            } => {
                let cancel_epoch = self.audio_cancel_epoch.load(Ordering::SeqCst);
                let _ = self.audio_tx.send(AudioWorkerCommand::AuditionVoice {
                    speaker,
                    provider,
                    voice_id,
                    text,
                    cancel_epoch,
                });
            }
            RuntimeCommand::SkipReport { report_id } => {
                if let Ok(mut guard) = self.cancelled_reports.lock() {
                    guard.insert(report_id);
                }
            }
            RuntimeCommand::StopPlayback => {
                self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
                let _ = self.audio_tx.send(AudioWorkerCommand::StopPlayback);
            }
            RuntimeCommand::Shutdown => {
                self.shutdown.store(true, Ordering::SeqCst);
                self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
                let _ = self.cred_tx.send(RuntimeCommand::Shutdown);
                let _ = self.editorial_tx.send(EditorialCommand::Shutdown);
                let _ = self.audio_tx.send(AudioWorkerCommand::Shutdown);
            }
        }
    }

    pub fn drain_events(&self) -> Vec<RuntimeEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
        let _ = self.cred_tx.send(RuntimeCommand::Shutdown);
        let _ = self.editorial_tx.send(EditorialCommand::Shutdown);
        let _ = self.audio_tx.send(AudioWorkerCommand::Shutdown);
        let handles: Vec<_> = self.workers.drain(..).collect();
        if handles.is_empty() {
            return;
        }
        let (done_tx, done_rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("sonori-runtime-join".to_string())
            .spawn(move || {
                for handle in handles {
                    let _ = handle.join();
                }
                let _ = done_tx.send(());
            });
        let _ = done_rx.recv_timeout(Duration::from_millis(300));
    }

    pub fn verify_non_blocking_probe() -> bool {
        let mut rt = Self::start(AsyncResidentRuntimeConfig {
            is_isolated: true,
            hook_port: None,
            hook_token_file: None,
            data_directory: None,
            preview_mode: true,
            source_preferences: sonori_contract::SourcePreferences::default(),
        });
        rt.dispatch(RuntimeCommand::SaveProviderSecret {
            provider: VoiceProvider::Openai,
            secret: "sk-smoke-probe".to_string(),
        });
        rt.dispatch(RuntimeCommand::SynthesizeAndPlay {
            report_id: "probe-r1".to_string(),
            speaker: SpeakerIdentity::platform_speaker("codex"),
            provider: None,
            voice_id: "zh-CN-XiaoxiaoNeural".to_string(),
            text: "异步运行时自检通过。".to_string(),
            task_context: None,
            rate: 1.0,
            volume: 1.0,
            generation: GenerationId(1),
            summary_provider: SummaryProvider::Gemini,
            summary_form: SummaryForm::Short,
        });
        let start = Instant::now();
        let mut saw_cred = false;
        let mut saw_finished = false;
        while start.elapsed() < Duration::from_millis(500) && (!saw_cred || !saw_finished) {
            for ev in rt.drain_events() {
                match ev {
                    RuntimeEvent::CredentialStatusUpdated {
                        provider: VoiceProvider::Openai,
                        connected: true,
                        ..
                    } => {
                        saw_cred = true;
                    }
                    RuntimeEvent::PlaybackTransition(PlaybackTransition::Finished {
                        report_id,
                        ..
                    }) if report_id == "probe-r1" => {
                        saw_finished = true;
                    }
                    _ => {}
                }
            }
            if !saw_cred || !saw_finished {
                thread::sleep(Duration::from_millis(5));
            }
        }
        rt.shutdown();
        saw_cred && saw_finished
    }
}

impl Drop for AsyncResidentRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}


