use serde::{Deserialize, Serialize};
use sonori_contract::{SpeechErrorCode, VoiceProvider};
use sonori_macos_sys::TextLanguageCheck;
use std::collections::BTreeMap;

use crate::codec::{checked_text, SpeechSynthesisError};
use crate::providers::edge::{build_edge_ssml, EdgeSecMsGecClock};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum QwenEndpointMode {
    Domestic,
    International,
    Workspace {
        workspace_id: String,
        region: String,
    },
}

impl Default for QwenEndpointMode {
    fn default() -> Self {
        Self::Domestic
    }
}

pub fn default_speed() -> f32 {
    1.0
}

pub fn default_volume() -> u8 {
    100
}

pub fn default_http_200() -> u16 {
    200
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSynthesisConfig {
    pub provider: VoiceProvider,
    pub voice_id: String,
    pub text: String,
    #[serde(default)]
    pub api_key: Option<String>,
    pub target_language: String,
    #[serde(default)]
    pub catalog_voice_language: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub pitch_steps: i32,
    #[serde(default = "default_volume")]
    pub volume_percent: u8,
    #[serde(default)]
    pub qwen_endpoint: Option<QwenEndpointMode>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub edge_now_unix_secs: Option<f64>,
    #[serde(default)]
    pub edge_clock_skew_secs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderWireSpec {
    pub provider: VoiceProvider,
    pub transport_protocol: String,
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body_json: Option<serde_json::Value>,
    pub ws_text_frames: Vec<String>,
    pub allows_redirects: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderWireResponse {
    #[serde(default = "default_http_200")]
    pub http_status: u16,
    #[serde(default)]
    pub date_header: Option<String>,
    #[serde(default)]
    pub body_text: Option<String>,
    #[serde(default)]
    pub body_base64: Option<String>,
    #[serde(skip)]
    pub body_bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub ws_text_events: Vec<String>,
    #[serde(default)]
    pub ws_binary_frames_base64: Vec<String>,
    #[serde(skip)]
    pub ws_binary_frames: Vec<Vec<u8>>,
}

impl Default for ProviderWireResponse {
    fn default() -> Self {
        Self {
            http_status: default_http_200(),
            date_header: None,
            body_text: None,
            body_base64: None,
            body_bytes: None,
            ws_text_events: Vec::new(),
            ws_binary_frames_base64: Vec::new(),
            ws_binary_frames: Vec::new(),
        }
    }
}

fn resolve_grok_wire_language(primary_lang: &str, catalog_voice_language: Option<&str>) -> String {
    match primary_lang {
        "zh" | "ja" | "en" | "ko" => primary_lang.to_string(),
        _ => catalog_voice_language
            .and_then(TextLanguageCheck::normalize_primary_subtag)
            .unwrap_or_else(|| "en".to_string()),
    }
}

pub fn build_provider_request(
    cfg: &ProviderSynthesisConfig,
) -> Result<ProviderWireSpec, SpeechSynthesisError> {
    let text = checked_text(cfg.provider, &cfg.text, cfg.api_key.as_deref())?;
    let api_key = cfg.api_key.as_deref().map(str::trim).unwrap_or("");
    let primary_lang = TextLanguageCheck::normalize_primary_subtag(&cfg.target_language)
        .unwrap_or_else(|| "en".to_string());
    let req_id = cfg
        .request_id
        .as_deref()
        .unwrap_or("00000000-0000-4000-8000-000000000001");
    let mut headers = BTreeMap::new();

    match cfg.provider {
        VoiceProvider::Openai => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            headers.insert("Accept".into(), "audio/mpeg".into());
            headers.insert("Content-Type".into(), "application/json".into());
            let mut body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("gpt-4o-mini-tts"),
                "voice": cfg.voice_id,
                "input": text,
                "response_format": "mp3"
            });
            if let Some(instr) = cfg.instructions.as_deref().map(str::trim) {
                if !instr.is_empty() {
                    body["instructions"] = serde_json::Value::String(instr.to_string());
                }
            }
            if (cfg.speed - 1.0).abs() > 1e-4 {
                body["speed"] = serde_json::json!(((cfg.speed as f64) * 100.0).round() / 100.0);
            }
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.openai.com/v1/audio/speech".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Gemini => {
            headers.insert("x-goog-api-key".into(), api_key.into());
            headers.insert("Content-Type".into(), "application/json".into());
            let mut text_part = serde_json::json!({
                "type": "text",
                "text": text
            });
            if let Some(instr) = cfg.instructions.as_deref().map(str::trim) {
                if !instr.is_empty() {
                    text_part["annotations"] = serde_json::json!([
                        {
                            "type": "speech_metadata",
                            "style": instr
                        }
                    ]);
                }
            }
            let body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("gemini-2.5-flash-tts"),
                "store": false,
                "input": [
                    {
                        "type": "user_input",
                        "content": [text_part]
                    }
                ],
                "response_format": { "type": "audio" },
                "generation_config": {
                    "speech_config": [
                        { "voice": cfg.voice_id }
                    ]
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://generativelanguage.googleapis.com/v1beta/interactions".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Minimax => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            headers.insert("Content-Type".into(), "application/json".into());
            let mut body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("speech-02-hd"),
                "text": text,
                "stream": false,
                "output_format": "hex",
                "voice_setting": {
                    "voice_id": cfg.voice_id,
                    "speed": (cfg.speed * 100.0).round() / 100.0,
                    "vol": 1,
                    "pitch": cfg.pitch_steps
                },
                "audio_setting": {
                    "sample_rate": 32000,
                    "bitrate": 128000,
                    "format": "mp3",
                    "channel": 1
                }
            });
            match primary_lang.as_str() {
                "ja" => {
                    body["language_boost"] = serde_json::Value::String("Japanese".into());
                }
                "ko" => {
                    body["language_boost"] = serde_json::Value::String("Korean".into());
                }
                _ => {}
            }
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.minimax.cn/v1/t2a_v2".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Qwen => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            let host = match cfg.qwen_endpoint.as_ref().unwrap_or(&QwenEndpointMode::Domestic) {
                QwenEndpointMode::Domestic => "dashscope.aliyuncs.com".to_string(),
                QwenEndpointMode::International => "dashscope-intl.aliyuncs.com".to_string(),
                QwenEndpointMode::Workspace {
                    workspace_id,
                    region,
                } => format!("{workspace_id}.{region}.maas.aliyuncs.com"),
            };
            let run_task = serde_json::json!({
                "header": {
                    "action": "run-task",
                    "task_id": req_id,
                    "streaming": "duplex"
                },
                "payload": {
                    "task_group": "audio",
                    "task": "tts",
                    "function": "SpeechSynthesizer",
                    "model": cfg.model.as_deref().unwrap_or("cosyvoice-v2"),
                    "parameters": {
                        "text_type": "PlainText",
                        "voice": cfg.voice_id,
                        "format": "mp3",
                        "sample_rate": 24000,
                        "volume": cfg.volume_percent,
                        "rate": (cfg.speed * 100.0).round() / 100.0
                    },
                    "input": {}
                }
            });
            let continue_task = serde_json::json!({
                "header": {
                    "action": "continue-task",
                    "task_id": req_id,
                    "streaming": "duplex"
                },
                "payload": {
                    "input": {
                        "text": text
                    }
                }
            });
            let finish_task = serde_json::json!({
                "header": {
                    "action": "finish-task",
                    "task_id": req_id,
                    "streaming": "duplex"
                },
                "payload": {
                    "input": {}
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "wss".into(),
                method: "WS".into(),
                url: format!("wss://{host}/api-ws/v1/inference"),
                headers,
                body_json: None,
                ws_text_frames: vec![
                    serde_json::to_string(&run_task).unwrap(),
                    serde_json::to_string(&continue_task).unwrap(),
                    serde_json::to_string(&finish_task).unwrap(),
                ],
                allows_redirects: false,
            })
        }
        VoiceProvider::Doubao => {
            headers.insert("X-Api-Key".into(), api_key.into());
            headers.insert(
                "X-Api-Resource-Id".into(),
                cfg.model.as_deref().unwrap_or("seed-tts-2.0").into(),
            );
            headers.insert("X-Api-Request-Id".into(), req_id.into());
            headers.insert("Content-Type".into(), "application/json".into());

            let mut additions_obj = serde_json::json!({
                "explicit_language": primary_lang
            });
            if let Some(instr) = cfg.instructions.as_deref().map(str::trim) {
                if !instr.is_empty() {
                    additions_obj["context_texts"] = serde_json::json!([instr]);
                }
            }
            let additions_str = serde_json::to_string(&additions_obj).unwrap();
            let body = serde_json::json!({
                "req_params": {
                    "text": text,
                    "speaker": cfg.voice_id,
                    "additions": additions_str,
                    "audio_params": {
                        "format": "mp3",
                        "sample_rate": 24000,
                        "speech_rate": ((cfg.speed - 1.0) * 100.0).round() as i32,
                        "pitch_rate": cfg.pitch_steps
                    }
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://openspeech.bytedance.com/api/v3/tts/unidirectional".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Grok => {
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            headers.insert("Content-Type".into(), "application/json".into());
            let resolved_lang =
                resolve_grok_wire_language(&primary_lang, cfg.catalog_voice_language.as_deref());
            let mut body = serde_json::json!({
                "text": text,
                "voice_id": cfg.voice_id,
                "language": resolved_lang
            });
            if (cfg.speed - 1.0).abs() > 1e-4 {
                let clamped = ((cfg.speed.clamp(0.7, 1.5) as f64) * 100.0).round() / 100.0;
                body["speed"] = serde_json::json!(clamped);
            }
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.x.ai/v1/tts".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Mimo => {
            headers.insert("api-key".into(), api_key.into());
            headers.insert("Content-Type".into(), "application/json".into());
            let body = serde_json::json!({
                "model": cfg.model.as_deref().unwrap_or("mimo-v2.5-tts"),
                "messages": [
                    {
                        "role": "assistant",
                        "content": text
                    }
                ],
                "audio": {
                    "format": "mp3",
                    "voice": cfg.voice_id
                }
            });
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.xiaomimimo.com/v1/chat/completions".into(),
                headers,
                body_json: Some(body),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::Deepseek => {
            if !matches!(cfg.voice_id.as_str(), "stella" | "tide") {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Configuration,
                    "DeepSeek voice must be stella or tide",
                ));
            }
            headers.insert("Authorization".into(), format!("Bearer {api_key}"));
            headers.insert("Content-Type".into(), "application/json".into());
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "https".into(),
                method: "POST".into(),
                url: "https://api.deepseek.com/v1/tools/tts".into(),
                headers,
                body_json: Some(serde_json::json!({
                    "text": text,
                    "voice_id": cfg.voice_id,
                    "format": "pcm",
                    "filter_markdown": true
                })),
                ws_text_frames: Vec::new(),
                allows_redirects: false,
            })
        }
        VoiceProvider::EdgeTTS => {
            let clock = EdgeSecMsGecClock {
                skew_secs: cfg.edge_clock_skew_secs.unwrap_or(0.0),
            };
            let gec = clock.generate_sec_ms_gec(cfg.edge_now_unix_secs.unwrap_or(1_794_103_200.0));
            let url = format!(
                "wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1?TrustedClientToken={}&Sec-MS-GEC={}&Sec-MS-GEC-Version={}",
                EdgeSecMsGecClock::TRUSTED_CLIENT_TOKEN,
                gec,
                EdgeSecMsGecClock::SEC_MS_GEC_VERSION
            );
            let config_frame = "Path:speech.config\r\nContent-Type:application/json; charset=utf-8\r\n\r\n{\"context\":{\"synthesis\":{\"audio\":{\"metadataoptions\":{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}".to_string();
            let ssml = build_edge_ssml(
                &cfg.voice_id,
                &cfg.target_language,
                &text,
                cfg.speed,
                cfg.pitch_steps,
                cfg.volume_percent,
            );
            let ssml_frame = format!(
                "X-RequestId:{req_id}\r\nContent-Type:application/ssml+xml\r\nPath:ssml\r\n\r\n{ssml}"
            );
            Ok(ProviderWireSpec {
                provider: cfg.provider,
                transport_protocol: "wss".into(),
                method: "WS".into(),
                url,
                headers,
                body_json: None,
                ws_text_frames: vec![config_frame, ssml_frame],
                allows_redirects: false,
            })
        }
    }
}
