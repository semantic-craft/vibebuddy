use serde::{Deserialize, Serialize};
use sonori_contract::{PlaybackTransition, SpeechErrorCode, VoiceProvider};
use sonori_macos_sys::{sha256_hex_lower, TextLanguageCheck};
use std::collections::BTreeMap;

use crate::codec::SpeechSynthesisError;
use crate::providers::wire::{
    default_speed, default_volume, ProviderWireResponse, ProviderWireSpec, QwenEndpointMode,
};

#[derive(Debug, Clone, Default)]
pub struct ProviderSessionPool {
    active_fingerprints: BTreeMap<(VoiceProvider, String), String>,
    retired_fingerprints: Vec<(VoiceProvider, String, String)>,
}

impl ProviderSessionPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn origin_for(
        provider: VoiceProvider,
        qwen_endpoint: Option<&QwenEndpointMode>,
    ) -> String {
        match provider {
            VoiceProvider::Openai => "https://api.openai.com".into(),
            VoiceProvider::Gemini => "https://generativelanguage.googleapis.com".into(),
            VoiceProvider::Minimax => "https://api.minimax.cn".into(),
            VoiceProvider::Qwen => {
                let host = match qwen_endpoint.unwrap_or(&QwenEndpointMode::Domestic) {
                    QwenEndpointMode::Domestic => "dashscope.aliyuncs.com".to_string(),
                    QwenEndpointMode::International => "dashscope-intl.aliyuncs.com".to_string(),
                    QwenEndpointMode::Workspace {
                        workspace_id,
                        region,
                    } => format!("{workspace_id}.{region}.maas.aliyuncs.com"),
                };
                format!("wss://{host}")
            }
            VoiceProvider::Doubao => "https://openspeech.bytedance.com".into(),
            VoiceProvider::Grok => "https://api.x.ai".into(),
            VoiceProvider::Mimo => "https://api.xiaomimimo.com".into(),
            VoiceProvider::Deepseek => "https://api.deepseek.com".into(),
            VoiceProvider::EdgeTTS => "wss://speech.platform.bing.com".into(),
        }
    }

    pub fn compute_fingerprint(origin: &str, api_key: &str) -> String {
        sha256_hex_lower(format!("{}|{}", origin.trim(), api_key.trim()).as_bytes())
    }

    pub fn ensure_session(
        &mut self,
        provider: VoiceProvider,
        origin: &str,
        api_key: Option<&str>,
    ) -> String {
        let key_token = api_key.map(str::trim).unwrap_or("keyless");
        let fp = Self::compute_fingerprint(origin, key_token);
        let slot = (provider, origin.to_string());
        if let Some(prev) = self.active_fingerprints.get(&slot) {
            if prev != &fp {
                self.retired_fingerprints
                    .push((provider, origin.to_string(), prev.clone()));
            }
        }
        self.active_fingerprints.insert(slot, fp.clone());
        fp
    }

    pub fn set_credential(
        &mut self,
        provider: VoiceProvider,
        origin: &str,
        new_api_key: &str,
    ) -> String {
        self.ensure_session(provider, origin, Some(new_api_key))
    }

    pub fn active_fingerprint(&self, provider: VoiceProvider, origin: &str) -> Option<&str> {
        self.active_fingerprints
            .get(&(provider, origin.to_string()))
            .map(String::as_str)
    }

    pub fn retired_fingerprints(&self) -> &[(VoiceProvider, String, String)] {
        &self.retired_fingerprints
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FallbackStage {
    Primary,
    PrimaryRetry,
    EdgeFallback,
    SystemVoice,
    FailureNotice,
}

pub fn edge_fallback_voice_for_language(target_lang: &str) -> &'static str {
    let primary = TextLanguageCheck::normalize_primary_subtag(target_lang)
        .unwrap_or_else(|| "en".to_string());
    match primary.as_str() {
        "zh" => "zh-CN-XiaoxiaoNeural",
        "ja" => "ja-JP-NanamiNeural",
        "ko" => "ko-KR-SunHiNeural",
        _ => "en-US-JennyNeural",
    }
}

