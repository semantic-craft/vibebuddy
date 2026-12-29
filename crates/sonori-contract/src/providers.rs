use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceProvider {
    Qwen,
    Openai,
    Doubao,
    Minimax,
    Gemini,
    Deepseek,
    EdgeTTS,
}

impl VoiceProvider {
    pub const ALL: [Self; 7] = [
        Self::EdgeTTS,
        Self::Openai,
        Self::Qwen,
        Self::Doubao,
        Self::Gemini,
        Self::Minimax,
        Self::Deepseek,
    ];

    pub fn requires_api_key(self) -> bool {
        !matches!(self, Self::EdgeTTS)
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Qwen => "qwen",
            Self::Openai => "openai",
            Self::Doubao => "doubao",
            Self::Minimax => "minimax",
            Self::Gemini => "gemini",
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

impl SummaryForm {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Short => "简短",
            Self::Standard => "标准",
            Self::Detailed => "详尽",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SummaryProvider {
    Gemini,
    Qwen,
    Openai,
    Deepseek,
}

impl SummaryProvider {
    pub const ALL: [Self; 4] = [
        Self::Gemini,
        Self::Qwen,
        Self::Openai,
        Self::Deepseek,
    ];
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

/// Consistent presentation of a connection for settings and bulletin projections.
pub struct ProviderPresentation {
    pub status_text: &'static str,
    pub primary_action: Option<ProviderAction>,
    pub has_stored_key: bool,
    pub shows_overflow_menu: bool,
}

impl ProviderConnectionState {
    pub fn presentation(&self) -> ProviderPresentation {
        ProviderPresentation {
            status_text: self.status_text(),
            primary_action: self.primary_action(),
            has_stored_key: self.has_stored_key(),
            shows_overflow_menu: self.shows_overflow_menu(),
        }
    }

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
