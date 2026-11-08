//! Compile-time architectural constitution for the Sonori Rust + GPUI migration.
//!
//! All workspace crates communicate exclusively through the types and traits in this
//! crate. Four orthogonal layers enforce a strict one-way data flow:
//! 1. `sonori-ingest` parses untrusted external bytes into [`IngestEvent`].
//! 2. `sonori-domain` reduces [`DomainCommand`] over pure memory state into [`DomainEffect`]s
//!    and projects an immutable [`ViewModelSnapshot`].
//! 3. `sonori-audio` and `sonori-macos-sys` execute [`DomainEffect`]s with generation tokens
//!    ([`GenerationId`]) and report completion back as [`DomainCommand`].
//! 4. `sonori-ui` (GPUI) renders [`ViewModelSnapshot`] and emits [`UserIntent`].

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Monotonic generation token used to cancel or ignore stale async callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GenerationId(pub u64);

/// Which speaker voices a session on a given platform (`Platform.SpeakerPolicy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeakerPolicy {
    Platform,
    Project,
}

/// Static metadata for one supported agent platform (`Platform.swift`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformDescriptor {
    pub id: String,
    pub name: String,
    pub requires_opt_in: bool,
    pub speaker_policy: SpeakerPolicy,
}

/// Canonical 9 platforms in display order (`Platform.all`).
pub fn canonical_platforms() -> Vec<PlatformDescriptor> {
    vec![
        PlatformDescriptor {
            id: "cindy".into(),
            name: "Cindy".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Platform,
        },
        PlatformDescriptor {
            id: "claude-code".into(),
            name: "Claude Code".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Project,
        },
        PlatformDescriptor {
            id: "codex".into(),
            name: "Codex".into(),
            requires_opt_in: false,
            speaker_policy: SpeakerPolicy::Project,
        },
        PlatformDescriptor {
            id: "deepseek-harness".into(),
            name: "DeepSeek Harness".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Platform,
        },
        PlatformDescriptor {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Project,
        },
        PlatformDescriptor {
            id: "grok-build".into(),
            name: "Grok Build".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Project,
        },
        PlatformDescriptor {
            id: "zcode".into(),
            name: "ZCode".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Project,
        },
        PlatformDescriptor {
            id: "grok-bot".into(),
            name: "Grok Bot".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Project,
        },
        PlatformDescriptor {
            id: "herdr".into(),
            name: "Herdr".into(),
            requires_opt_in: true,
            speaker_policy: SpeakerPolicy::Project,
        },
    ]
}

/// Speech synthesis provider identity (`VoiceProvider.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceProvider {
    Grok,
    Qwen,
    Openai,
    Doubao,
    Minimax,
    Gemini,
    Mimo,
    Deepseek,
    EdgeTTS,
}