pub trait SpeechTransport {
    fn synthesize_chunk(
        &mut self,
        stage: FallbackStage,
        chunk_index: usize,
        concurrency_limit: usize,
        spec: &ProviderWireSpec,
    ) -> Result<ProviderWireResponse, SpeechSynthesisError>;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerVoiceContext {
    pub provider: VoiceProvider,
    pub voice_id: String,
    #[serde(default)]
    pub api_key: Option<String>,
    pub target_language: String,
    #[serde(default)]
    pub catalog_voice_language: Option<String>,
    pub speaker_title: String,
    #[serde(default)]
    pub is_opening: bool,
    #[serde(default)]
    pub allows_fallback: bool,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub pitch_steps: i32,
    #[serde(default = "default_volume")]
    pub volume_percent: u8,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default)]
    pub qwen_endpoint: Option<QwenEndpointMode>,
    #[serde(default)]
    pub cancelled_at_chunk: Option<usize>,
    #[serde(default)]
    pub pull_first_chunk_immediately: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSessionOutcome {
    pub transitions: Vec<PlaybackTransition>,
    pub final_stage: Option<FallbackStage>,
    pub error_code: Option<SpeechErrorCode>,
    pub chunks_synthesized: usize,
    pub pcm_samples_queued: usize,
    pub max_concurrency_used: usize,
    pub edge_clock_recalibrated: bool,
    pub used_edge_fallback: bool,
    pub used_system_voice_fallback: bool,
    pub showed_capsule: bool,
}

impl PlaybackSessionOutcome {
    pub fn empty() -> Self {
        Self {
            transitions: Vec::new(),
            final_stage: None,
            error_code: None,
            chunks_synthesized: 0,
            pcm_samples_queued: 0,
            max_concurrency_used: 0,
            edge_clock_recalibrated: false,
            used_edge_fallback: false,
            used_system_voice_fallback: false,
            showed_capsule: false,
        }
    }

    pub fn cancelled(
        stage: Option<FallbackStage>,
        chunks_synthesized: usize,
        pcm_samples_queued: usize,
        max_concurrency_used: usize,
        edge_clock_recalibrated: bool,
        used_edge_fallback: bool,
    ) -> Self {
        Self {
            transitions: Vec::new(),
            final_stage: stage,
            error_code: Some(SpeechErrorCode::Cancelled),
            chunks_synthesized,
            pcm_samples_queued,
            max_concurrency_used,
            edge_clock_recalibrated,
            used_edge_fallback,
            used_system_voice_fallback: false,
            showed_capsule: false,
        }
    }

    pub fn success(
        report_id: &str,
        generation: sonori_contract::GenerationId,
        stage: FallbackStage,
        chunks_synthesized: usize,
        pcm_samples_queued: usize,
        max_concurrency_used: usize,
        edge_clock_recalibrated: bool,
        used_edge_fallback: bool,
        used_system_voice_fallback: bool,
        showed_capsule: bool,
    ) -> Self {
        Self {
            transitions: vec![
                PlaybackTransition::Started {
                    report_id: report_id.to_string(),
                    generation,
                },
                PlaybackTransition::Finished {
                    report_id: report_id.to_string(),
                    generation,
                },
            ],
            final_stage: Some(stage),
            error_code: None,
            chunks_synthesized,
            pcm_samples_queued,
            max_concurrency_used,
            edge_clock_recalibrated,
            used_edge_fallback,
            used_system_voice_fallback,
            showed_capsule,
        }
    }

    pub fn interrupted(
        report_id: &str,
        generation: sonori_contract::GenerationId,
        stage: FallbackStage,
        chunks_synthesized: usize,
        pcm_samples_queued: usize,
        max_concurrency_used: usize,
        edge_clock_recalibrated: bool,
        used_edge_fallback: bool,
        showed_capsule: bool,
    ) -> Self {
        Self {
            transitions: vec![
                PlaybackTransition::Started {
                    report_id: report_id.to_string(),
                    generation,
                },
                PlaybackTransition::Failed {
                    report_id: report_id.to_string(),
                    generation,
                    reason_code: SpeechErrorCode::StreamInterrupted.as_str().into(),
                },
            ],
            final_stage: Some(stage),
            error_code: Some(SpeechErrorCode::StreamInterrupted),
            chunks_synthesized,
            pcm_samples_queued,
            max_concurrency_used,
            edge_clock_recalibrated,
            used_edge_fallback,
            used_system_voice_fallback: false,
            showed_capsule,
        }
    }
}
