mod dispatch;
mod hook_worker;

use crate::audio_worker::{
    spawn_audio_worker, AudioWorkerCommand, BoundedCancelledReports, PlaybackCancellation,
};
use crate::credentials::spawn_credential_worker;
use crate::editorial::{spawn_editorial_worker, EditorialCommand, VoiceDispatchTarget};
pub use crate::editorial::{AuditionVoicePayload, SynthesizeAndPlayPayload};
use crate::source_watchers::{
    is_platform_watcher_managed, spawn_source_watch_coordinator, SourceCoordinatorCommand,
    SourceCoordinatorState, SourceRootsOverride, SourceRunState, MANAGED_WATCHER_PLATFORMS,
};
use hook_worker::spawn_hook_worker;
use sonori_contract::{
    BulletinContent, ConversationKey, EditorialRequest, GenerationId, IngestEvent,
    JumpFailureReason, PlaybackTransition, SessionLocator, SpeakerIdentity, SummaryForm,
    SummaryProvider, VoiceProvider,
};
use sonori_domain::is_platform_id_enabled;
use sonori_ingest::HookEndpoint;
use sonori_macos_sys::{WakePipe, WakeSender};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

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
    RetryProviderCredential { provider: VoiceProvider },
    SetDecisionTriageEnabled(bool),
    SynthesizeAndPlay(Box<SynthesizeAndPlayPayload>),
    RunEditorial {
        request: Box<EditorialRequest>,
        summary_provider: SummaryProvider,
        summary_form: SummaryForm,
        voice_target: Option<VoiceDispatchTarget>,
    },
    FocusSession {
        conversation_key: ConversationKey,
        locator: Box<SessionLocator>,
    },
    AuditionVoice(Box<AuditionVoicePayload>),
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
pub struct MobileBroadcastSignal {
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub spoken_text: String,
    pub needs_attention: bool,
    pub audio_raw: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    HookIngest(Vec<IngestEvent>),
    HookBindFailed { port: u16, error: String },
    CredentialStatusUpdated {
        provider: VoiceProvider,
        state: sonori_contract::ProviderConnectionState,
        error: Option<String>,
    },
    ProviderAuditionFinished {
        provider: VoiceProvider,
        error: Option<sonori_contract::SpeechErrorCode>,
    },
    BulletinRefined {
        conversation_key: ConversationKey,
        report_id: String,
        generation: GenerationId,
        content: Box<BulletinContent>,
    },
    SessionFocusFinished {
        conversation_key: ConversationKey,
        failure: Option<JumpFailureReason>,
    },
    SourceStatusUpdated {
        platform_id: String,
        epoch: u64,
        state: SourceRunState,
    },
    SourceIngest {
        platform_id: String,
        epoch: u64,
        events: Vec<IngestEvent>,
    },
    PlaybackTransition(PlaybackTransition),
    MobileBroadcastReady(Box<MobileBroadcastSignal>),
    UpdateStateChanged(Box<sonori_contract::UpdateSnapshotState>),
    UpdateRelaunchReady,
    SettingsPersisted { error: Option<String> },
    SpeakerPathsProbed,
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
    pub(super) shutdown: Arc<AtomicBool>,
    pub(super) audio_cancel_epoch: Arc<AtomicU64>,
    pub(super) cancelled_reports: BoundedCancelledReports,
    pub(super) decision_triage_enabled: Arc<AtomicBool>,
    pub(super) key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    pub(super) cred_gens: Arc<Mutex<BTreeMap<VoiceProvider, (u64, u64)>>>,
    pub(super) cred_tx: mpsc::Sender<(u64, RuntimeCommand)>,
    pub(super) editorial_tx: mpsc::Sender<EditorialCommand>,
    pub(super) audio_tx: mpsc::Sender<AudioWorkerCommand>,
    pub(super) event_tx: EventSender,
    pub(super) event_rx: mpsc::Receiver<RuntimeEvent>,
    pub(super) event_wake_pipe: Option<WakePipe>,
    pub(super) hook_waker: Option<WakeSender>,
    pub(super) source_state: Arc<Mutex<SourceCoordinatorState>>,
    pub(super) source_coord_tx: mpsc::Sender<SourceCoordinatorCommand>,
    pub(super) source_coord_join: Option<JoinHandle<()>>,
    pub(super) source_roots: SourceRootsOverride,
    pub(super) bound_hook_port: Option<u16>,
    pub(super) is_isolated: bool,
    pub(super) data_directory: Option<PathBuf>,
    pub(super) updater_tx: mpsc::Sender<crate::updater::UpdaterCommand>,
    pub(super) workers: Vec<JoinHandle<()>>,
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
        let cancelled_reports = BoundedCancelledReports::default();
        let decision_triage_enabled = Arc::new(AtomicBool::new(false));
        let event_wake_pipe = WakePipe::new().ok();
        let (raw_event_tx, event_rx) = mpsc::channel::<RuntimeEvent>();
        let event_tx = EventSender::new(
            raw_event_tx,
            event_wake_pipe.as_ref().map(WakePipe::sender),
        );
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
            epochs: MANAGED_WATCHER_PLATFORMS
                .into_iter()
                .map(|id| (id.to_string(), 1))
                .collect(),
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
                    let (handle, waker) = spawn_hook_worker(
                        listener,
                        &config,
                        Arc::clone(&shutdown),
                        event_tx.clone(),
                        Arc::clone(&source_state),
                    );
                    hook_waker = waker;
                    if let Some(h) = handle {
                        workers.push(h);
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
            cancelled_reports: cancelled_reports.clone(),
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

        if let Ok(updater_handle) = crate::updater::spawn_updater_worker(
            config.is_isolated,
            config.auto_check_updates,
            Arc::clone(&shutdown),
            updater_rx,
            event_tx.clone(),
        ) {
            workers.push(updater_handle);
        }

        let source_coord_join = spawn_source_watch_coordinator(
            Arc::clone(&shutdown),
            config.is_isolated,
            roots_override.clone(),
            Arc::clone(&source_state),
            source_coord_rx,
            event_tx.clone(),
        )
        .map_err(|err| {
            let detail = format!("无法启动来源协调线程: {err}");
            for platform_id in MANAGED_WATCHER_PLATFORMS {
                if is_platform_watcher_managed(platform_id, config.is_isolated, &roots_override) {
                    let _ = event_tx.send(RuntimeEvent::SourceStatusUpdated {
                        platform_id: platform_id.to_string(),
                        epoch: 1,
                        state: SourceRunState::Failed {
                            detail: detail.clone(),
                        },
                    });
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
        self.source_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .epochs
            .get(platform_id)
            .copied()
            .unwrap_or(0)
    }

    pub fn manages_source(&self, platform_id: &str) -> bool {
        is_platform_watcher_managed(platform_id, self.is_isolated, &self.source_roots)
    }

    pub fn update_source_preferences(
        &self,
        prefs: sonori_contract::SourcePreferences,
    ) -> BTreeSet<String> {
        let mut transitioned = BTreeSet::new();
        {
            let mut s = self.source_state.lock().unwrap_or_else(|e| e.into_inner());
            for platform_id in MANAGED_WATCHER_PLATFORMS {
                if is_platform_id_enabled(platform_id, &s.prefs)
                    != is_platform_id_enabled(platform_id, &prefs)
                {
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

    pub fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
        let _ = self.cred_tx.send((0, RuntimeCommand::Shutdown));
        let _ = self.editorial_tx.send(EditorialCommand::Shutdown);
        let _ = self.audio_tx.send(AudioWorkerCommand::Shutdown);
        let _ = self.source_coord_tx.send(SourceCoordinatorCommand::Shutdown);
        let _ = self
            .updater_tx
            .send(crate::updater::UpdaterCommand::Shutdown);
        if let Some(ref w) = self.hook_waker {
            w.wake();
        }
        if self.source_coord_join.take().is_some_and(|h| h.join().is_err()) {
            for platform_id in MANAGED_WATCHER_PLATFORMS {
                if self.manages_source(platform_id) {
                    let epoch = self.source_epoch(platform_id);
                    let state = SourceRunState::Failed {
                        detail: "来源协调线程异常退出".to_string(),
                    };
                    let _ = self.event_tx.send(RuntimeEvent::SourceStatusUpdated {
                        platform_id: platform_id.to_string(),
                        epoch,
                        state,
                    });
                }
            }
        }
        let handles: Vec<_> = std::mem::take(&mut self.workers);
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
        rt.dispatch(RuntimeCommand::SynthesizeAndPlay(Box::new(
            SynthesizeAndPlayPayload {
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
            },
        )));
        let start = Instant::now();
        let mut saw_cred = false;
        let mut saw_finished = false;
        while start.elapsed() < Duration::from_millis(500) && (!saw_cred || !saw_finished) {
            for ev in rt.drain_events() {
                match ev {
                    RuntimeEvent::CredentialStatusUpdated {
                        provider: VoiceProvider::Openai,
                        state: sonori_contract::ProviderConnectionState::Verified { .. },
                        ..
                    } => saw_cred = true,
                    RuntimeEvent::PlaybackTransition(PlaybackTransition::Finished {
                        report_id,
                        ..
                    }) if report_id == "probe-r1" => saw_finished = true,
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
