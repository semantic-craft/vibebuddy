use crate::audio_worker::{spawn_audio_worker, AudioWorkerCommand, PlaybackCancellation};
use crate::credentials::spawn_credential_worker;
use crate::editorial::{
    spawn_editorial_worker, EditorialCommand, VoiceDispatchTarget,
};
use crate::source_watchers::{
    is_platform_watcher_managed, spawn_source_watch_coordinator, SourceCoordinatorCommand,
    SourceCoordinatorState, SourceRootsOverride, SourceRunState, MANAGED_WATCHER_PLATFORMS,
};
use sonori_domain::is_platform_id_enabled;
use sonori_contract::{
    BulletinContent, ConversationKey, EditorialRequest, GenerationId, IngestEvent,
    JumpFailureReason, PlaybackTransition, SessionLocator, SpeakerIdentity, SummaryForm,
    SummaryProvider, VoiceProvider,
};
use sonori_ingest::HookEndpoint;
use sonori_macos_sys::{
    FocusPlan, IsolatedSessionFocusBackend, MacosSessionFocusBackend, PollInterest,
    SessionFocusBackend, WakePipe, WakeSender,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct EventSender {
    tx: mpsc::Sender<RuntimeEvent>,
    waker: Option<WakeSender>,
}

impl EventSender {
    pub fn new(tx: mpsc::Sender<RuntimeEvent>, waker: Option<WakeSender>) -> Self {
        Self { tx, waker }
    }

    pub fn send(&self, event: RuntimeEvent) -> Result<(), mpsc::SendError<RuntimeEvent>> {
        self.tx.send(event)?;
        if let Some(ref w) = self.waker {
            w.wake();
        }
        Ok(())
    }
}

impl From<mpsc::Sender<RuntimeEvent>> for EventSender {
    fn from(tx: mpsc::Sender<RuntimeEvent>) -> Self {
        Self::new(tx, None)
    }
}

#[derive(Debug, Clone)]
pub enum RuntimeCommand {
    SaveProviderSecret { provider: VoiceProvider, secret: String },
    DeleteProviderSecret { provider: VoiceProvider },
    RefreshCredentials,
    SetDecisionTriageEnabled(bool),
    SynthesizeAndPlay {
        report_id: String,
        speaker: SpeakerIdentity,
        provider: Option<VoiceProvider>,
        voice_id: String,
        instructions: Option<String>,
        text: String,
        task_context: Option<String>,
        persona_id: Option<String>,
        style_prompt: String,
        custom_delivery_cue: String,
        rate: f32,
        volume: f32,
        generation: GenerationId,
        summary_provider: SummaryProvider,
        summary_form: SummaryForm,
        prepared_status: bool,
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
        instructions: Option<String>,
        text: String,
        rate: f32,
        volume: f32,
    },
    SkipReport {
        report_id: String,
    },
    StopPlayback,
    Shutdown,
    CheckForUpdates,
    DownloadUpdate,
    InstallUpdateAndRelaunch,
    SetAutoCheckUpdates(bool),
    DismissUpdateError,
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    HookIngest(Vec<IngestEvent>),
    HookBindFailed { port: u16, error: String },
    CredentialStatusUpdated { provider: VoiceProvider, state: sonori_contract::ProviderConnectionState, error: Option<String> },
    ProviderAuditionFinished {
        provider: VoiceProvider,
        error: Option<sonori_contract::SpeechErrorCode>,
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
    SourceStatusUpdated { platform_id: String, epoch: u64, state: SourceRunState },
    SourceIngest { platform_id: String, epoch: u64, events: Vec<IngestEvent> },
    PlaybackTransition(PlaybackTransition),
    UpdateStateChanged(sonori_contract::UpdateSnapshotState),
    UpdateRelaunchReady,
    SettingsPersisted { error: Option<String> },
}

#[derive(Debug, Clone)]
pub struct AsyncResidentRuntimeConfig {
    pub is_isolated: bool,
    pub hook_port: Option<u16>,
    pub hook_token_file: Option<PathBuf>,
    pub data_directory: Option<PathBuf>,
    pub preview_mode: bool,
    pub source_preferences: sonori_contract::SourcePreferences,
    pub auto_check_updates: bool,
}

impl Default for AsyncResidentRuntimeConfig {
    fn default() -> Self {
        Self {
            is_isolated: false,
            hook_port: None,
            hook_token_file: None,
            data_directory: None,
            preview_mode: false,
            source_preferences: sonori_contract::SourcePreferences::default(),
            auto_check_updates: true,
        }
    }
}

pub struct AsyncResidentRuntime {
    shutdown: Arc<AtomicBool>,
    audio_cancel_epoch: Arc<AtomicU64>,
    cancelled_reports: Arc<Mutex<BTreeSet<String>>>,
    decision_triage_enabled: Arc<AtomicBool>,
    key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    cred_gens: Arc<Mutex<BTreeMap<VoiceProvider, (u64, u64)>>>,
    cred_tx: mpsc::Sender<(u64, RuntimeCommand)>,
    editorial_tx: mpsc::Sender<EditorialCommand>,
    audio_tx: mpsc::Sender<AudioWorkerCommand>,
    event_tx: EventSender,
    event_rx: mpsc::Receiver<RuntimeEvent>,
    event_wake_pipe: Option<WakePipe>,
    hook_waker: Option<WakeSender>,
    source_state: Arc<Mutex<SourceCoordinatorState>>,
    source_coord_tx: mpsc::Sender<SourceCoordinatorCommand>,
    source_coord_join: Option<JoinHandle<()>>,
    source_roots: SourceRootsOverride,
    bound_hook_port: Option<u16>,
    is_isolated: bool,
    data_directory: Option<PathBuf>,
    updater_tx: mpsc::Sender<crate::updater::UpdaterCommand>,
    workers: Vec<JoinHandle<()>>,
}

impl AsyncResidentRuntime {
    pub fn start(config: AsyncResidentRuntimeConfig) -> Self {
        Self::start_with_roots(config, SourceRootsOverride::default())
    }

    pub fn start_with_roots(
        config: AsyncResidentRuntimeConfig,
        roots_override: SourceRootsOverride,
    ) -> Self {
        let shutdown = Arc::new(AtomicBool::new(false));
        let audio_cancel_epoch = Arc::new(AtomicU64::new(0));
        let cancelled_reports = Arc::new(Mutex::new(BTreeSet::new()));
        let decision_triage_enabled = Arc::new(AtomicBool::new(false));
        let event_wake_pipe = WakePipe::new().ok();
        let (raw_event_tx, event_rx) = mpsc::channel::<RuntimeEvent>();
        let event_tx = EventSender::new(raw_event_tx, event_wake_pipe.as_ref().map(WakePipe::sender));
        let (cred_tx, cred_rx) = mpsc::channel::<(u64, RuntimeCommand)>();
        let (editorial_tx, editorial_rx) = mpsc::channel::<EditorialCommand>();
        let (audio_tx, audio_rx) = mpsc::channel::<AudioWorkerCommand>();
        let (source_coord_tx, source_coord_rx) = mpsc::channel::<SourceCoordinatorCommand>();
        let (updater_tx, updater_rx) = mpsc::channel::<crate::updater::UpdaterCommand>();
        let key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>> =
            Arc::new(Mutex::new(BTreeMap::new()));
        let cred_gens: Arc<Mutex<BTreeMap<VoiceProvider, (u64, u64)>>> =
            Arc::new(Mutex::new(BTreeMap::new()));
        let source_state = Arc::new(Mutex::new(SourceCoordinatorState {
            prefs: config.source_preferences.clone(),
            epochs: MANAGED_WATCHER_PLATFORMS.into_iter().map(|id| (id.to_string(), 1)).collect(),
        }));

        let mut workers = Vec::new();
        let mut bound_hook_port = None;
        let mut hook_waker = None;

        let target_port = config
            .hook_port
            .or(if !config.is_isolated { Some(9876) } else { None });
        if let Some(port) = target_port {
            match HookEndpoint::bind_loopback(port) {
                Ok(listener) => {
                    bound_hook_port = listener.local_addr().ok().map(|a| a.port());
                    let _ = listener.set_nonblocking(true);
                    let hook_shutdown = Arc::clone(&shutdown);
                    let hook_event_tx = event_tx.clone();
                    let hook_wake_pipe = WakePipe::new().ok();
                    hook_waker = hook_wake_pipe.as_ref().map(WakePipe::sender);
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
                    let hook_source_state = Arc::clone(&source_state);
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
                                context: sonori_ingest::HookDecodeContext {
                                    home_dir,
                                    ..Default::default()
                                },
                                preview_mode,
                                ..Default::default()
                            };
                            let mut known_ids = BTreeSet::new();

                            while !hook_shutdown.load(Ordering::SeqCst) {
                                loop {
                                    match listener.accept() {
                                        Ok((mut stream, _)) => {
                                            let _ = stream.set_nonblocking(false);
                                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                                            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                                            let now_secs = SystemTime::now()
                                                .duration_since(UNIX_EPOCH)
                                                .unwrap_or_default()
                                                .as_secs() as i64;
                                            endpoint.tokens = token_paths
                                                .iter()
                                                .filter_map(|path| fs::read_to_string(path).ok())
                                                .map(|raw| raw.trim().to_string())
                                                .filter(|token| !token.is_empty())
                                                .collect();
                                            let live_prefs = hook_source_state.lock().unwrap().prefs.clone();
                                            if let Ok((_, events)) = endpoint.handle_stream(
                                                &mut stream,
                                                &live_prefs,
                                                &mut known_ids,
                                                now_secs,
                                            ) {
                                                if !events.is_empty() {
                                                    let _ = hook_event_tx
                                                        .send(RuntimeEvent::HookIngest(events));
                                                }
                                            }
                                        }
                                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                                        Err(_) => break,
                                    }
                                }
                                if hook_shutdown.load(Ordering::SeqCst) {
                                    break;
                                }
                                if let Some(ref wp) = hook_wake_pipe {
                                    let interests = [
                                        PollInterest { fd: listener.as_raw_fd(), read: true, write: false },
                                        PollInterest { fd: wp.read_raw_fd(), read: true, write: false },
                                    ];
                                    match sonori_macos_sys::poll_fds(&interests, -1) {
                                        Ok(results) => {
                                            if results.len() > 1 && results[1].readable {
                                                wp.drain();
                                            }
                                        }
                                        Err(_) => thread::sleep(Duration::from_millis(25)),
                                    }
                                } else {
                                    thread::sleep(Duration::from_millis(25));
                                }
                            }
                        })
                    {
                        workers.push(handle);
                    }
                }
                Err(err) => {
                    let _ = event_tx.send(RuntimeEvent::HookBindFailed {
                        port,
                        error: err.to_string(),
                    });
                }
            }
        }

        if let Ok(cred_handle) = spawn_credential_worker(
            Arc::clone(&shutdown),
            cred_rx,
            event_tx.clone(),
            Arc::clone(&key_cache),
            Arc::clone(&cred_gens),
            config.is_isolated,
        ) {
            workers.push(cred_handle);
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
            Arc::clone(&decision_triage_enabled),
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

        let updater_handle = crate::updater::spawn_updater_worker(
            config.is_isolated,
            config.auto_check_updates,
            Arc::clone(&shutdown),
            updater_rx,
            event_tx.clone(),
        );
        workers.push(updater_handle);

        let source_coord_join = spawn_source_watch_coordinator(
            Arc::clone(&shutdown), config.is_isolated, roots_override.clone(),
            Arc::clone(&source_state), source_coord_rx, event_tx.clone(),
        )
        .map_err(|err| {
            let detail = format!("无法启动来源协调线程: {err}");
            for platform_id in MANAGED_WATCHER_PLATFORMS {
                if is_platform_watcher_managed(platform_id, config.is_isolated, &roots_override) {
                    let _ = event_tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: platform_id.to_string(), epoch: 1, state: SourceRunState::Failed { detail: detail.clone() } });
                }
            }
        })
        .ok();

        Self {
            shutdown,
            audio_cancel_epoch,
            cancelled_reports,
            decision_triage_enabled,
            key_cache,
            cred_gens,
            cred_tx,
            editorial_tx,
            audio_tx,
            event_tx,
            event_rx,
            event_wake_pipe,
            hook_waker,
            source_state,
            source_coord_tx,
            source_coord_join,
            source_roots: roots_override,
            bound_hook_port,
            is_isolated: config.is_isolated,
            data_directory: config.data_directory,
            updater_tx,
            workers,
        }
    }

    pub fn is_isolated(&self) -> bool {
        self.is_isolated
    }

    pub fn set_decision_triage_enabled(&self, enabled: bool) {
        self.decision_triage_enabled.store(enabled, Ordering::SeqCst);
    }

    pub fn is_decision_triage_enabled(&self) -> bool {
        self.decision_triage_enabled.load(Ordering::SeqCst)
    }

    pub fn data_directory(&self) -> Option<&Path> {
        self.data_directory.as_deref()
    }

    pub fn bound_hook_port(&self) -> Option<u16> {
        self.bound_hook_port
    }

    pub fn event_sender(&self) -> EventSender {
        self.event_tx.clone()
    }

    pub fn source_epoch(&self, platform_id: &str) -> u64 {
        self.source_state.lock().ok().and_then(|s| s.epochs.get(platform_id).copied()).unwrap_or(0)
    }

    pub fn manages_source(&self, platform_id: &str) -> bool {
        is_platform_watcher_managed(platform_id, self.is_isolated, &self.source_roots)
    }

    pub fn update_source_preferences(&self, prefs: sonori_contract::SourcePreferences) -> BTreeSet<String> {
        let mut transitioned = BTreeSet::new();
        if let Ok(mut s) = self.source_state.lock() {
            for platform_id in MANAGED_WATCHER_PLATFORMS {
                if is_platform_id_enabled(platform_id, &s.prefs) != is_platform_id_enabled(platform_id, &prefs) {
                    let entry = s.epochs.entry(platform_id.to_string()).or_insert(0);
                    *entry = entry.saturating_add(1);
                    transitioned.insert(platform_id.to_string());
                }
            }
            s.prefs = prefs;
        }
        let _ = self.source_coord_tx.send(SourceCoordinatorCommand::Reconcile);
        transitioned
    }

    fn next_cred_gen(&self, provider: VoiceProvider) -> u64 {
        let mut gens = self.cred_gens.lock().unwrap();
        let entry = gens.entry(provider).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(1);
        entry.0
    }

    fn rollback_cred_gen(&self, provider: VoiceProvider, expected: u64) {
        let mut gens = self.cred_gens.lock().unwrap();
        if let Some(entry) = gens.get_mut(&provider) {
            if entry.0 == expected {
                entry.0 = entry.1;
            }
        }
    }

    pub fn dispatch(&self, cmd: RuntimeCommand) {
        match cmd {
            RuntimeCommand::SaveProviderSecret { provider, ref secret } => {
                self.key_cache.lock().unwrap().insert(provider, secret.clone());
                let gen = self.next_cred_gen(provider);
                if self.cred_tx.send((gen, cmd)).is_err() {
                    self.rollback_cred_gen(provider, gen);
                }
            }
            RuntimeCommand::DeleteProviderSecret { provider } => {
                self.key_cache.lock().unwrap().remove(&provider);
                let gen = self.next_cred_gen(provider);
                if self.cred_tx.send((gen, cmd)).is_err() {
                    self.rollback_cred_gen(provider, gen);
                }
            }
            RuntimeCommand::RefreshCredentials => {
                let _ = self.cred_tx.send((0, cmd));
            }
            RuntimeCommand::SetDecisionTriageEnabled(enabled) => {
                self.set_decision_triage_enabled(enabled);
            }
            RuntimeCommand::SynthesizeAndPlay {
                report_id,
                speaker,
                provider,
                voice_id,
                instructions,
                text,
                task_context,
                persona_id,
                style_prompt,
                custom_delivery_cue,
                rate,
                volume,
                generation,
                summary_provider,
                summary_form,
                prepared_status,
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
                    persona_id,
                    style_prompt,
                    custom_delivery_cue,
                    generation,
                    refine_bulletin: false,
                    speak_audio: true,
                    prepared_status,
                };
                let _ = self.editorial_tx.send(EditorialCommand::Process {
                    request,
                    summary_provider,
                    summary_form,
                    voice_target: Some(VoiceDispatchTarget {
                        provider,
                        voice_id,
                        instructions,
                        rate,
                        volume,
                    }),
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
                instructions,
                text,
                rate,
                volume,
            } => {
                let cancel_epoch = self.audio_cancel_epoch.load(Ordering::SeqCst);
                let _ = self.audio_tx.send(AudioWorkerCommand::AuditionVoice {
                    speaker,
                    provider,
                    voice_id,
                    instructions,
                    text,
                    rate,
                    volume,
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
            RuntimeCommand::CheckForUpdates => {
                let _ = self.updater_tx.send(crate::updater::UpdaterCommand::CheckForUpdates);
            }
            RuntimeCommand::DownloadUpdate => {
                let _ = self.updater_tx.send(crate::updater::UpdaterCommand::DownloadUpdate);
            }
            RuntimeCommand::InstallUpdateAndRelaunch => {
                let _ = self.updater_tx.send(crate::updater::UpdaterCommand::InstallUpdateAndRelaunch);
            }
            RuntimeCommand::SetAutoCheckUpdates(enabled) => {
                let _ = self.updater_tx.send(crate::updater::UpdaterCommand::SetAutoCheckUpdates(enabled));
            }
            RuntimeCommand::DismissUpdateError => {
                let _ = self.updater_tx.send(crate::updater::UpdaterCommand::DismissUpdateError);
            }
            RuntimeCommand::Shutdown => {
                self.shutdown.store(true, Ordering::SeqCst);
                self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
                let _ = self.cred_tx.send((0, RuntimeCommand::Shutdown));
                let _ = self.editorial_tx.send(EditorialCommand::Shutdown);
                let _ = self.audio_tx.send(AudioWorkerCommand::Shutdown);
                let _ = self.source_coord_tx.send(SourceCoordinatorCommand::Shutdown);
                let _ = self.updater_tx.send(crate::updater::UpdaterCommand::Shutdown);
                if let Some(ref w) = self.hook_waker {
                    w.wake();
                }
            }
        }
    }

    pub fn event_wakeup_fd(&self) -> Option<RawFd> {
        self.event_wake_pipe.as_ref().map(WakePipe::read_raw_fd)
    }

    pub fn drain_events(&self) -> Vec<RuntimeEvent> {
        if let Some(ref pipe) = self.event_wake_pipe {
            pipe.drain();
        }
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            if let RuntimeEvent::CredentialStatusUpdated { provider, .. } = &ev {
                let settled = self.cred_gens.lock().unwrap().get(provider).is_none_or(|&(d, a)| d == a);
                if !settled {
                    continue;
                }
            }
            out.push(ev);
        }
        out
    }

    pub fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
        let _ = self.cred_tx.send((0, RuntimeCommand::Shutdown));
        let _ = self.editorial_tx.send(EditorialCommand::Shutdown);
        let _ = self.audio_tx.send(AudioWorkerCommand::Shutdown);
        let _ = self.source_coord_tx.send(SourceCoordinatorCommand::Shutdown);
        let _ = self.updater_tx.send(crate::updater::UpdaterCommand::Shutdown);
        if let Some(ref w) = self.hook_waker {
            w.wake();
        }
        if self.source_coord_join.take().is_some_and(|h| h.join().is_err()) {
            for platform_id in MANAGED_WATCHER_PLATFORMS {
                if self.manages_source(platform_id) {
                    let epoch = self.source_epoch(platform_id);
                    let state = SourceRunState::Failed { detail: "来源协调线程异常退出".to_string() };
                    let _ = self.event_tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: platform_id.to_string(), epoch, state });
                }
            }
        }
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
            preview_mode: true,
            ..Default::default()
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
            instructions: None,
            text: "异步运行时自检通过。".to_string(),
            task_context: None,
            persona_id: None,
            style_prompt: String::new(),
            custom_delivery_cue: String::new(),
            rate: 1.0,
            volume: 1.0,
            generation: GenerationId(1),
            summary_provider: SummaryProvider::Openai,
            summary_form: SummaryForm::Short,
            prepared_status: false,
        });
        let start = Instant::now();
        let mut saw_cred = false;
        let mut saw_finished = false;
        while start.elapsed() < Duration::from_millis(500) && (!saw_cred || !saw_finished) {
            for ev in rt.drain_events() {
                match ev {
                    RuntimeEvent::CredentialStatusUpdated { provider: VoiceProvider::Openai, state: sonori_contract::ProviderConnectionState::Verified { .. }, .. } => saw_cred = true,
                    RuntimeEvent::PlaybackTransition(PlaybackTransition::Finished { report_id, .. }) if report_id == "probe-r1" => saw_finished = true,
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


