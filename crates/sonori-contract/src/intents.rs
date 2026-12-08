use crate::bulletin::{
    BroadcastMode, BulletinCapacity, BulletinContent, BulletinSurface, ConversationKey,
    CornerAnchor, EditorialRequest, JumpFailureReason, SessionLocator,
};
use crate::platforms::{PlatformLink, SpeakerIdentity, VoiceResolution};
use crate::providers::{PrefixMode, ProviderAction, SummaryForm, SummaryProvider, VoiceProvider};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GenerationId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportPlaybackState {
    Queued,
    Playing,
    Played,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transition", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlaybackTransition {
    Started {
        report_id: String,
        generation: GenerationId,
    },
    Finished {
        report_id: String,
        generation: GenerationId,
    },
    Failed {
        report_id: String,
        generation: GenerationId,
        reason_code: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetentionLimits {
    pub sessions: usize,
    pub reports_per_session: usize,
    pub max_age_secs: i64,
}

impl RetentionLimits {
    pub const LIVE: Self = Self {
        sessions: 15,
        reports_per_session: 2,
        max_age_secs: 30 * 86_400,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureNoticeReason {
    SummaryOrTranslation,
    LanguageOrVoice,
    TooLong,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackPhase {
    Idle,
    Preparing {
        report_id: String,
        generation: GenerationId,
    },
    Speaking {
        report_id: String,
        generation: GenerationId,
    },
    Paused {
        pending_count: usize,
    },
    Failed {
        report_id: String,
        reason_code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestEvent {
    pub report_id: String,
    pub agent: SpeakerIdentity,
    pub is_opening: bool,
    pub body_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<SessionLocator>,
    pub occurred_at_secs: i64,
    pub received_at_secs: i64,
    pub source_time_unknown: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prepared_status: bool,
}

impl IngestEvent {
    pub fn canonical_report_id(source: &str, scope: &str, session: &str, native_id: &str) -> String {
        format!(
            "{}:{}{}:{}{}:{}{}:{}",
            source.len(),
            source,
            scope.len(),
            scope,
            session.len(),
            session,
            native_id.len(),
            native_id
        )
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum QuietMode {
    #[default]
    Off,
    Manual,
    Timed {
        until_secs: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "intent", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UserIntent {
    SetPlatformEnabled { platform_id: String, enabled: bool },
    SetPaused { paused: bool },
    TogglePause,
    SkipPlayback,
    ToggleQuiet { enabled: bool },
    PinSpeaker { speaker: SpeakerIdentity, pinned: bool },
    SetSpeakerVoice { speaker: SpeakerIdentity, voice_id: String },
    FollowPlatformVoice { speaker: SpeakerIdentity },
    SetSpeakerRate {
        speaker: SpeakerIdentity,
        rate_milli: u16,
    },
    SetSpeakerVolume {
        speaker: SpeakerIdentity,
        volume_milli: u16,
    },
    SetSpeakerMuted {
        speaker: SpeakerIdentity,
        muted: bool,
    },
    SetCustomDeliveryCue { speaker: SpeakerIdentity, cue: String },
    SelectReadingShape { speaker: SpeakerIdentity, shape: SummaryForm },
    RetryReport { report_id: String },
    OpenWindow { window: ShellWindowId },
    CloseWindow { window: ShellWindowId },
    SelectSettingsTab { tab: SettingsTabId },
    SetLaunchAtLogin { enabled: bool },
    SetShowTopCapsule { enabled: bool },
    SetShowMenuBar { show: bool },
    SetAutomaticSpeech { enabled: bool },
    SetQuietHours {
        enabled: bool,
        start_hour: u8,
        end_hour: u8,
    },
    SetAnnouncesTurnFinish { enabled: bool },
    SetPrefixMode {
        mode: PrefixMode,
        custom_prefix: String,
    },
    PreviewAnnouncementSample,
    PreviewSpeaker {
        speaker: SpeakerIdentity,
    },
    TriggerVoiceProviderAction {
        provider: VoiceProvider,
        action: ProviderAction,
    },
    SelectSummaryProvider {
        provider: SummaryProvider,
    },
    SelectSummaryForm {
        form: SummaryForm,
    },
    SetGlobalPersona {
        persona_id: Option<String>,
    },
    SetSpeakerPersona {
        speaker: SpeakerIdentity,
        persona_id: Option<String>,
    },
    PreviewPersona {
        persona_id: String,
    },
    InstallPlatformHook {
        platform_id: String,
    },
    UninstallPlatformHook {
        platform_id: String,
    },
    CompleteOnboarding,
    DeferOnboarding,
    SetBroadcastMode { mode: BroadcastMode },
    SetBulletinSurface { surface: BulletinSurface },
    SetBulletinCapacity { capacity: BulletinCapacity },
    SetBulletinAnchor { anchor: CornerAnchor },
    SetBulletinStyle { prompt: String },
    SetDecisionTriageEnabled { enabled: bool },
    ActivateBulletinSlip { conversation_key: ConversationKey },
    DismissBulletinSlip { conversation_key: ConversationKey },
    ClearVisitedBulletins,
    ClearAllBulletins,
    SetBulletinOverflowExpanded { expanded: bool },
    SetNotchTrayExpanded { expanded: bool },
    SetAutoCheckUpdates { enabled: bool },
    CheckForUpdates,
    DownloadUpdate,
    InstallUpdateAndRelaunch,
    DismissUpdateError,
    SendTestMobileBroadcast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[repr(i64)]
pub enum ActivationPolicy {
    Regular = 0,
    Accessory = 1,
}

impl ActivationPolicy {
    pub fn compute(show_menu_bar: bool, has_visible_shell_windows: bool) -> Self {
        if !show_menu_bar || has_visible_shell_windows {
            Self::Regular
        } else {
            Self::Accessory
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShellWindowId {
    Lineup,
    Settings,
    Onboarding,
    MenuPanelPreview,
}

impl ShellWindowId {
    pub fn ax_identifier(self) -> &'static str {
        match self {
            Self::Lineup => "lineup",
            Self::Settings => AxIdentifier::SETTINGS_WINDOW,
            Self::Onboarding => "onboarding",
            Self::MenuPanelPreview => "menuPanelPreview",
        }
    }

    pub fn is_shell_window(self) -> bool {
        matches!(self, Self::Lineup | Self::Settings | Self::Onboarding)
    }

    pub fn allows_zoom(self) -> bool {
        !matches!(self, Self::Settings)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsTabId {
    General,
    Platforms,
    Voices,
    Personas,
    Announce,
    Status,
    About,
}

impl SettingsTabId {
    pub const ALL: [Self; 7] = [
        Self::General,
        Self::Platforms,
        Self::Voices,
        Self::Personas,
        Self::Announce,
        Self::Status,
        Self::About,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::Platforms => "平台",
            Self::Voices => "声音与摘要",
            Self::Personas => "播报风格",
            Self::Announce => "播报",
            Self::Status => "状态",
            Self::About => "关于",
        }
    }

    pub const fn sf_symbol(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Platforms => "tray.and.arrow.down",
            Self::Voices => "waveform",
            Self::Personas => "theatermasks",
            Self::Announce => "megaphone",
            Self::Status => "waveform.path.ecg",
            Self::About => "info.circle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShellShortcut {
    Search,
    LineupToggle,
    SettingsOpen,
    PlaybackTogglePause,
    PlaybackSkip,
    PlaybackQuiet,
}

pub struct AxIdentifier;

impl AxIdentifier {
    pub const MENU_ICON: &'static str = "menuIcon";
    pub const MENU_PHASE: &'static str = "sonori.menu.phase";
    pub const SETTINGS_WINDOW: &'static str = "settingsWindow";
    pub const SUMMARY_CONNECT: &'static str = "summaryConnect";
    pub const PANEL_PAUSE: &'static str = "panelPause";
    pub const PANEL_SKIP: &'static str = "panelSkip";
    pub const PANEL_QUIET: &'static str = "panelQuiet";
    pub const PANEL_QUIT: &'static str = "panelQuit";
    pub const DRAWER_TABS: &'static str = "tabs";
    pub const COMBO_VOICE: &'static str = "combo.voice";
    pub const COMBO_VOICE_TOGGLE: &'static str = "combo.voice.toggle";
    pub const COMBO_PERSONA: &'static str = "combo.persona";
    pub const COMBO_PERSONA_TOGGLE: &'static str = "combo.persona.toggle";
    pub const COMBO_SHAPE: &'static str = "combo.shape";
    pub const COMBO_SHAPE_TOGGLE: &'static str = "combo.shape.toggle";
    pub const FOLLOW_VOICE: &'static str = "followVoice";
    pub const RATE_SLIDER: &'static str = "rate";
    pub const VOLUME_SLIDER: &'static str = "volume";
    pub const LANGUAGE_WARNING: &'static str = "languageWarning";
    pub const INHERITANCE_RESET: &'static str = "inheritance";
    pub const PREVIEW_BUTTON: &'static str = "preview";
    pub const LOGIN_ITEM_TOGGLE: &'static str = "sonori.settings.itemToggle";
    pub const OPEN_ONBOARDING: &'static str = "sonori.settings.onboarding";
    pub const TOP_CAPSULE_TOGGLE: &'static str = "sonori.settings.capsule";
    pub const HIDE_MENU_BAR_TOGGLE: &'static str = "sonori.settings.hideMenuBar";
    pub const AUTOMATIC_SPEECH_TOGGLE: &'static str = "sonori.settings.automatic";
    pub const QUIET_HOURS_TOGGLE: &'static str = "sonori.settings.quietHours";
    pub const ANNOUNCE_TURN_START: &'static str = "sonori.settings.announce.turnStart";
    pub const ANNOUNCE_TURN_FINISH: &'static str = "sonori.settings.announce.turnFinish";
    pub const ANNOUNCE_PREFIX_MODE: &'static str = "sonori.settings.announce.prefixMode";
    pub const ANNOUNCE_CUSTOM_PREFIX: &'static str = "sonori.settings.announce.customPrefix";
    pub const ANNOUNCE_INTRODUCE: &'static str = "sonori.settings.announce.introduce";
    pub const ANNOUNCE_SAMPLE: &'static str = "sonori.settings.announce.sample";
    pub const ANNOUNCE_NONE_MUTED: &'static str = "sonori.settings.announce.noneMuted";
    pub const SUMMARY_STATUS: &'static str = "sonori.summary.status";
    pub const SUMMARY_PROVIDER: &'static str = "sonori.summary.provider";
    pub const SUMMARY_STYLE: &'static str = "sonori.summary.style";
    pub const PERSONA_SETTINGS: &'static str = "sonori.persona.settings";
    pub const PERSONA_GLOBAL: &'static str = "sonori.persona.global";
    pub const PERSONA_REVEAL: &'static str = "sonori.persona.reveal";
    pub const SOURCES_SETTINGS: &'static str = "sonori.sources.settings";
    pub const PLATFORMS_BACK: &'static str = "sonori.settings.platforms.back";
    pub const ONBOARDING_CAUTION_BANNER: &'static str = "sonori.onboarding.cautionBanner";
    pub const ONBOARDING_NEXT_VOICE: &'static str = "sonori.onboarding.nextVoice";
    pub const ONBOARDING_NO_SOURCES: &'static str = "sonori.onboarding.noSources";
    pub const ONBOARDING_PREVIEW_VOICE: &'static str = "sonori.onboarding.previewVoice";
    pub const ONBOARDING_WAIT_REPORT: &'static str = "sonori.onboarding.waitReport";
    pub const ONBOARDING_DEFER_SOURCES: &'static str = "sonori.onboarding.deferSources";
    pub const ONBOARDING_FINISH: &'static str = "sonori.onboarding.finish";
    pub const ONBOARDING_LATER: &'static str = "sonori.onboarding.later";
    pub const BULLETIN_PANEL: &'static str = "sonori.bulletin.panel";
    pub const BULLETIN_NOTCH_BADGE: &'static str = "sonori.bulletin.notchBadge";
    pub const BULLETIN_OVERFLOW_TOGGLE: &'static str = "sonori.bulletin.overflow";
    pub const BULLETIN_CLEAR_VISITED: &'static str = "sonori.bulletin.clearVisited";
    pub const SETTINGS_BROADCAST_MODE: &'static str = "sonori.settings.announce.broadcastMode";
    pub const SETTINGS_BULLETIN_SURFACE: &'static str = "sonori.settings.announce.bulletinSurface";
    pub const SETTINGS_BULLETIN_CAPACITY: &'static str = "sonori.settings.announce.bulletinCapacity";
    pub const SETTINGS_OPEN_STYLE: &'static str = "sonori.settings.announce.openStyleSettings";
    pub const SETTINGS_DECISION_TRIAGE: &'static str = "sonori.settings.announce.decisionTriage";
    pub const SETTINGS_DECISION_KEY: &'static str = "sonori.settings.announce.decisionKey";
    pub const ABOUT_TAB: &'static str = "sonori.settings.about";
    pub const UPDATE_CHECK_BUTTON: &'static str = "sonori.settings.about.checkButton";
    pub const UPDATE_DOWNLOAD_BUTTON: &'static str = "sonori.settings.about.downloadButton";
    pub const UPDATE_INSTALL_BUTTON: &'static str = "sonori.settings.about.installButton";
    pub const UPDATE_AUTO_CHECK_TOGGLE: &'static str = "sonori.settings.about.autoCheckToggle";
    pub const MENU_UPDATE_PILL: &'static str = "sonori.menu.updatePill";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transition", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HostTransition {
    OpenWindow { window: ShellWindowId },
    CloseWindow { window: ShellWindowId },
    CloseAllWindows,
    SelectSettingsTab { tab: SettingsTabId },
    SetShowMenuBar { show: bool },
    SetManualDoNotDisturb { enabled: bool },
    ShowCapsule { speaker_title: String, text: String },
    HideCapsule,
    TriggerShortcut { shortcut: ShellShortcut },
    ApplicationReopen { has_visible_windows: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DomainCommand {
    Ingest(Box<IngestEvent>),
    Playback(PlaybackTransition),
    BulletinRefined {
        conversation_key: ConversationKey,
        report_id: String,
        generation: GenerationId,
        content: Box<BulletinContent>,
    },
    SessionFocusFinished { conversation_key: ConversationKey, failure: Option<JumpFailureReason> },
    Intent(UserIntent),
    TickRetention { now_secs: i64 },
}

impl DomainCommand {
    pub fn ingest(event: IngestEvent) -> Self {
        Self::Ingest(Box::new(event))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DomainEffect {
    SynthesizeAndSpeak {
        report_id: String,
        speaker: SpeakerIdentity,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_context: Option<String>,
        generation: GenerationId,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        prepared_status: bool,
    },
    PrepareEditorial(Box<EditorialRequest>),
    FocusSession { conversation_key: ConversationKey, locator: Box<SessionLocator> },
    SpeakFailureNotice {
        report_id: String,
        speaker: SpeakerIdentity,
        reason: FailureNoticeReason,
    },
    StopPlayback,
    PersistSettingsOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewModelSnapshot {
    pub playback_phase: PlaybackPhase,
    pub pending_queue_count: usize,
    pub active_report_ids: Vec<String>,
    pub enabled_platforms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformSnapshotEntry {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub awaits_opt_in: bool,
    pub default_voice_id: String,
    pub link: PlatformLink,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerSnapshotEntry {
    pub identity: SpeakerIdentity,
    pub resolved_speaker: SpeakerIdentity,
    pub voice_resolution: VoiceResolution,
    pub is_pinned: bool,
    pub overrides_defaults: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStoreSnapshot {
    pub playback_phase: PlaybackPhase,
    pub pending_queue_count: usize,
    pub active_report_ids: Vec<String>,
    pub enabled_platforms: Vec<String>,
    pub platforms: Vec<PlatformSnapshotEntry>,
    pub speakers: Vec<SpeakerSnapshotEntry>,
    pub pinned_speakers: BTreeSet<SpeakerIdentity>,
}

pub trait CoreReducer {
    fn apply(&mut self, cmd: DomainCommand, now_secs: i64) -> Vec<DomainEffect>;
    fn snapshot(&self) -> ViewModelSnapshot;
}