impl VoiceProvider {
    pub fn requires_api_key(self) -> bool {
        !matches!(self, Self::EdgeTTS)
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Grok => "grok",
            Self::Qwen => "qwen",
            Self::Openai => "openai",
            Self::Doubao => "doubao",
            Self::Minimax => "minimax",
            Self::Gemini => "gemini",
            Self::Mimo => "mimo",
            Self::Deepseek => "deepseek",
            Self::EdgeTTS => "edge-tts",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SummaryForm {
    Short,
    Standard,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SummaryProvider {
    Gemini,
    Qwen,
    Openai,
    Deepseek,
    Grok,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextLanguageEvaluation {
    pub accepted: bool,
    pub target_language: String,
    pub initial_language: Option<String>,
    pub retry_language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "value", rename_all = "camelCase")]
pub enum CredentialReadStatus {
    Loaded(String),
    Missing,
    Denied(i32),
    TimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", content = "code", rename_all = "camelCase")]
pub enum CredentialMutationError {
    InProgress,
    Denied(i32),
    TimedOut,
    Superseded,
    Failed(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", content = "code", rename_all = "camelCase")]
pub enum RepairOutcome {
    Repaired,
    NotNeeded,
    ExpiredBeforeStart,
    Superseded,
    Failed(i32),
}

/// Stable speaker identity (`AgentIdentity` in Swift). Nicknames are never keys.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerIdentity {
    pub source: String,
    pub session_id: String,
}

impl SpeakerIdentity {
    pub const ONBOARDING_PREVIEW_SOURCE: &'static str = "onboarding-preview";
    pub const ONBOARDING_PREVIEW_SESSION: &'static str = "preview";

    pub fn onboarding_preview() -> Self {
        Self {
            source: Self::ONBOARDING_PREVIEW_SOURCE.into(),
            session_id: Self::ONBOARDING_PREVIEW_SESSION.into(),
        }
    }

    pub fn platform_speaker(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            session_id: "__platform__".into(),
        }
    }

    pub fn is_platform_speaker(&self) -> bool {
        self.session_id == "__platform__"
    }

    pub fn is_project_speaker(&self) -> bool {
        self.session_id.starts_with("project:")
            || self.session_id.starts_with("bot:")
            || self.session_id.contains('|')
    }

    pub fn drag_token(&self) -> String {
        format!("{}.{}", self.source, self.session_id)
    }
}

/// Provenance of a resolved voice (`VoiceSource` in `VoiceInheritance.swift`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "speaker", rename_all = "camelCase")]
pub enum VoiceSource {
    Own,
    Speaker(SpeakerIdentity),
    PlatformDefault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceResolution {
    pub speaker: SpeakerIdentity,
    pub voice_id: String,
    pub source: VoiceSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerProfile {
    pub identity: SpeakerIdentity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_speaker: Option<SpeakerIdentity>,
    #[serde(default)]
    pub overrides_defaults: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_voice: Option<String>,
    #[serde(default, skip_serializing)]
    pub automatic_voice: bool,
}

impl SpeakerProfile {
    pub fn new(identity: SpeakerIdentity) -> Self {
        Self {
            identity,
            project_speaker: None,
            overrides_defaults: false,
            custom_voice: None,
            automatic_voice: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportPlaybackState {
    Queued,
    Playing,
    Played,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeechErrorCode {
    Configuration,
    Credentials,
    RateLimited,
    QuotaExceeded,
    TimedOut,
    Rejected,
    Transport,
    InvalidAudio,
    ExcessiveAudio,
    StreamInterrupted,
    UnsupportedProvider,
    Cancelled,
}

impl SpeechErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Credentials => "credentials",
            Self::RateLimited => "rateLimited",
            Self::QuotaExceeded => "quotaExceeded",
            Self::TimedOut => "timedOut",
            Self::Rejected => "rejected",
            Self::Transport => "transport",
            Self::InvalidAudio => "invalidAudio",
            Self::ExcessiveAudio => "excessiveAudio",
            Self::StreamInterrupted => "streamInterrupted",
            Self::UnsupportedProvider => "unsupportedProvider",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transition", rename_all = "camelCase")]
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

/// Bounded in-memory retention limits (`LiveRetention.Limits`).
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

/// Spoken failure notice reason when a completion report cannot be read (`DECISIONS.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureNoticeReason {
    SummaryOrTranslation,
    LanguageOrVoice,
    TooLong,
}

/// Visible playback phase (`PlaybackPhase`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackPhase {
    Idle,
    Preparing { report_id: String, generation: GenerationId },
    Speaking { report_id: String, generation: GenerationId },
    Paused { pending_count: usize },
    Failed { report_id: String, reason_code: String },
}

/// Source enable/disable preferences (`SourcePreferences`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcePreferences {
    pub hook_enabled_sources: BTreeSet<String>,
    pub hook_disabled_sources: BTreeSet<String>,
}

/// Validated event crossing from `sonori-ingest` into `sonori-domain`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestEvent {
    pub report_id: String,
    pub agent: SpeakerIdentity,
    pub is_opening: bool,
    pub body_text: String,
    pub occurred_at_secs: i64,
    pub received_at_secs: i64,
    pub source_time_unknown: bool,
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

/// Quiet / Do-Not-Disturb mode (`PlaybackController.QuietMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum QuietMode {
    Off,
    Manual,
    Timed {
        #[serde(rename = "untilSecs")]
        until_secs: i64,
    },
}

impl Default for QuietMode {
    fn default() -> Self {
        Self::Off
    }
}

/// Platform connection status shown in menu bar and sources settings (`PlatformLink` in `MenuBarShell.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PlatformLink {
    AwaitingOptIn,
    TurnedOff,
    HookInstalled,
    HookReceived { count: usize },
    Unlinked,
    External,
    Watching,
    AwaitingPlugin,
}

impl PlatformLink {
    pub fn is_connected(self) -> bool {
        matches!(
            self,
            Self::HookInstalled | Self::HookReceived { .. } | Self::External | Self::Watching
        )
    }

    pub fn label(self) -> String {
        match self {
            Self::AwaitingOptIn => "未启用".to_string(),
            Self::TurnedOff => "已停用".to_string(),
            Self::HookInstalled => "Hook 已安装 · 等待首条回报".to_string(),
            Self::HookReceived { count } => {
                if count > 0 {
                    format!("已收到 {count} 条回报")
                } else {
                    "已收到回报".to_string()
                }
            }
            Self::Unlinked => "未安装 Hook".to_string(),
            Self::External => "等待新任务完成 · 只读监听".to_string(),
            Self::Watching => "等待首条回报 · 本机监听中".to_string(),
            Self::AwaitingPlugin => "等待 Cindy 回报".to_string(),
        }
    }
}

/// Bundled quick voice-combo preset identifiers (`LineupVoiceDrawer.QuickPreset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickPresetId {
    Serious,
    Sajiao,
    Coquettish,
    Sultry,
    Huola,
    #[serde(rename = "shape.action")]
    ShapeAction,
}

impl QuickPresetId {
    pub const ALL: [Self; 6] = [
        Self::Serious,
        Self::Sajiao,
        Self::Coquettish,
        Self::Sultry,
        Self::Huola,
        Self::ShapeAction,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Serious => "serious",
            Self::Sajiao => "sajiao",
            Self::Coquettish => "coquettish",
            Self::Sultry => "sultry",
            Self::Huola => "huola",
            Self::ShapeAction => "shape.action",
        }
    }

    pub fn ax_id(self) -> &'static str {
        match self {
            Self::Serious => "preset.serious",
            Self::Sajiao => "preset.sajiao",
            Self::Coquettish => "preset.coquettish",
            Self::Sultry => "preset.sultry",
            Self::Huola => "preset.huola",
            Self::ShapeAction => "preset.shape.action",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Serious => "严肃播报",
            Self::Sajiao => "撒娇少女",
            Self::Coquettish => "清甜",
            Self::Sultry => "微醺",
            Self::Huola => "火辣少妇",
            Self::ShapeAction => "行动优先",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Serious => "新闻播音员：正式、克制、吐字清晰",
            Self::Sajiao => "软糯黏人，爱撒娇求夸，带一点小得意",
            Self::Coquettish => "清甜轻快，带一点小俏皮",
            Self::Sultry => "慵懒温柔，略带俏皮暧昧",
            Self::Huola => "热情直接，火辣泼辣，带一点调情",
            Self::ShapeAction => "只改播报内容：第一句就是你下一步能做的事",
        }
    }
}

/// Overridden speaker configuration dimensions in canonical summary order (`LineupVoiceDrawer.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverriddenField {
    Voice,
    Persona,
    Delivery,
    ReadingMode,
    PromptRule,
}

impl OverriddenField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Voice => "音色",
            Self::Persona => "人设",
            Self::Delivery => "演绎",
            Self::ReadingMode => "朗读方式",
            Self::PromptRule => "提示规则",
        }
    }
}

