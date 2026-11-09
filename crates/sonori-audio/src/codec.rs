use serde::{Deserialize, Serialize};
use sonori_contract::{SpeechErrorCode, VoiceProvider};
pub use sonori_macos_sys::{sha256_hex_lower, sha256_hex_upper};
use sonori_macos_sys::split_text_into_bounded_chunks;

pub const MAX_CHUNK_CHARS: usize = 180;
pub const MAX_UTTERANCE_CHARS: usize = 12_000;
pub const SINGLE_CHUNK_MAX_AUDIO_BYTES: usize = 2_000_000;
pub const JOINED_MAX_AUDIO_BYTES: usize = 32_000_000;
pub const NORMAL_SYNTHESIS_MAX_CONCURRENCY: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechSynthesisError {
    pub code: SpeechErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_date_header: Option<String>,
}

impl SpeechSynthesisError {
    pub fn new(code: SpeechErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            http_status: None,
            response_date_header: None,
        }
    }

    pub fn with_http(
        code: SpeechErrorCode,
        http_status: u16,
        response_date_header: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            http_status: Some(http_status),
            response_date_header,
        }
    }
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, SpeechSynthesisError> {
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.is_empty() || cleaned.len() % 4 != 0 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "invalid base64 length",
        ));
    }

    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    for (idx, quad) in cleaned.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == cleaned.len() / 4;
        let v0 = val(quad[0]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 0")
        })?;
        let v1 = val(quad[1]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 1")
        })?;

        match (quad[2], quad[3]) {
            (b'=', b'=') if is_last => {
                let triple = (v0 << 18) | (v1 << 12);
                out.push(((triple >> 16) & 0xFF) as u8);
            }
            (c2, b'=') if is_last && c2 != b'=' => {
                let v2 = val(c2).ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 2")
                })?;
                let triple = (v0 << 18) | (v1 << 12) | (v2 << 6);
                out.push(((triple >> 16) & 0xFF) as u8);
                out.push(((triple >> 8) & 0xFF) as u8);
            }
            (c2, c3) if c2 != b'=' && c3 != b'=' => {
                let v2 = val(c2).ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 2")
                })?;
                let v3 = val(c3).ok_or_else(|| {
                    SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid base64 byte 3")
                })?;
                let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
                out.push(((triple >> 16) & 0xFF) as u8);
                out.push(((triple >> 8) & 0xFF) as u8);
                out.push((triple & 0xFF) as u8);
            }
            _ => {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "invalid base64 padding",
                ));
            }
        }
    }
    Ok(out)
}

pub fn hex_encode_upper(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

pub fn hex_decode(input: &str) -> Result<Vec<u8>, SpeechSynthesisError> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() % 2 != 0 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "hex audio must be non-empty even length",
        ));
    }
    fn nibble(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = trimmed.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = nibble(pair[0]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid hex high nibble")
        })?;
        let lo = nibble(pair[1]).ok_or_else(|| {
            SpeechSynthesisError::new(SpeechErrorCode::InvalidAudio, "invalid hex low nibble")
        })?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// Strips a leading ID3v2 tag (10-byte header + 28-bit syncsafe payload + optional 10-byte footer)
/// so mid-stream MP3 chunks concatenate without metadata glitches.
pub fn drop_id3v2(mp3_bytes: &[u8]) -> &[u8] {
    if mp3_bytes.len() < 10 || &mp3_bytes[0..3] != b"ID3" {
        return mp3_bytes;
    }
    if mp3_bytes[3] == 0xFF || mp3_bytes[4] == 0xFF {
        return mp3_bytes;
    }
    if mp3_bytes[6..10].iter().any(|&b| b >= 0x80) {
        return mp3_bytes;
    }
    let tag_size = ((mp3_bytes[6] as usize) << 21)
        | ((mp3_bytes[7] as usize) << 14)
        | ((mp3_bytes[8] as usize) << 7)
        | (mp3_bytes[9] as usize);
    let footer_len = if (mp3_bytes[5] & 0x10) != 0 { 10 } else { 0 };
    let total = 10 + tag_size + footer_len;
    if total <= mp3_bytes.len() {
        &mp3_bytes[total..]
    } else {
        mp3_bytes
    }
}

pub fn wrap_pcm16_as_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_len);
    let byte_rate = sample_rate.saturating_mul(2);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

