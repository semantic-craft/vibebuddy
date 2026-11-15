use crate::intents::GenerationId;
use crate::platforms::SpeakerIdentity;
use serde::{Deserialize, Serialize};

pub const MAX_BULLETIN_STYLE_PROMPT_CHARS: usize = 500;
pub const MAX_BULLETIN_HEADLINE_CHARS: usize = 42;
pub const MAX_BULLETIN_LEAD_CHARS: usize = 160;
pub const MAX_BULLETIN_HIGHLIGHT_CHARS: usize = 64;
pub const MAX_BULLETIN_HIGHLIGHTS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BroadcastMode { #[default] Voice, SilentBulletin, VoiceAndBulletin }

impl BroadcastMode {
    pub const fn speaks_audio(self) -> bool { matches!(self, Self::Voice | Self::VoiceAndBulletin) }
    pub const fn shows_bulletin(self) -> bool { matches!(self, Self::SilentBulletin | Self::VoiceAndBulletin) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BulletinSurface { #[default] NotchBadge, CornerStack }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BulletinCapacity { #[default] Three, Four }

impl BulletinCapacity {
    pub const fn max_visible(self) -> usize { if matches!(self, Self::Three) { 3 } else { 4 } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ScreenCorner { #[default] TopRight, BottomRight, BottomLeft, TopLeft }

impl ScreenCorner {
    pub const fn grows_downward(self) -> bool { matches!(self, Self::TopRight | Self::TopLeft) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CornerAnchor {
    Preset { corner: ScreenCorner },
    CustomNormalized {
        #[serde(rename = "xMilli")] x_milli: u16,
        #[serde(rename = "yMilli")] y_milli: u16,
        #[serde(rename = "growDownward")] grow_downward: bool,
    },
}

impl Default for CornerAnchor {
    fn default() -> Self { Self::Preset { corner: ScreenCorner::TopRight } }
}

impl CornerAnchor {
    pub const fn sanitized(self) -> Self {
        match self {
            Self::Preset { corner } => Self::Preset { corner },
            Self::CustomNormalized { x_milli, y_milli, grow_downward } => Self::CustomNormalized {
                x_milli: if x_milli > 1000 { 1000 } else { x_milli },
                y_milli: if y_milli > 1000 { 1000 } else { y_milli },
                grow_downward,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BulletinStylePreset { #[default] Wire, ActionBrief, WarmDesk, Custom }

impl BulletinStylePreset {
    pub const fn directive(self) -> &'static str {
        match self {
            Self::Wire => "通讯社电报快讯风格，直陈项目结论与关键改动，客观克制。",
            Self::ActionBrief => "行动督办风格，优先点明需要确认的问题、风险或下一步操作。",
            Self::WarmDesk => "案头简报风格，自然平实，用精炼口吻交代进展与验证状态。",
            Self::Custom => "遵循用户自定义文风要求，同时保持事实准确。",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BulletinSettings {
    #[serde(default)] pub mode: BroadcastMode,
    #[serde(default)] pub surface: BulletinSurface,
    #[serde(default)] pub capacity: BulletinCapacity,
    #[serde(default)] pub anchor: CornerAnchor,
    #[serde(default)] pub style_preset: BulletinStylePreset,
    #[serde(default, skip_serializing_if = "String::is_empty")] pub style_prompt: String,
    #[serde(default)] pub decision_triage_enabled: bool,
}

impl BulletinSettings {
    pub fn is_default(&self) -> bool { self == &Self::default() }
    pub fn sanitized(mut self) -> Self {
        self.anchor = self.anchor.sanitized();
        self.style_prompt = self
            .style_prompt
            .trim()
            .chars()
            .filter(|c| !c.is_control() || *c == ' ')
            .take(MAX_BULLETIN_STYLE_PROMPT_CHARS)
            .collect();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConversationKey {
    pub platform: String,
    pub session_key: String,
}

impl ConversationKey {
    pub fn new(platform: impl Into<String>, session_key: impl Into<String>) -> Self {
        Self { platform: platform.into(), session_key: session_key.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookClientEnv {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub client_pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tty_device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub term_program: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub host_bundle_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub herdr_pane_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub herdr_socket_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tmux_pane_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLocator {
    pub conversation_key: ConversationKey,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub herdr_pane_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub herdr_socket_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tmux_pane_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tty_device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub client_pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub host_bundle_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub term_program: Option<String>,
}

impl SessionLocator {
    pub fn jump_hint_label(&self) -> &'static str {
        if self.herdr_pane_id.is_some() || self.conversation_key.platform == "herdr" {
            "跳转至 Herdr 窗格"
        } else if self.tty_device.is_some() || self.tmux_pane_id.is_some() {
            "定位终端会话"
        } else {
            match self.conversation_key.platform.as_str() {
                "codex" => "打开 Codex 对话",
                "antigravity" => "打开 Antigravity 对话",
                "deepseek-harness" => "打开 DeepSeek 会话",
                "grok-bot" => "打开 Grok Bot",
                _ => "跳转至原对话",
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulletinContent {
    pub headline: String,
    pub lead: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub highlights: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub spoken: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BulletinStage { Instant, Refined }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SlipReadState { Unread, Visited }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JumpFailureReason { SessionClosed, AppNotRunning, AccessibilityUnavailable }

impl JumpFailureReason {
    pub const fn user_message(self) -> &'static str {
        match self {
            Self::SessionClosed => "原会话窗格已关闭，简报保留供查阅",
            Self::AppNotRunning => "目标应用未运行，简报保留供查阅",
            Self::AccessibilityUnavailable => "已唤醒目标应用",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorialRequest {
    pub report_id: String,
    pub conversation_key: ConversationKey,
    pub speaker: SpeakerIdentity,
    pub raw_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub task_context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub persona_id: Option<String>,
    pub style_preset: BulletinStylePreset,
    pub style_prompt: String,
    pub generation: GenerationId,
    pub refine_bulletin: bool,
    pub speak_audio: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prepared_status: bool,
}