/// Primary button action for a voice or summary provider row (`VoiceProviderSettingsView.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderAction {
    Connect,
    Test,
    Retest,
    RetryRead,
}

impl ProviderAction {
    pub fn title(self) -> &'static str {
        match self {
            Self::Connect => "连接…",
            Self::Test => "测试",
            Self::Retest => "重新测试",
            Self::RetryRead => "重新读取",
        }
    }
}

/// Single-source connection state for a voice or summary provider (`#305–#328`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ProviderConnectionState {
    NotConnected,
    SavedUntested {
        #[serde(default)]
        env_managed: bool,
    },
    Testing {
        #[serde(default)]
        env_managed: bool,
    },
    Verified {
        #[serde(default)]
        env_managed: bool,
    },
    IsolatedReady {
        #[serde(default)]
        env_managed: bool,
    },
    KeychainReadDenied,
    KeychainTimedOut,
    TestFailed {
        reason: SpeechErrorCode,
        #[serde(default)]
        env_managed: bool,
    },
}

impl ProviderConnectionState {
    pub fn status_text(&self) -> &'static str {
        match self {
            Self::NotConnected => "未连接",
            Self::SavedUntested { .. } => "已保存密钥 · 未测试",
            Self::Testing { .. } => "测试中…",
            Self::Verified { .. } => "已连接",
            Self::IsolatedReady { .. } => "隔离模式（内存凭据）",
            Self::KeychainReadDenied => "钥匙串读取被拒绝",
            Self::KeychainTimedOut => "钥匙串读取超时",
            Self::TestFailed { reason, .. } => match reason {
                SpeechErrorCode::Credentials => "密钥无效或已过期",
                SpeechErrorCode::RateLimited => "请求过于频繁",
                SpeechErrorCode::QuotaExceeded => "额度不足",
                SpeechErrorCode::TimedOut => "连接超时",
                _ => "测试失败",
            },
        }
    }

    pub fn primary_action(&self) -> Option<ProviderAction> {
        match self {
            Self::NotConnected => Some(ProviderAction::Connect),
            Self::SavedUntested { .. } => Some(ProviderAction::Test),
            Self::Testing { .. } => None,
            Self::Verified { .. } | Self::IsolatedReady { .. } | Self::TestFailed { .. } => {
                Some(ProviderAction::Retest)
            }
            Self::KeychainReadDenied | Self::KeychainTimedOut => Some(ProviderAction::RetryRead),
        }
    }

    pub fn has_stored_key(&self) -> bool {
        !matches!(
            self,
            Self::NotConnected | Self::KeychainReadDenied | Self::KeychainTimedOut
        )
    }

    pub fn is_environment_managed(&self) -> bool {
        match self {
            Self::SavedUntested { env_managed }
            | Self::Testing { env_managed }
            | Self::Verified { env_managed }
            | Self::IsolatedReady { env_managed }
            | Self::TestFailed { env_managed, .. } => *env_managed,
            Self::NotConnected | Self::KeychainReadDenied | Self::KeychainTimedOut => false,
        }
    }

    pub fn shows_overflow_menu(&self) -> bool {
        self.has_stored_key() && !self.is_environment_managed()
    }
}

