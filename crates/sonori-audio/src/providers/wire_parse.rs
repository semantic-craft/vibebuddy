use sonori_contract::{SpeechErrorCode, VoiceProvider};

use crate::codec::{
    base64_decode, hex_decode, pcm16_from_wav, wrap_pcm16_as_wav, SpeechSynthesisError,
    SINGLE_CHUNK_MAX_AUDIO_BYTES,
};
use crate::providers::edge::extract_edge_ws_audio_payload;
use crate::providers::wire::ProviderWireResponse;

fn check_http_status(
    provider: VoiceProvider,
    http_status: u16,
    date_header: Option<&str>,
) -> Result<(), SpeechSynthesisError> {
    if http_status != 200 && http_status != 101 {
        let code = match http_status {
            401 | 403 => {
                if provider == VoiceProvider::EdgeTTS {
                    SpeechErrorCode::Rejected
                } else {
                    SpeechErrorCode::Credentials
                }
            }
            429 => SpeechErrorCode::RateLimited,
            402 => SpeechErrorCode::QuotaExceeded,
            408 | 504 => SpeechErrorCode::TimedOut,
            400 if provider == VoiceProvider::Deepseek => SpeechErrorCode::Rejected,
            400 | 404 | 422 => SpeechErrorCode::Configuration,
            _ => SpeechErrorCode::Transport,
        };
        return Err(SpeechSynthesisError::with_http(
            code,
            http_status,
            date_header.map(str::to_string),
            format!("HTTP status {http_status}"),
        ));
    }
    Ok(())
}

fn validate_direct_audio_len(len: usize) -> Result<(), SpeechSynthesisError> {
    if len == 0 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "empty audio response",
        ));
    }
    if len > SINGLE_CHUNK_MAX_AUDIO_BYTES {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::ExcessiveAudio,
            "audio exceeds 2MB chunk limit",
        ));
    }
    Ok(())
}

pub fn parse_provider_response_owned(
    provider: VoiceProvider,
    mut resp: ProviderWireResponse,
) -> Result<Vec<u8>, SpeechSynthesisError> {
    check_http_status(provider, resp.http_status, resp.date_header.as_deref())?;
    if matches!(provider, VoiceProvider::Openai | VoiceProvider::Grok) {
        if let Some(bytes) = resp.body_bytes.take() {
            validate_direct_audio_len(bytes.len())?;
            return Ok(bytes);
        }
    }
    parse_provider_response(provider, &resp)
}

