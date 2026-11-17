use serde::{Deserialize, Serialize};
use sonori_contract::SpeechErrorCode;
use sonori_macos_sys::sha256_hex_upper;

use crate::codec::SpeechSynthesisError;

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeSecMsGecClock {
    pub skew_secs: f64,
}

impl EdgeSecMsGecClock {
    pub const TRUSTED_CLIENT_TOKEN: &'static str = "6A5AA1D4EAFF4E9FB37E23D68491D6F4";
    pub const SEC_MS_GEC_VERSION: &'static str = "1-143.0.3650.75";
    pub const WIN_EPOCH_OFFSET_SECS: f64 = 11_644_473_600.0;

    pub fn new() -> Self {
        Self { skew_secs: 0.0 }
    }

    /// Computes Edge ReadAloud `Sec-MS-GEC` token: Windows epoch seconds rounded down to 300s,
    /// converted to 100ns ticks (`* 10_000_000`), concatenated with `TRUSTED_CLIENT_TOKEN`,
    /// and hashed with uppercase SHA-256.
    pub fn generate_sec_ms_gec(&self, now_unix_secs: f64) -> String {
        let mut ticks = now_unix_secs + self.skew_secs + Self::WIN_EPOCH_OFFSET_SECS;
        ticks -= ticks % 300.0;
        let win_ticks = (ticks * 10_000_000.0).round() as u128;
        let payload = format!("{win_ticks}{}", Self::TRUSTED_CLIENT_TOKEN);
        sha256_hex_upper(payload.as_bytes())
    }

    pub fn apply_server_date_header(
        &mut self,
        date_header: &str,
        client_now_unix_secs: f64,
    ) -> bool {
        let Some(server_secs) = parse_imf_fixdate_unix_secs(date_header) else {
            return false;
        };
        self.skew_secs = server_secs - client_now_unix_secs;
        true
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

fn parse_imf_fixdate_unix_secs(header: &str) -> Option<f64> {
    let trimmed = header.trim();
    let rest = if let Some((_, after_comma)) = trimmed.split_once(',') {
        after_comma.trim()
    } else {
        trimmed
    };
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: u32 = parts[0].parse().ok()?;
    let month: u32 = match parts[1].to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let year: i64 = parts[2].parse().ok()?;
    let time_parts: Vec<&str> = parts[3].split(':').collect();
    if time_parts.len() != 3 {
        return None;
    }
    let hour: i64 = time_parts[0].parse().ok()?;
    let minute: i64 = time_parts[1].parse().ok()?;
    let second: i64 = time_parts[2].parse().ok()?;
    if !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }

    let days_since_epoch = days_from_civil(year, month, day);
    let total_secs = days_since_epoch * 86_400 + hour * 3600 + minute * 60 + second;
    Some(total_secs as f64)
}

fn escape_xml_text(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        let code = ch as u32;
        if matches!(code, 0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F) {
            escaped.push(' ');
            continue;
        }
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

pub fn build_edge_ssml(
    voice_id: &str,
    lang: &str,
    text: &str,
    speed: f32,
    pitch_steps: i32,
    volume_percent: u8,
) -> String {
    let escaped_text = escape_xml_text(text);
    let escaped_voice = escape_xml_text(voice_id.trim());
    let rate_pct = ((speed - 1.0) * 100.0).round() as i32;
    let vol_delta = (volume_percent as i32) - 100;
    let raw_lang = if lang.trim().is_empty() {
        "en-US"
    } else {
        lang.trim()
    };
    let escaped_lang = escape_xml_text(raw_lang);
    format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='{escaped_lang}'><voice name='{escaped_voice}'><prosody pitch='{pitch_steps:+}Hz' rate='{rate_pct:+}%' volume='{vol_delta:+}%'>{escaped_text}</prosody></voice></speak>"
    )
}

pub fn extract_edge_ws_audio_payload(
    frame: &[u8],
) -> Result<Option<&[u8]>, SpeechSynthesisError> {
    if frame.len() < 2 {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "edge binary frame shorter than 2-byte header length",
        ));
    }
    let header_len = u16::from_be_bytes([frame[0], frame[1]]) as usize;
    if 2 + header_len > frame.len() {
        return Err(SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "edge binary frame header length exceeds frame size",
        ));
    }
    let header_str = std::str::from_utf8(&frame[2..2 + header_len]).map_err(|_| {
        SpeechSynthesisError::new(
            SpeechErrorCode::InvalidAudio,
            "edge binary frame header is not valid UTF-8",
        )
    })?;
    let is_audio_path = header_str
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("Path:audio"));
    if is_audio_path {
        Ok(Some(&frame[2 + header_len..]))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_edge_ssml_escapes_xml_injection_in_voice_id_lang_and_text() {
        let ssml = build_edge_ssml(
            "en-US-JennyNeural'><break time=\"5s\"/><x '",
            "en-US'\"&<>\x07",
            "Hello & <world> 'test' \"ok\"\x01",
            1.0,
            0,
            100,
        );
        assert!(
            ssml.contains("xml:lang='en-US&apos;&quot;&amp;&lt;&gt; '"),
            "xml:lang was not escaped: {ssml}"
        );
        assert!(
            ssml.contains("name='en-US-JennyNeural&apos;&gt;&lt;break time=&quot;5s&quot;/&gt;&lt;x &apos;'"),
            "voice name was not escaped: {ssml}"
        );
        assert!(
            ssml.contains(">Hello &amp; &lt;world&gt; &apos;test&apos; &quot;ok&quot; </prosody>"),
            "text was not escaped: {ssml}"
        );
        assert!(!ssml.contains("<break"));
    }
}