/// Announcement prefix mode in General settings (`PrefixMode` in `MenuBarShell.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrefixMode {
    SpeakerName,
    PlatformProject,
    Custom,
}

impl PrefixMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::SpeakerName => "只念说话者名",
            Self::PlatformProject => "平台 + 项目名",
            Self::Custom => "自定义",
        }
    }
}

/// 3-step onboarding flow (`OnboardingStep` in `OnboardingView.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingStep {
    Sources,
    Voice,
    Report,
}

impl OnboardingStep {
    pub fn title(self) -> &'static str {
        match self {
            Self::Sources => "1 · 安装你要听的平台的 Hook",
            Self::Voice => "2 · 选择并试听播报声音",
            Self::Report => "3 · 发送一条测试任务",
        }
    }
}

/// Source connection state inside the onboarding wizard (`OnboardingHookState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingHookState {
    Listener,
    Missing,
    Installed,
    PluginWaiting,
    PluginReceived,
}

impl OnboardingHookState {
    pub fn is_ready(self) -> bool {
        matches!(
            self,
            Self::Listener | Self::Installed | Self::PluginReceived
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Listener => "自动监听",
            Self::Missing => "未安装 Hook",
            Self::Installed => "已安装 Hook",
            Self::PluginWaiting => "等待插件",
            Self::PluginReceived => "已收到回报",
        }
    }
}