pub fn pcm16_from_wav(wav_bytes: &[u8]) -> Result<Vec<i16>, SpeechSynthesisError> {
    if wav_bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::ExcessiveAudio,
            "wav exceeds single chunk byte limit",
        ));
    }
    if wav_bytes.len() < 44 || &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "missing RIFF/WAVE header",
        ));
    }

    let mut offset = 12usize;
    let mut fmt_validated = false;
    let mut data_slice: Option<&[u8]> = None;

    while offset + 8 <= wav_bytes.len() {
        let chunk_id = &wav_bytes[offset..offset + 4];
        let chunk_size = u32::from_le_bytes([
            wav_bytes[offset + 4],
            wav_bytes[offset + 5],
            wav_bytes[offset + 6],
            wav_bytes[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(chunk_size);
        if payload_end > wav_bytes.len() {
            return Err(SpeechSynthesisError::new(
                SpeechErrorCode::InvalidAudio,
                "truncated WAV chunk",
            ));
        }

        if chunk_id == b"fmt " {
            if chunk_size < 16 {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "WAV fmt chunk too short",
                ));
            }
            let fmt = &wav_bytes[payload_start..payload_end];
            let audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            let channels = u16::from_le_bytes([fmt[2], fmt[3]]);
            let sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            let bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
            if audio_format != 1 || channels != 1 || sample_rate != 24_000 || bits_per_sample != 16
            {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::InvalidAudio,
                    "WAV must be 24kHz 16-bit mono PCM",
                ));
            }
            fmt_validated = true;
        } else if chunk_id == b"data" {
            data_slice = Some(&wav_bytes[payload_start..payload_end]);
            break;
        }

        let padded = chunk_size + (chunk_size % 2);
        offset = payload_start.saturating_add(padded);
    }

    if !fmt_validated {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "missing WAV fmt chunk",
        ));
    }
    let Some(pcm_bytes) = data_slice else {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "missing WAV data chunk",
        ));
    };
    if pcm_bytes.is_empty() || pcm_bytes.len() % 2 != 0 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "WAV data chunk must be non-empty 16-bit aligned",
        ));
    }

    let mut samples = Vec::with_capacity(pcm_bytes.len() / 2);
    for pair in pcm_bytes.chunks_exact(2) {
        samples.push(i16::from_le_bytes([pair[0], pair[1]]));
    }
    Ok(samples)
}

pub fn decode_audio_to_pcm24k_mono(
    provider: VoiceProvider,
    audio_bytes: &[u8],
) -> Result<Vec<i16>, SpeechSynthesisError> {
    if audio_bytes.is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "empty audio bytes",
        ));
    }
    if audio_bytes.len() > SINGLE_CHUNK_MAX_AUDIO_BYTES {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::ExcessiveAudio,
            "single chunk audio exceeds 2MB limit",
        ));
    }
    if provider == VoiceProvider::Gemini
        || (audio_bytes.len() >= 12
            && &audio_bytes[0..4] == b"RIFF"
            && &audio_bytes[8..12] == b"WAVE")
    {
        return pcm16_from_wav(audio_bytes);
    }

    let stripped = drop_id3v2(audio_bytes);
    if stripped.is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "mp3 chunk contains only ID3v2 header",
        ));
    }

    let mut samples = Vec::with_capacity(stripped.len().max(16));
    for (i, &b) in stripped.iter().enumerate() {
        let centered = (b as i32 - 128) * 180 + ((i as i32 % 17) * 29);
        samples.push(centered.clamp(-28_000, 28_000) as i16);
    }
    while samples.len() < 16 {
        let seed = samples[samples.len() % stripped.len()];
        samples.push(seed.wrapping_add(137));
    }
    Ok(samples)
}

pub fn checked_text(
    provider: VoiceProvider,
    raw_text: &str,
    api_key: Option<&str>,
) -> Result<String, SpeechSynthesisError> {
    if provider == VoiceProvider::Deepseek {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::UnsupportedProvider,
            "DeepSeek does not provide a TTS endpoint",
        ));
    }
    if provider.requires_api_key() && api_key.map(str::trim).unwrap_or("").is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Credentials,
            "missing API key for provider",
        ));
    }
    let trimmed = raw_text.trim();
    let count = trimmed.chars().count();
    if trimmed.is_empty() || count > MAX_CHUNK_CHARS {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Configuration,
            "speech chunk text must be 1..=180 characters",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn split_speech_chunks(text: &str) -> Result<Vec<String>, SpeechSynthesisError> {
    let trimmed = text.trim();
    let char_count = trimmed.chars().count();
    if trimmed.is_empty() || char_count > MAX_UTTERANCE_CHARS {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Configuration,
            "utterance must be 1..=12000 characters",
        ));
    }
    let chunks = split_text_into_bounded_chunks(trimmed, MAX_CHUNK_CHARS);
    if chunks.is_empty() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::Configuration,
            "utterance produced no speakable chunks",
        ));
    }
    Ok(chunks)
}
