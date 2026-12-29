//! Commands and events shared by the resident runtime and its workers.

use sonori_contract::{
    BulletinContent, ConversationKey, EditorialRequest, GenerationId, IngestEvent,
    JumpFailureReason, PlaybackTransition, SessionLocator, SpeakerIdentity, SummaryForm,
    SummaryProvider, VoiceProvider,
};
use sonori_macos_sys::WakeSender;
use std::sync::mpsc;

#[derive(Debug, Clone)]
pub struct VoiceDispatchTarget {
    pub provider: Option<VoiceProvider>,
    pub voice_id: String,
    pub instructions: Option<String>,
    pub rate: f32,
    pub volume: f32,
}

#[derive(Debug, Clone)]
pub struct SynthesizeAndPlayPayload {
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub provider: Option<VoiceProvider>,
    pub voice_id: String,
    pub instructions: Option<String>,
    pub text: String,
    pub task_context: Option<String>,
    pub persona_id: Option<String>,
    pub style_prompt: String,
    pub custom_delivery_cue: String,
    pub rate: f32,
    pub volume: f32,
    pub generation: GenerationId,
    pub summary_provider: SummaryProvider,
    pub summary_form: SummaryForm,
    pub prepared_status: bool,
}

#[derive(Debug, Clone)]
pub struct AuditionVoicePayload {
    pub speaker: SpeakerIdentity,
    pub provider: Option<VoiceProvider>,
    pub voice_id: String,
    pub instructions: Option<String>,
    pub text: String,
    pub rate: f32,
    pub volume: f32,
}

pub struct SynthesisJob<'a, F: Fn() -> bool> {
    pub provider: Option<VoiceProvider>,
    pub voice_id: &'a str,
    pub instructions: Option<&'a str>,
    pub text: &'a str,
    pub rate: f32,
    pub volume: f32,
    pub generation: GenerationId,
    pub api_key: Option<&'a str>,
    pub is_isolated: bool,
    pub should_stop: &'a F,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceRunState {
    Disabled,
    Starting,
    Ready,
    MissingSource { detail: String },
    Disconnected { detail: String },
    Failed { detail: String },
}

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
    SaveProviderSecret {
        provider: VoiceProvider,
        secret: String,
    },
    DeleteProviderSecret {
        provider: VoiceProvider,
    },
    RefreshCredentials,
    RetryProviderCredential {
        provider: VoiceProvider,
    },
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
    HookBindFailed {
        port: u16,
        error: String,
    },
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
    SettingsPersisted {
        error: Option<String>,
    },
    SpeakerPathsProbed,
}