/// Explicit user actions emitted by GPUI views (`sonori-ui`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "intent", rename_all = "camelCase")]
pub enum UserIntent {
    SetPlatformEnabled { platform_id: String, enabled: bool },
    SetPaused { paused: bool },
    TogglePause,
    SkipPlayback,
    ToggleQuiet { enabled: bool },
    PinSpeaker { speaker: SpeakerIdentity, pinned: bool },
    SetSpeakerVoice { speaker: SpeakerIdentity, voice_id: String },
    FollowPlatformVoice { speaker: SpeakerIdentity },
    ApplyQuickPreset {
        speaker: SpeakerIdentity,
        preset: QuickPresetId,
    },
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
    RetryReport { report_id: String },
    OpenWindow { window: ShellWindowId },
    CloseWindow { window: ShellWindowId },
    SelectSettingsPanel { panel: SettingsPanelId },
    SetLaunchAtLogin { enabled: bool },
    SetShowTopCapsule { enabled: bool },
    SetShowMenuBar { show: bool },
    SetAutomaticSpeech { enabled: bool },
    SetQuietHours {
        enabled: bool,
        start_hour: u8,
        end_hour: u8,
    },
    SetAnnouncesTurnStart { enabled: bool },
    SetAnnouncesTurnFinish { enabled: bool },
    SetPrefixMode {
        mode: PrefixMode,
        custom_prefix: String,
    },
    SetIntroducesSessions { enabled: bool },
    PreviewAnnouncementSample,
    TriggerVoiceProviderAction {
        provider: VoiceProvider,
        action: ProviderAction,
    },
    TriggerSummaryAction {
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
}

/// macOS `NSApplicationActivationPolicy` mirror (`Regular = 0`, `Accessory = 1`).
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

/// Canonical shell windows managed by the host (`MenuBarShell.swift`).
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
}

/// Settings sidebar panels (`SettingsPanel` in `MenuBarShell.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsPanelId {
    General,
    Voices,
    Personas,
    Sources,
}

impl SettingsPanelId {
    pub fn title(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::Voices => "声音与摘要",
            Self::Personas => "人设",
            Self::Sources => "来源",
        }
    }
}

/// Global/window keyboard shortcuts verified by `ShellSmokeAcceptance`.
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

/// Canonical Accessibility identifiers (`AXID` in `MenuBarShell.swift`).
pub struct AxIdentifier;

impl AxIdentifier {
    pub const MENU_ICON: &'static str = "menuIcon";
    pub const MENU_PHASE: &'static str = "sonori.menu.phase";
    pub const SETTINGS_WINDOW: &'static str = "settingsWindow";
    pub const SUMMARY_CONNECT: &'static str = "summaryConnect";
    pub const LINEUP_NEW_GROUP: &'static str = "lineup(newGroup)";
    pub const PANEL_PAUSE: &'static str = "panelPause";
    pub const PANEL_SKIP: &'static str = "panelSkip";
    pub const PANEL_QUIET: &'static str = "panelQuiet";
    pub const PANEL_QUIT: &'static str = "panelQuit";
    pub const DRAWER_TABS: &'static str = "tabs";
    pub const COMBO_VOICE: &'static str = "combo.voice";
    pub const COMBO_VOICE_TOGGLE: &'static str = "combo.voice.toggle";
    pub const COMBO_PERSONA: &'static str = "combo.persona";
    pub const COMBO_PERSONA_TOGGLE: &'static str = "combo.persona.toggle";
    pub const COMBO_DELIVERY: &'static str = "combo.delivery";
    pub const COMBO_DELIVERY_TOGGLE: &'static str = "combo.delivery.toggle";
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
    pub const PERSONA_CREATE: &'static str = "sonori.persona.create";
    pub const PERSONA_ROW_NONE: &'static str = "sonori.persona.row.none";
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
}

/// Deterministic host transition input stepped by `sonori-macos-sys::HostShellMachine`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transition", rename_all = "camelCase")]
pub enum HostTransition {
    OpenWindow { window: ShellWindowId },
    CloseWindow { window: ShellWindowId },
    CloseAllWindows,
    SelectSettingsPanel { panel: SettingsPanelId },
    SetShowMenuBar { show: bool },
    SetManualDoNotDisturb { enabled: bool },
    ShowCapsule { speaker_title: String, text: String },
    HideCapsule,
    TriggerShortcut { shortcut: ShellShortcut },
    ApplicationReopen { has_visible_windows: bool },
}

