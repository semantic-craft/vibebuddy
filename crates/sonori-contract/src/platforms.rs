use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeakerPolicy {
    Platform,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformDescriptor {
    pub id: String,
    pub name: String,
    pub requires_opt_in: bool,
    pub speaker_policy: SpeakerPolicy,
}

/// Returns a cached static slice of canonical platforms with zero per-call allocations.
pub fn canonical_platforms_slice() -> &'static [PlatformDescriptor] {
    static PLATFORMS: OnceLock<Vec<PlatformDescriptor>> = OnceLock::new();
    PLATFORMS.get_or_init(|| {
        vec![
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
    })
}

pub fn canonical_platforms() -> Vec<PlatformDescriptor> {
    canonical_platforms_slice().to_vec()
}

pub fn is_canonical_platform(id: &str) -> bool {
    matches!(
        id,
        "codex"
            | "deepseek-harness"
            | "antigravity"
            | "grok-bot"
            | "herdr"
    )
}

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
}

impl SpeakerProfile {
    pub fn new(identity: SpeakerIdentity) -> Self {
        Self {
            identity,
            project_speaker: None,
            overrides_defaults: false,
            custom_voice: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcePreferences {
    pub hook_enabled_sources: BTreeSet<String>,
    pub hook_disabled_sources: BTreeSet<String>,
}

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
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverriddenField {
    Voice,
    Persona,
    ReadingMode,
    PromptRule,
}

impl OverriddenField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Voice => "音色",
            Self::Persona => "播报风格",
            Self::ReadingMode => "朗读方式",
            Self::PromptRule => "提示规则",
        }
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingHookState {
    Listener,
    Missing,
    Installed,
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
            Self::PluginReceived => "已收到回报",
        }
    }
}
