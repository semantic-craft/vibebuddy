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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
}

/// Stable speaker identity (`AgentIdentity` in Swift). Nicknames are never keys.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerIdentity {
    pub source: String,
    pub session_id: String,
}

impl SpeakerIdentity {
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
        self.session_id.starts_with("project:") || self.session_id.starts_with("bot:")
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

/// Explicit user actions emitted by GPUI views (`sonori-ui`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "intent", rename_all = "camelCase")]
pub enum UserIntent {
    SetPlatformEnabled { platform_id: String, enabled: bool },
    SetPaused { paused: bool },
    PinSpeaker { speaker: SpeakerIdentity, pinned: bool },
    FollowPlatformVoice { speaker: SpeakerIdentity },
}

/// Input to the pure domain state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum DomainCommand {
    Ingest(IngestEvent),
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