/// Input to the pure domain state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum DomainCommand {
    Ingest(IngestEvent),
    Playback(PlaybackTransition),
    Intent(UserIntent),
    TickRetention { now_secs: i64 },
}

/// Declarative side-effect emitted by the pure domain state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "camelCase")]
pub enum DomainEffect {
    SynthesizeAndSpeak {
        report_id: String,
        speaker: SpeakerIdentity,
        text: String,
        generation: GenerationId,
    },
    SpeakFailureNotice {
        report_id: String,
        speaker: SpeakerIdentity,
        reason: FailureNoticeReason,
    },
    PersistSettingsOnly,
}

/// Immutable read-only projection consumed by GPUI views and menu bar host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewModelSnapshot {
    pub playback_phase: PlaybackPhase,
    pub pending_queue_count: usize,
    pub active_report_ids: Vec<String>,
    pub enabled_platforms: Vec<String>,
}

/// Pure reducer contract implemented by `sonori-domain`.
pub trait CoreReducer {
    fn apply(&mut self, cmd: DomainCommand, now_secs: i64) -> Vec<DomainEffect>;
    fn snapshot(&self) -> ViewModelSnapshot;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct GoldenHostFile {
        activation_policy_cases: Vec<ActivationPolicyCase>,
        required_smoke_checks: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    struct ActivationPolicyCase {
        description: String,
        show_menu_bar: bool,
        visible_windows: Vec<ShellWindowId>,
        expected_policy: ActivationPolicy,
    }

    #[test]
    fn activation_policy_compute_matches_golden_cases() {
        let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
        let golden: GoldenHostFile = serde_json::from_str(raw).expect("valid host golden json");
        assert_eq!(golden.required_smoke_checks.len(), 40);
        for case in golden.activation_policy_cases {
            let has_shell = case.visible_windows.iter().any(|w| w.is_shell_window());
            assert_eq!(
                ActivationPolicy::compute(case.show_menu_bar, has_shell),
                case.expected_policy,
                "policy mismatch for {}",
                case.description
            );
        }
    }

    #[test]
    fn settings_panel_titles_and_ax_identifiers_match_spec() {
        assert_eq!(SettingsPanelId::General.title(), "通用");
        assert_eq!(SettingsPanelId::Voices.title(), "声音与摘要");
        assert_eq!(SettingsPanelId::Personas.title(), "人设");
        assert_eq!(SettingsPanelId::Sources.title(), "来源");
        assert_eq!(ShellWindowId::Lineup.ax_identifier(), "lineup");
        assert_eq!(
            ShellWindowId::Settings.ax_identifier(),
            AxIdentifier::SETTINGS_WINDOW
        );
    }

    #[test]
    fn speaker_identity_and_profile_serialization_honor_contract_rules() {
        let herdr_proj = SpeakerIdentity {
            source: "herdr".to_string(),
            session_id: "codex|sonori".to_string(),
        };
        assert!(herdr_proj.is_project_speaker());
        assert!(!herdr_proj.is_platform_speaker());

        let profile = SpeakerProfile {
            identity: herdr_proj.clone(),
            project_speaker: None,
            overrides_defaults: true,
            custom_voice: Some("voice-1".to_string()),
            automatic_voice: true,
        };
        let serialized = serde_json::to_string(&profile).expect("serialize profile");
        assert!(
            !serialized.contains("automaticVoice"),
            "automatic_voice must never be serialized"
        );
        let roundtrip: SpeakerProfile =
            serde_json::from_str(&serialized).expect("deserialize profile");
        assert!(!roundtrip.automatic_voice);
        assert_eq!(roundtrip.custom_voice.as_deref(), Some("voice-1"));
        assert_eq!(
            IngestEvent::canonical_report_id("codex", "local:test:codex-rollout", "sess-1", "turn-9"),
            "5:codex24:local:test:codex-rollout6:sess-16:turn-9"
        );
    }
}