pub fn parse_provider_response(
    provider: VoiceProvider,
    resp: &ProviderWireResponse,
) -> Result<Vec<u8>, SpeechSynthesisError> {
    check_http_status(provider, resp.http_status, resp.date_header.as_deref())?;

    match provider {
        VoiceProvider::Openai | VoiceProvider::Grok => {
            if let Some(bytes) = resp.body_bytes.as_deref() {
                validate_direct_audio_len(bytes.len())?;
                return Ok(bytes.to_vec());
            }
            let b64 = resp.body_base64.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing binary body")
            })?;
            let bytes = base64_decode(b64)?;
            validate_direct_audio_len(bytes.len())?;
            Ok(bytes)
        }
        VoiceProvider::Gemini => {
            let raw_json = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing Gemini JSON")
            })?;
            let val: serde_json::Value = serde_json::from_str(raw_json).map_err(|_| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "malformed Gemini JSON")
            })?;
            if val.get("refusal").is_some() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Rejected,
                    "Gemini interaction refused",
                ));
            }
            let status = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if status != "completed" {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Rejected,
                    format!("Gemini interaction status {status}"),
                ));
            }
            let outputs = val
                .get("outputs")
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    SpeechSynthesisError::new(
                        SpeechErrorCode::InvalidAudio,
                        "missing Gemini outputs",
                    )
                })?;

            let mut audio_b64: Option<&str> = None;
            for item in outputs {
                if item.get("type").and_then(|t| t.as_str()) == Some("refusal")
                    || item.get("refusal").is_some()
                {
                    return Err(SpeechSynthesisError::new(
                        SpeechErrorCode::Rejected,
                        "Gemini output refused",
                    ));
                }
                if let Some(content_arr) = item.get("content").and_then(|c| c.as_array()) {
                    for part in content_arr {
                        if part.get("type").and_then(|t| t.as_str()) == Some("refusal")
                            || part.get("refusal").is_some()
                        {
                            return Err(SpeechSynthesisError::new(
                                SpeechErrorCode::Rejected,
                                "Gemini content part refused",
                            ));
                        }
                        let mime = part
                            .get("mime_type")
                            .or_else(|| part.get("mimeType"))
                            .and_then(|m| m.as_str())
                            .unwrap_or("audio/wav");
                        if mime == "audio/wav" {
                            if let Some(d) = part.get("data").and_then(|d| d.as_str()) {
                                audio_b64 = Some(d);
                            }
                        }
                    }
                } else if let Some(d) = item.get("data").and_then(|d| d.as_str()) {
                    audio_b64 = Some(d);
                }
            }

            let b64 = audio_b64.ok_or_else(|| {
                SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "Gemini completed without audio/wav data",
                )
            })?;
            let wav_bytes = base64_decode(b64)?;
            let _ = pcm16_from_wav(&wav_bytes)?;
            Ok(wav_bytes)
        }
        VoiceProvider::Minimax => {
            let raw_json = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiniMax JSON")
            })?;
            let val: serde_json::Value = serde_json::from_str(raw_json).map_err(|_| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "malformed MiniMax JSON")
            })?;
            let status_code = val
                .get("base_resp")
                .and_then(|b| b.get("status_code"))
                .and_then(|c| c.as_i64())
                .unwrap_or(-1);
            if status_code != 0 {
                let code = match status_code {
                    1001 => SpeechErrorCode::TimedOut,
                    1002 | 1039 | 1041 | 2045 => SpeechErrorCode::RateLimited,
                    1008 | 2056 => SpeechErrorCode::QuotaExceeded,
                    1042 | 2013 | 20132 | 2042 => SpeechErrorCode::Configuration,
                    1004 | 2049 => SpeechErrorCode::Rejected,
                    _ => SpeechErrorCode::Transport,
                };
                return Err(SpeechSynthesisError::new(
                    code,
                    format!("MiniMax status_code {status_code}"),
                ));
            }
            let data = val.get("data").ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiniMax data")
            })?;
            let data_status = data.get("status").and_then(|s| s.as_i64()).unwrap_or(0);
            if data_status != 2 {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    format!("MiniMax data.status {data_status} != 2"),
                ));
            }
            let hex_audio = data.get("audio").and_then(|a| a.as_str()).ok_or_else(|| {
                SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "missing MiniMax hex audio",
                )
            })?;
            let bytes = hex_decode(hex_audio)?;
            if bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::ExcessiveAudio,
                    "MiniMax audio exceeds 2MB limit",
                ));
            }
            Ok(bytes)
        }
        VoiceProvider::Qwen => {
            let mut saw_finished = false;
            for ev in &resp.ws_text_events {
                if ev.contains("task-failed") {
                    return Err(SpeechSynthesisError::new(
                        SpeechErrorCode::Rejected,
                        "Qwen WebSocket task-failed",
                    ));
                }
                if ev.contains("task-finished") {
                    saw_finished = true;
                }
            }
            if !saw_finished {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::StreamInterrupted,
                    "Qwen WebSocket closed before task-finished",
                ));
            }
            let mut out = Vec::new();
            if !resp.ws_binary_frames.is_empty() {
                let cap = resp
                    .ws_binary_frames
                    .iter()
                    .map(Vec::len)
                    .fold(0usize, usize::saturating_add)
                    .min(SINGLE_CHUNK_MAX_AUDIO_BYTES);
                out.reserve(cap);
                for frame in &resp.ws_binary_frames {
                    if out.len().saturating_add(frame.len()) > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                        return Err(SpeechSynthesisError::new(
                            SpeechErrorCode::ExcessiveAudio,
                            "Qwen chunk exceeds 2MB limit",
                        ));
                    }
                    out.extend_from_slice(frame);
                }
            } else {
                for frame_b64 in &resp.ws_binary_frames_base64 {
                    let decoded = base64_decode(frame_b64)?;
                    out.extend_from_slice(&decoded);
                    if out.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                        return Err(SpeechSynthesisError::new(
                            SpeechErrorCode::ExcessiveAudio,
                            "Qwen chunk exceeds 2MB limit",
                        ));
                    }
                }
            }
            if out.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "Qwen finished with 0 audio bytes",
                ));
            }
            Ok(out)
        }
        VoiceProvider::Doubao => {
            let raw_ndjson = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing Doubao NDJSON")
            })?;
            let mut out = Vec::new();
            for line in raw_ndjson.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let val: serde_json::Value = serde_json::from_str(trimmed).map_err(|_| {
                    SpeechSynthesisError::new(
                        SpeechErrorCode::InvalidAudio,
                        "malformed Doubao NDJSON line",
                    )
                })?;
                let code = val.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
                if code == 0 || (20_000_000..30_000_000).contains(&code) {
                    if let Some(b64) = val.get("data").and_then(|d| d.as_str()) {
                        if !b64.trim().is_empty() {
                            let chunk = base64_decode(b64)?;
                            out.extend_from_slice(&chunk);
                            if out.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                                return Err(SpeechSynthesisError::new(
                                    SpeechErrorCode::ExcessiveAudio,
                                    "Doubao chunk exceeds 2MB limit",
                                ));
                            }
                        }
                    }
                } else {
                    let mapped = match code {
                        401 | 403 => SpeechErrorCode::Rejected,
                        429 => SpeechErrorCode::RateLimited,
                        _ => SpeechErrorCode::Transport,
                    };
                    return Err(SpeechSynthesisError::new(
                        mapped,
                        format!("Doubao NDJSON error code {code}"),
                    ));
                }
            }
            if out.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "Doubao NDJSON yielded 0 audio bytes",
                ));
            }
            Ok(out)
        }
        VoiceProvider::Mimo => {
            let raw_json = resp.body_text.as_deref().ok_or_else(|| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiMo JSON")
            })?;
            let val: serde_json::Value = serde_json::from_str(raw_json).map_err(|_| {
                SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "malformed MiMo JSON")
            })?;
            let choice = val
                .get("choices")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "missing MiMo choice")
                })?;
            let finish_reason = choice
                .get("finish_reason")
                .and_then(|r| r.as_str())
                .unwrap_or("");
            if matches!(finish_reason, "content_filter" | "safety" | "refusal") {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Rejected,
                    format!("MiMo finish_reason {finish_reason}"),
                ));
            }
            if finish_reason != "stop" {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    format!("MiMo unexpected finish_reason {finish_reason}"),
                ));
            }
            let audio_b64 = choice
                .get("message")
                .and_then(|m| m.get("audio"))
                .and_then(|a| a.get("data"))
                .and_then(|d| d.as_str())
                .ok_or_else(|| {
                    SpeechSynthesisError::new(
                        SpeechErrorCode::InvalidAudio,
                        "missing MiMo message.audio.data",
                    )
                })?;
            let bytes = base64_decode(audio_b64)?;
            if bytes.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "empty MiMo audio payload",
                ));
            }
            if bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::ExcessiveAudio,
                    "MiMo audio exceeds 2MB limit",
                ));
            }
            Ok(bytes)
        }
        VoiceProvider::EdgeTTS => {
            let saw_turn_end = resp
                .ws_text_events
                .iter()
                .any(|ev| ev.contains("Path:turn.end"));
            if !saw_turn_end {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::StreamInterrupted,
                    "EdgeTTS WebSocket closed before Path:turn.end",
                ));
            }
            let mut out = Vec::new();
            if !resp.ws_binary_frames.is_empty() {
                for raw_frame in &resp.ws_binary_frames {
                    if let Some(audio_slice) = extract_edge_ws_audio_payload(raw_frame)? {
                        if out.len().saturating_add(audio_slice.len())
                            > SINGLE_CHUNK_MAX_AUDIO_BYTES
                        {
                            return Err(SpeechSynthesisError::new(
                                SpeechErrorCode::ExcessiveAudio,
                                "EdgeTTS chunk exceeds 2MB limit",
                            ));
                        }
                        out.extend_from_slice(audio_slice);
                    }
                }
            } else {
                for frame_b64 in &resp.ws_binary_frames_base64 {
                    let raw_frame = base64_decode(frame_b64)?;
                    if let Some(audio_slice) = extract_edge_ws_audio_payload(&raw_frame)? {
                        out.extend_from_slice(audio_slice);
                        if out.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                            return Err(SpeechSynthesisError::new(
                                SpeechErrorCode::ExcessiveAudio,
                                "EdgeTTS chunk exceeds 2MB limit",
                            ));
                        }
                    }
                }
            }
            if out.is_empty() {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "EdgeTTS turn completed with 0 audio bytes",
                ));
            }
            Ok(out)
        }
        VoiceProvider::Deepseek => {
            let decoded;
            let bytes: &[u8] = if let Some(raw) = resp.body_bytes.as_deref() {
                raw
            } else if let Some(b64) = resp.body_base64.as_deref() {
                decoded = base64_decode(b64)?;
                &decoded
            } else {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "missing DeepSeek PCM",
                ));
            };
            if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "DeepSeek PCM must be non-empty 16-bit aligned",
                ));
            }
            if bytes.len() + 44 > SINGLE_CHUNK_MAX_AUDIO_BYTES {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::ExcessiveAudio,
                    "DeepSeek audio exceeds chunk limit",
                ));
            }
            let samples: Vec<i16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| i16::from_le_bytes([p[0], p[1]]))
                .collect();
            Ok(wrap_pcm16_as_wav(&samples, 24_000))
        }
    }
}
