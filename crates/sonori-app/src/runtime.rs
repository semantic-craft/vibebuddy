use crate::cli::ALL_VOICE_PROVIDERS;
use crate::editorial::{
    spawn_editorial_worker, AudioWorkerCommand, EditorialCommand, VoiceDispatchTarget,
};
use sonori_audio::{
    base64_encode, build_provider_request, decode_audio_to_pcm24k_mono, parse_provider_response,
    wrap_pcm16_as_wav, ContinuousPcmQueue, ProviderSynthesisConfig, ProviderWireResponse,
};
use sonori_contract::{
    BulletinContent, ConversationKey, CredentialReadStatus, EditorialRequest, GenerationId,
    IngestEvent, JumpFailureReason, PlaybackTransition, SessionLocator, SpeakerIdentity,
    SummaryForm, SummaryProvider, VoiceProvider,
};
use sonori_ingest::HookEndpoint;
use sonori_macos_sys::{
    AvSpeechEngine, CredentialSlot, CredentialVault, FocusPlan, InMemoryKeychainBackend,
    IsolatedSessionFocusBackend, MacosAudioPlayer, MacosHttpClient, MacosSessionFocusBackend,
    SessionFocusBackend,
    SystemSpeechBackend, SystemVoiceParams,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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
    audio_interrupt: Arc<AtomicBool>,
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
        let audio_interrupt = Arc::new(AtomicBool::new(false));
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

        if let Ok(ed_handle) = spawn_editorial_worker(
            Arc::clone(&shutdown),
            editorial_rx,
            audio_tx.clone(),
            event_tx.clone(),
            Arc::clone(&key_cache),
            config.is_isolated,
        ) {
            workers.push(ed_handle);
        }

        let audio_shutdown = Arc::clone(&shutdown);
        let audio_interrupt_worker = Arc::clone(&audio_interrupt);
        let audio_event_tx = event_tx.clone();
        let audio_cache = Arc::clone(&key_cache);
        let audio_isolated = config.is_isolated;
        if let Ok(handle) = thread::Builder::new()
            .name("sonori-audio-worker".to_string())
            .spawn(move || {
                let mut pcm_queue = ContinuousPcmQueue::new(GenerationId(0));
                let mut av_engine = AvSpeechEngine::new();

                while !audio_shutdown.load(Ordering::SeqCst) {
                    match audio_rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(AudioWorkerCommand::PlayPrepared {
                            report_id,
                            speaker: _,
                            provider,
                            voice_id,
                            spoken_text,
                            rate,
                            volume,
                            generation,
                        }) => {
                            if audio_shutdown.load(Ordering::SeqCst) {
                                break;
                            }
                            audio_interrupt_worker.store(false, Ordering::SeqCst);
                            let interrupt_flag = Arc::clone(&audio_interrupt_worker);
                            let shutdown_flag = Arc::clone(&audio_shutdown);
                            let should_stop = move || {
                                shutdown_flag.load(Ordering::SeqCst)
                                    || interrupt_flag.load(Ordering::SeqCst)
                            };

                            pcm_queue.advance_generation(generation);
                            let _ = audio_event_tx.send(RuntimeEvent::PlaybackTransition(
                                PlaybackTransition::Started {
                                    report_id: report_id.clone(),
                                    generation,
                                },
                            ));

                            let api_key = provider
                                .and_then(|p| audio_cache.lock().unwrap().get(&p).cloned());
                            let synth_res = Self::execute_synthesis_job(
                                &mut pcm_queue,
                                &mut av_engine,
                                provider,
                                &voice_id,
                                &spoken_text,
                                rate,
                                volume,
                                generation,
                                api_key.as_deref(),
                                audio_isolated,
                                &should_stop,
                            );

                            match synth_res {
                                Ok(()) => {
                                    let _ = audio_event_tx.send(RuntimeEvent::PlaybackTransition(
                                        PlaybackTransition::Finished {
                                            report_id,
                                            generation,
                                        },
                                    ));
                                }
                                Err(reason) => {
                                    let _ = audio_event_tx.send(RuntimeEvent::PlaybackTransition(
                                        PlaybackTransition::Failed {
                                            report_id,
                                            generation,
                                            reason_code: reason,
                                        },
                                    ));
                                }
                            }
                        }
                        Ok(AudioWorkerCommand::AuditionVoice {
                            speaker: _,
                            provider,
                            voice_id,
                            text,
                        }) => {
                            if audio_shutdown.load(Ordering::SeqCst) {
                                break;
                            }
                            audio_interrupt_worker.store(false, Ordering::SeqCst);
                            let interrupt_flag = Arc::clone(&audio_interrupt_worker);
                            let shutdown_flag = Arc::clone(&audio_shutdown);
                            let should_stop = move || {
                                shutdown_flag.load(Ordering::SeqCst)
                                    || interrupt_flag.load(Ordering::SeqCst)
                            };

                            let gen = GenerationId(pcm_queue.current_generation.0.saturating_add(1));
                            pcm_queue.advance_generation(gen);
                            let api_key = provider
                                .and_then(|p| audio_cache.lock().unwrap().get(&p).cloned());
                            let _ = Self::execute_synthesis_job(
                                &mut pcm_queue,
                                &mut av_engine,
                                provider,
                                &voice_id,
                                &text,
                                1.0,
                                1.0,
                                gen,
                                api_key.as_deref(),
                                audio_isolated,
                                &should_stop,
                            );
                        }
                        Ok(AudioWorkerCommand::StopPlayback) => {
                            let next_gen =
                                GenerationId(pcm_queue.current_generation.0.saturating_add(1));
                            pcm_queue.advance_generation(next_gen);
                            av_engine.stop_immediately();
                        }
                        Ok(AudioWorkerCommand::Shutdown)
                        | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
            })
        {
            workers.push(handle);
        }

        Self {
            shutdown,
            audio_interrupt,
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



    #[allow(clippy::too_many_arguments)]
    fn execute_synthesis_job<F: Fn() -> bool>(
        pcm_queue: &mut ContinuousPcmQueue,
        av_engine: &mut AvSpeechEngine,
        provider: Option<VoiceProvider>,
        voice_id: &str,
        text: &str,
        rate: f32,
        volume: f32,
        generation: GenerationId,
        api_key: Option<&str>,
        is_isolated: bool,
        should_stop: &F,
    ) -> Result<(), String> {
        if let Some(prov) = provider {
            if !is_isolated && prov.requires_api_key() {
                if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
                    let cfg = ProviderSynthesisConfig {
                        provider: prov,
                        voice_id: voice_id.to_string(),
                        text: text.chars().take(180).collect(),
                        api_key: Some(key.to_string()),
                        target_language: "zh-CN".to_string(),
                        catalog_voice_language: Some("zh-CN".to_string()),
                        model: None,
                        instructions: None,
                        speed: rate.clamp(0.5, 2.0),
                        pitch_steps: 0,
                        volume_percent: (volume.clamp(0.0, 2.0) * 100.0).round() as u8,
                        qwen_endpoint: None,
                        request_id: Some(format!("gen-{}", generation.0)),
                        edge_now_unix_secs: None,
                        edge_clock_skew_secs: None,
                    };
                    if let Ok(spec) = build_provider_request(&cfg) {
                        if spec.transport_protocol == "https" {
                            let headers_vec: Vec<(String, String)> = spec
                                .headers
                                .iter()
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect();
                            let body_bytes = spec
                                .body_json
                                .as_ref()
                                .and_then(|j| serde_json::to_vec(j).ok())
                                .unwrap_or_default();
                            if let Ok((status, resp_headers, raw_body)) = MacosHttpClient::execute(
                                &spec.url,
                                &spec.method,
                                &headers_vec,
                                &body_bytes,
                                15.0,
                            ) {
                                let wire_resp = ProviderWireResponse {
                                    http_status: status,
                                    date_header: resp_headers.get("date").cloned(),
                                    body_text: String::from_utf8(raw_body.clone()).ok(),
                                    body_base64: Some(base64_encode(&raw_body)),
                                    ws_text_events: Vec::new(),
                                    ws_binary_frames_base64: Vec::new(),
                                };
                                if let Ok(audio_bytes) = parse_provider_response(prov, &wire_resp) {
                                    if let Ok(samples) =
                                        decode_audio_to_pcm24k_mono(prov, &audio_bytes)
                                    {
                                        let _ = pcm_queue.append_pcm_chunk(generation, &samples);
                                    }
                                    let playable = if audio_bytes.starts_with(b"RIFF")
                                        || audio_bytes.starts_with(b"ID3")
                                        || audio_bytes.starts_with(&[0xFF, 0xFB])
                                        || audio_bytes.starts_with(&[0xFF, 0xF3])
                                        || audio_bytes.starts_with(&[0xFF, 0xF2])
                                    {
                                        audio_bytes
                                    } else if let Ok(samples) =
                                        decode_audio_to_pcm24k_mono(prov, &audio_bytes)
                                    {
                                        wrap_pcm16_as_wav(&samples, 24_000)
                                    } else {
                                        audio_bytes
                                    };
                                    let _ = MacosAudioPlayer::play_audio_bytes_interruptible(
                                        &playable,
                                        volume,
                                        Duration::from_secs(20),
                                        should_stop,
                                    );
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }

        let vol_pct = (volume.clamp(0.0, 2.0) * 100.0).round() as u8;
        let sys_params = SystemVoiceParams::build(text, voice_id, rate, 0, vol_pct)?;
        let samples = av_engine.speak(&sys_params, generation)?;
        let _ = pcm_queue.append_pcm_chunk(generation, &samples);
        if !is_isolated {
            let _ = av_engine.speak_live(&sys_params);
        }
        Ok(())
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
                });
            }
            RuntimeCommand::RunEditorial {
                request,
                summary_provider,
                summary_form,
                voice_target,
            } => {
                let _ = self.editorial_tx.send(EditorialCommand::Process {
                    request,
                    summary_provider,
                    summary_form,
                    voice_target,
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
                let _ = self.audio_tx.send(AudioWorkerCommand::AuditionVoice {
                    speaker,
                    provider,
                    voice_id,
                    text,
                });
            }
            RuntimeCommand::StopPlayback => {
                self.audio_interrupt.store(true, Ordering::SeqCst);
                let _ = self.audio_tx.send(AudioWorkerCommand::StopPlayback);
            }
            RuntimeCommand::Shutdown => {
                self.shutdown.store(true, Ordering::SeqCst);
                self.audio_interrupt.store(true, Ordering::SeqCst);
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
        self.audio_interrupt.store(true, Ordering::SeqCst);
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


