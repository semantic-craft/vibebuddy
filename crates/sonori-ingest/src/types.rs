use serde::{Deserialize, Serialize};
use sonori_contract::IngestEvent;
use std::fs;
use std::path::{Component, Path};

pub const MAX_HOOK_PAYLOAD_BYTES: usize = 512 * 1024;
pub const MAX_HOOK_HEADER_BYTES: usize = 8 * 1024;
pub const MAX_HOOK_WIRE_BYTES: usize = MAX_HOOK_PAYLOAD_BYTES + MAX_HOOK_HEADER_BYTES;
pub const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_SESSION_ID_BYTES: usize = 512;
pub const MAX_TURN_ID_BYTES: usize = 1024;
pub const MAX_ANTIGRAVITY_TAIL_BYTES: usize = 1024 * 1024;
pub const MAX_DSH_FRAME_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_GROK_BOT_BLOB_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_HERDR_LINE_BYTES: usize = 1024 * 1024;

pub trait SourceDecoder {
    fn platform_id(&self) -> &'static str;
    fn decode_payload(
        &self,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlatformId {
    Cindy,
    ClaudeCode,
    Codex,
    DeepSeekHarness,
    Antigravity,
    GrokBuild,
    ZCode,
    GrokBot,
    Herdr,
}

impl PlatformId {
    pub const ALL: [Self; 9] = [
        Self::Cindy,
        Self::ClaudeCode,
        Self::Codex,
        Self::DeepSeekHarness,
        Self::Antigravity,
        Self::GrokBuild,
        Self::ZCode,
        Self::GrokBot,
        Self::Herdr,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cindy => "cindy",
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::DeepSeekHarness => "deepseek-harness",
            Self::Antigravity => "antigravity",
            Self::GrokBuild => "grok-build",
            Self::ZCode => "zcode",
            Self::GrokBot => "grok-bot",
            Self::Herdr => "herdr",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "cindy" => Some(Self::Cindy),
            "claude-code" => Some(Self::ClaudeCode),
            "codex" => Some(Self::Codex),
            "deepseek-harness" => Some(Self::DeepSeekHarness),
            "antigravity" => Some(Self::Antigravity),
            "grok-build" => Some(Self::GrokBuild),
            "zcode" => Some(Self::ZCode),
            "grok-bot" => Some(Self::GrokBot),
            "herdr" => Some(Self::Herdr),
            _ => None,
        }
    }

    pub fn account_scope(self, local_scope: &str) -> String {
        if self == Self::Codex {
            format!("{local_scope}:codex-rollout")
        } else {
            format!("{local_scope}:{}", self.as_str())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]

pub enum AntigravityRejection {
    ConversationMissing,
    ConversationMalformed,
    TranscriptMissing,
    TranscriptNotAbsolute,
    TranscriptOutsideGemini,
    TranscriptOutsideAntigravity,
    TranscriptNotLog,
    TranscriptOtherConversation,
}

impl AntigravityRejection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ConversationMissing => "conversationMissing",
            Self::ConversationMalformed => "conversationMalformed",
            Self::TranscriptMissing => "transcriptMissing",
            Self::TranscriptNotAbsolute => "transcriptNotAbsolute",
            Self::TranscriptOutsideGemini => "transcriptOutsideGemini",
            Self::TranscriptOutsideAntigravity => "transcriptOutsideAntigravity",
            Self::TranscriptNotLog => "transcriptNotLog",
            Self::TranscriptOtherConversation => "transcriptOtherConversation",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::ConversationMissing => "载荷顶层没有 conversationId",
            Self::ConversationMalformed => "conversationId 不是会话编号",
            Self::TranscriptMissing => "载荷顶层没有 transcriptPath",
            Self::TranscriptNotAbsolute => "transcriptPath 不是绝对路径",
            Self::TranscriptOutsideGemini => "transcriptPath 不在 ~/.gemini 下",
            Self::TranscriptOutsideAntigravity => "transcriptPath 不在 ~/.gemini/antigravity… 下",
            Self::TranscriptNotLog => {
                "transcriptPath 不是 brain/<会话>/.system_generated/logs/ 下的 transcript.jsonl 或 transcript_full.jsonl"
            }
            Self::TranscriptOtherConversation => "transcriptPath 属于另一个会话",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", content = "detail", rename_all = "camelCase")]
pub enum IngestError {
    PayloadTooLarge,
    InvalidJson,
    UnsupportedPlatform,
    RetiredHttpTransport,
    MissingCompletion,
    InvalidSchema(&'static str),
    Antigravity(AntigravityRejection),
    ZstdInvalidFrame(&'static str),
    ZstdUnsupportedFrame(&'static str),
    ZstdInvalidBlock,
    ZstdFrameTooLarge,
    DshUnsupportedVersion,
    DshTooManySessions,
    DshLineTooLarge,
    Conflict,
}

impl IngestError {
    pub fn as_message(&self) -> String {
        match self {
            Self::PayloadTooLarge => "payload_too_large".to_string(),
            Self::InvalidJson => "invalid_json".to_string(),
            Self::UnsupportedPlatform => "unsupported_platform".to_string(),
            Self::RetiredHttpTransport => "retired_http_transport".to_string(),
            Self::MissingCompletion => "missing_completion".to_string(),
            Self::InvalidSchema(msg) => format!("invalid_schema:{msg}"),
            Self::Antigravity(rej) => format!("antigravity:{}", rej.as_str()),
            Self::ZstdInvalidFrame(msg) => format!("zstd_invalid_frame:{msg}"),
            Self::ZstdUnsupportedFrame(msg) => format!("zstd_unsupported_frame:{msg}"),
            Self::ZstdInvalidBlock => "zstd_invalid_block".to_string(),
            Self::ZstdFrameTooLarge => "zstd_frame_too_large".to_string(),
            Self::DshUnsupportedVersion => "dsh_unsupported_version".to_string(),
            Self::DshTooManySessions => "dsh_too_many_sessions".to_string(),
            Self::DshLineTooLarge => "dsh_line_too_large".to_string(),
            Self::Conflict => "conflict".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeDecision {
    Emitted(Vec<IngestEvent>),
    Ignored(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum HookStatus {
    Ok = 200,
    Created = 201,
    Accepted = 202,
    BadRequest = 400,
    Unauthorized = 401,
    Forbidden = 403,
    NotFound = 404,
    MethodNotAllowed = 405,
    Conflict = 409,
    Gone = 410,
    LengthRequired = 411,
    PayloadTooLarge = 413,
    UnprocessableContent = 422,
    RequestHeaderFieldsTooLarge = 431,
}

impl HookStatus {
    pub fn code(self) -> u16 {
        self as u16
    }

    pub fn reason_phrase(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Created => "Created",
            Self::Accepted => "Accepted",
            Self::BadRequest => "Bad Request",
            Self::Unauthorized => "Unauthorized",
            Self::Forbidden => "Forbidden",
            Self::NotFound => "Not Found",
            Self::MethodNotAllowed => "Method Not Allowed",
            Self::Conflict => "Conflict",
            Self::Gone => "Gone",
            Self::LengthRequired => "Length Required",
            Self::PayloadTooLarge => "Payload Too Large",
            Self::UnprocessableContent => "Unprocessable Content",
            Self::RequestHeaderFieldsTooLarge => "Request Header Fields Too Large",
        }
    }

    pub fn to_http_wire(self) -> Vec<u8> {
        format!(
            "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
            self.code(),
            self.reason_phrase()
        )
        .into_bytes()
    }
}


pub fn sha256_digest(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(input.len() + 72);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while (padded.len() + 8) % 64 != 0 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(input: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256_digest(input);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn base32_decode_utf8(encoded: &str) -> Option<String> {
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut out = Vec::with_capacity((encoded.len() * 5) / 8);
    for byte in encoded.bytes() {
        if byte == b'=' {
            continue;
        }
        let digit = match byte.to_ascii_uppercase() {
            b'A'..=b'Z' => (byte.to_ascii_uppercase() - b'A') as u32,
            b'2'..=b'7' => (byte - b'2' + 26) as u32,
            _ => return None,
        };
        acc = (acc << 5) | digit;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn base32_encode_lower(text: &str) -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut out = String::with_capacity((text.len() * 8 + 4) / 5);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in text.as_bytes() {
        buffer = (buffer << 8) | (byte as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((buffer >> bits) & 31) as usize;
            out.push(ALPHABET[idx] as char);
            buffer &= (1 << bits) - 1;
        }
    }
    if bits > 0 {
        let idx = ((buffer << (5 - bits)) & 31) as usize;
        out.push(ALPHABET[idx] as char);
    }
    out
}

pub fn parse_iso8601_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 20 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b't') {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let minute: i64 = s.get(14..16)?.parse().ok()?;
    let second: i64 = s.get(17..19)?.parse().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=60).contains(&second) {
        return None;
    }
    let max_day = days_in_month(year, month);
    if day > max_day {
        return None;
    }

    let mut rest = &s[19..];
    let mut millis: i64 = 0;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let frac_len = after_dot
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if frac_len == 0 {
            return None;
        }
        let frac_str = &after_dot[..frac_len];
        let mut ms_acc: i64 = 0;
        for i in 0..3 {
            ms_acc *= 10;
            if let Some(&d) = frac_str.as_bytes().get(i) {
                ms_acc += (d - b'0') as i64;
            }
        }
        millis = ms_acc;
        rest = &after_dot[frac_len..];
    }

    let offset_secs: i64 = if rest == "Z" || rest == "z" {
        0
    } else if rest.len() == 6 && (rest.starts_with('+') || rest.starts_with('-')) {
        if rest.as_bytes()[3] != b':' {
            return None;
        }
        let sign: i64 = if rest.starts_with('+') { 1 } else { -1 };
        let off_h: i64 = rest.get(1..3)?.parse().ok()?;
        let off_m: i64 = rest.get(4..6)?.parse().ok()?;
        if !(0..=23).contains(&off_h) || !(0..=59).contains(&off_m) {
            return None;
        }
        sign * (off_h * 3600 + off_m * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hour * 3600 + minute * 60 + second - offset_secs;
    Some(secs * 1000 + millis)
}

pub fn parse_iso8601_secs(raw: &str) -> Option<i64> {
    parse_iso8601_ms(raw).map(|ms| ms.div_euclid(1000))
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn default_opening_line(_native_id: &str) -> String {
    "收到，开始处理。".to_string()
}


pub fn has_symlink_component(home: &Path, target: &Path) -> bool {
    if !target.starts_with(home) {
        return true;
    }
    if let Ok(meta) = fs::symlink_metadata(home) {
        if meta.file_type().is_symlink() {
            return true;
        }
    }
    let rel = match target.strip_prefix(home) {
        Ok(r) => r,
        Err(_) => return true,
    };
    let mut cur = home.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => {
                cur.push(part);
                if let Ok(meta) = fs::symlink_metadata(&cur) {
                    if meta.file_type().is_symlink() {
                        return true;
                    }
                }
            }
            Component::CurDir => {}
            _ => return true,
        }
    }
    false
}
