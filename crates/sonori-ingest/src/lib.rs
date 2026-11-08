//! Boundary adapters for 9 agent platforms (`/hook` HTTP, DSH V4 zstd, Grok Bot cache, Herdr socket).
//! Parses untrusted bytes into `sonori_contract::IngestEvent`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sonori_contract::{canonical_platforms, IngestEvent, SourcePreferences, SpeakerIdentity};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

pub const OPENCODE_RETIRED_PLUGIN_DIGESTS: [&str; 2] = [
    "0c5e94d7aef385bca924e2b98db2d581d21227ed886bac043b9f3345cb74afc6",
    "b3a4844c01ef40d82fd3b0e0defe63c1c2918550c15dc397005e24020676d752",
];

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
#[serde(rename_all = "kebab-case")]
pub enum LegacyPlatformId {
    Gemini,
    Cursor,
    OpenCode,
}

impl LegacyPlatformId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Cursor => "cursor",
            Self::OpenCode => "opencode",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "gemini" => Some(Self::Gemini),
            "cursor" => Some(Self::Cursor),
            "opencode" => Some(Self::OpenCode),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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

pub fn scan_zstd_frame_end(buf: &[u8], offset: usize) -> Result<Option<usize>, IngestError> {
    if offset + 5 > buf.len() {
        return Ok(None);
    }
    let magic = u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ]);
    if magic != 0xFD2F_B528 {
        return Err(IngestError::ZstdInvalidFrame("bad_magic"));
    }
    let d = buf[offset + 4];
    if (d & 0x18) != 0 || (d & 0x03) != 0 {
        return Err(IngestError::ZstdUnsupportedFrame(
            "dictionary_or_reserved_bit",
        ));
    }
    let single = (d & 32) != 0;
    let flag = (d >> 6) & 3;
    let fcs_bytes = match flag {
        0 => {
            if single {
                1
            } else {
                0
            }
        }
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let mut p = offset + 5 + if single { 0 } else { 1 } + fcs_bytes;
    if p > buf.len() {
        return Ok(None);
    }
    loop {
        if p + 3 > buf.len() {
            return Ok(None);
        }
        let v = (buf[p] as usize) | ((buf[p + 1] as usize) << 8) | ((buf[p + 2] as usize) << 16);
        let last = (v & 1) != 0;
        let kind = (v >> 1) & 3;
        if kind == 3 {
            return Err(IngestError::ZstdInvalidBlock);
        }
        let block_len = if kind == 1 { 1 } else { v >> 3 };
        p = p.saturating_add(3).saturating_add(block_len);
        if p - offset > MAX_DSH_FRAME_BYTES {
            return Err(IngestError::ZstdFrameTooLarge);
        }
        if p > buf.len() {
            return Ok(None);
        }
        if last {
            break;
        }
    }
    if (d & 4) != 0 {
        p = p.saturating_add(4);
    }
    if p - offset > MAX_DSH_FRAME_BYTES {
        return Err(IngestError::ZstdFrameTooLarge);
    }
    if p <= buf.len() {
        Ok(Some(p))
    } else {
        Ok(None)
    }
}

pub fn encode_zstd_raw_frame(payload: &[u8], with_checksum: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 16);
    out.extend_from_slice(&0xFD2F_B528u32.to_le_bytes());
    let d: u8 = if with_checksum { 0x20 | 0x04 } else { 0x20 };
    let flag: u8 = if payload.len() <= 255 {
        0
    } else if payload.len() <= 65535 + 256 {
        1 << 6
    } else {
        2 << 6
    };
    out.push(d | flag);
    match flag >> 6 {
        0 => out.push(payload.len() as u8),
        1 => {
            let val = (payload.len() - 256) as u16;
            out.extend_from_slice(&val.to_le_bytes());
        }
        _ => {
            let val = payload.len() as u32;
            out.extend_from_slice(&val.to_le_bytes());
        }
    }
    if payload.is_empty() {
        out.extend_from_slice(&[1, 0, 0]);
    } else {
        let mut offset = 0;
        while offset < payload.len() {
            let chunk_len = (payload.len() - offset).min(128 * 1024);
            let is_last = offset + chunk_len == payload.len();
            let header: u32 = ((chunk_len as u32) << 3) | if is_last { 1 } else { 0 };
            out.push((header & 0xff) as u8);
            out.push(((header >> 8) & 0xff) as u8);
            out.push(((header >> 16) & 0xff) as u8);
            out.extend_from_slice(&payload[offset..offset + chunk_len]);
            offset += chunk_len;
        }
    }
    if with_checksum {
        out.extend_from_slice(&[0, 0, 0, 0]);
    }
    out
}

pub fn encode_zstd_rle_frame(byte: u8, repeat: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(&0xFD2F_B528u32.to_le_bytes());
    out.push(0x20 | (2 << 6));
    out.extend_from_slice(&(repeat as u32).to_le_bytes());
    let header: u32 = ((repeat as u32) << 3) | (1 << 1) | 1;
    out.push((header & 0xff) as u8);
    out.push(((header >> 8) & 0xff) as u8);
    out.push(((header >> 16) & 0xff) as u8);
    out.push(byte);
    out
}

pub fn decompress_zstd_frame(frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    if frame.len() > MAX_DSH_FRAME_BYTES {
        return Err(IngestError::ZstdFrameTooLarge);
    }
    let end = scan_zstd_frame_end(frame, 0)?.ok_or(IngestError::ZstdInvalidFrame("incomplete"))?;
    if end != frame.len() {
        return Err(IngestError::ZstdInvalidFrame("trailing_bytes"));
    }
    let d = frame[4];
    let single = (d & 32) != 0;
    let flag = (d >> 6) & 3;
    let fcs_bytes = match flag {
        0 => {
            if single {
                1
            } else {
                0
            }
        }
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let mut p = 5 + if single { 0 } else { 1 } + fcs_bytes;
    let mut out = Vec::new();
    let mut saw_compressed_block = false;
    loop {
        let v =
            (frame[p] as usize) | ((frame[p + 1] as usize) << 8) | ((frame[p + 2] as usize) << 16);
        let last = (v & 1) != 0;
        let kind = (v >> 1) & 3;
        let size = v >> 3;
        p += 3;
        match kind {
            0 => {
                if out.len().saturating_add(size) > MAX_DSH_FRAME_BYTES {
                    return Err(IngestError::ZstdFrameTooLarge);
                }
                out.extend_from_slice(&frame[p..p + size]);
                p += size;
            }
            1 => {
                if out.len().saturating_add(size) > MAX_DSH_FRAME_BYTES {
                    return Err(IngestError::ZstdFrameTooLarge);
                }
                let b = frame[p];
                out.resize(out.len() + size, b);
                p += 1;
            }
            2 => {
                saw_compressed_block = true;
                break;
            }
            _ => return Err(IngestError::ZstdInvalidBlock),
        }
        if last {
            break;
        }
    }
    if !saw_compressed_block {
        return Ok(out);
    }
    decompress_zstd_via_dylib(frame)
}

#[cfg(unix)]
fn decompress_zstd_via_dylib(frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    use std::ffi::c_void;
    const RTLD_LAZY: i32 = 1;
    unsafe extern "C" {
        fn dlopen(filename: *const u8, flag: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const u8) -> *mut c_void;
    }
    type ZstdDecompressFn = unsafe extern "C" fn(*mut c_void, usize, *const c_void, usize) -> usize;
    type ZstdIsErrorFn = unsafe extern "C" fn(usize) -> u32;

    let candidates: [&[u8]; 4] = [
        b"/opt/homebrew/lib/libzstd.dylib\0",
        b"/opt/homebrew/lib/libzstd.1.dylib\0",
        b"/usr/local/lib/libzstd.dylib\0",
        b"libzstd.dylib\0",
    ];
    let mut handle: *mut c_void = std::ptr::null_mut();
    for path in candidates {
        // SAFETY: `path` is a NUL-terminated static byte slice and `RTLD_LAZY` is valid on macOS/Unix.
        let h = unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
        if !h.is_null() {
            handle = h;
            break;
        }
    }
    if handle.is_null() {
        return Err(IngestError::ZstdUnsupportedFrame("libzstd_unavailable"));
    }
    // SAFETY: `handle` is non-null from `dlopen` and symbol names are NUL-terminated.
    let decomp_ptr = unsafe { dlsym(handle, b"ZSTD_decompress\0".as_ptr()) };
    let is_err_ptr = unsafe { dlsym(handle, b"ZSTD_isError\0".as_ptr()) };
    if decomp_ptr.is_null() || is_err_ptr.is_null() {
        return Err(IngestError::ZstdUnsupportedFrame("zstd_symbols_missing"));
    }
    // SAFETY: Function pointers match the C ABI of `ZSTD_decompress` and `ZSTD_isError`.
    let zstd_decompress: ZstdDecompressFn = unsafe { std::mem::transmute(decomp_ptr) };
    let zstd_is_error: ZstdIsErrorFn = unsafe { std::mem::transmute(is_err_ptr) };

    let mut cap = (frame.len() * 8).clamp(64 * 1024, MAX_DSH_FRAME_BYTES);
    loop {
        let mut buf = vec![0u8; cap];
        // SAFETY: `buf` and `frame` are valid slices for their respective lengths.
        let written = unsafe {
            zstd_decompress(
                buf.as_mut_ptr() as *mut c_void,
                buf.len(),
                frame.as_ptr() as *const c_void,
                frame.len(),
            )
        };
        // SAFETY: `written` is the return code from `ZSTD_decompress`.
        if unsafe { zstd_is_error(written) } == 0 {
            buf.truncate(written);
            return Ok(buf);
        }
        if cap >= MAX_DSH_FRAME_BYTES {
            return Err(IngestError::ZstdInvalidFrame("decompress_failed"));
        }
        cap = (cap * 4).min(MAX_DSH_FRAME_BYTES);
    }
}

#[cfg(not(unix))]
fn decompress_zstd_via_dylib(_frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    Err(IngestError::ZstdUnsupportedFrame("libzstd_unavailable"))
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

#[derive(Debug, Clone)]
pub struct HookDecodeContext {
    pub local_scope: String,
    pub home_dir: PathBuf,
    pub in_memory_transcripts: BTreeMap<PathBuf, Vec<u8>>,
    pub symlink_paths: BTreeSet<PathBuf>,
}

impl Default for HookDecodeContext {
    fn default() -> Self {
        Self {
            local_scope: "local:default".to_string(),
            home_dir: PathBuf::from("/Users/test"),
            in_memory_transcripts: BTreeMap::new(),
            symlink_paths: BTreeSet::new(),
        }
    }
}

pub fn decode_hook_payload(
    raw_json: &[u8],
    agent_query: &str,
    event_query: &str,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    if raw_json.len() > MAX_HOOK_PAYLOAD_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let val: Value = serde_json::from_slice(raw_json).map_err(|_| IngestError::InvalidJson)?;
    let obj = val.as_object().ok_or(IngestError::InvalidJson)?;

    let effective_agent = if agent_query == PlatformId::ClaudeCode.as_str()
        && is_native_grok_build_payload(obj)
    {
        PlatformId::GrokBuild.as_str()
    } else {
        agent_query
    };

    let platform = PlatformId::from_slug(effective_agent).ok_or(IngestError::UnsupportedPlatform)?;
    match platform {
        PlatformId::Cindy => decode_cindy_object(obj, ctx, received_at_secs),
        PlatformId::ClaudeCode => {
            decode_claude_or_codex_object(PlatformId::ClaudeCode, obj, ctx, received_at_secs)
        }
        PlatformId::Codex => {
            decode_claude_or_codex_object(PlatformId::Codex, obj, ctx, received_at_secs)
        }
        PlatformId::DeepSeekHarness => {
            decode_claude_or_codex_object(PlatformId::DeepSeekHarness, obj, ctx, received_at_secs)
        }
        PlatformId::Antigravity => {
            decode_antigravity_object(obj, event_query, ctx, received_at_secs)
        }
        PlatformId::GrokBuild => decode_grok_build_object(obj, ctx, received_at_secs),
        PlatformId::ZCode => decode_zcode_object(obj, ctx, received_at_secs),
        PlatformId::GrokBot | PlatformId::Herdr => Err(IngestError::UnsupportedPlatform),
    }
}

fn is_native_grok_build_payload(obj: &Map<String, Value>) -> bool {
    obj.get("hookEventName").and_then(Value::as_str).is_some()
        && obj.get("sessionId").and_then(Value::as_str).is_some()
        && obj.get("workspaceRoot").and_then(Value::as_str).is_some()
}

fn build_ingest_event(
    platform: PlatformId,
    speaker: SpeakerIdentity,
    session_for_id: &str,
    native_id: String,
    is_opening: bool,
    body_text: String,
    occurred_at_secs: Option<i64>,
    received_at_secs: i64,
    ctx: &HookDecodeContext,
) -> IngestEvent {
    let scope = platform.account_scope(&ctx.local_scope);
    let report_id =
        IngestEvent::canonical_report_id(platform.as_str(), &scope, session_for_id, &native_id);
    IngestEvent {
        report_id,
        agent: speaker,
        is_opening,
        body_text,
        occurred_at_secs: occurred_at_secs.unwrap_or(received_at_secs),
        received_at_secs,
        source_time_unknown: occurred_at_secs.is_none(),
    }
}

fn valid_non_empty_bounded(text: &str, max_bytes: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_bytes
}

fn decode_cindy_object(
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let version = obj
        .get("version")
        .and_then(|v| if v.is_boolean() { None } else { v.as_i64() })
        .ok_or(IngestError::InvalidSchema("cindy_version"))?;
    if version != 1 {
        return Err(IngestError::InvalidSchema("cindy_version"));
    }
    let session_id = obj
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_session_id"))?;
    let delivery_id = obj
        .get("delivery_id")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_delivery_id"))?;
    let text = obj
        .get("text")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_text"))?;
    let timestamp = obj
        .get("timestamp")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("cindy_timestamp"))?;

    if !valid_non_empty_bounded(session_id, MAX_SESSION_ID_BYTES)
        || !valid_non_empty_bounded(delivery_id, MAX_TURN_ID_BYTES)
        || !valid_non_empty_bounded(text, MAX_TEXT_BYTES)
    {
        return Err(IngestError::InvalidSchema("cindy_bounds"));
    }
    let occurred_at =
        parse_iso8601_secs(timestamp).ok_or(IngestError::InvalidSchema("cindy_timestamp"))?;
    let native_id = format!("delivery:{delivery_id}");
    let speaker = SpeakerIdentity {
        source: PlatformId::Cindy.as_str().to_string(),
        session_id: session_id.to_string(),
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::Cindy,
        speaker,
        session_id,
        native_id,
        false,
        text.to_string(),
        Some(occurred_at),
        received_at_secs,
        ctx,
    )]))
}

fn decode_claude_or_codex_object(
    platform: PlatformId,
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = obj
        .get("hook_event_name")
        .and_then(Value::as_str)
        .or_else(|| obj.get("event").and_then(Value::as_str))
        .unwrap_or("");
    if event != "Stop" && event != "UserPromptSubmit" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    let session = obj
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or(IngestError::InvalidSchema("missing_session_id"))?;
    if session.is_empty() || session.len() > MAX_SESSION_ID_BYTES {
        return Err(IngestError::InvalidSchema("session_id_bounds"));
    }
    let occurred_at = obj
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_iso8601_secs);

    let speaker = SpeakerIdentity {
        source: platform.as_str().to_string(),
        session_id: session.to_string(),
    };

    if event == "UserPromptSubmit" {
        let prompt = obj
            .get("prompt")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty());
        if prompt.map(|p| p.len()).unwrap_or(0) > MAX_TEXT_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let native = if platform == PlatformId::ClaudeCode {
            let prompt_id = obj.get("prompt_id").and_then(Value::as_str).unwrap_or("");
            Some(sha256_hex(
                format!("{prompt_id}\0{}", prompt.unwrap_or("")).as_bytes(),
            ))
        } else {
            obj.get("turn_id")
                .and_then(Value::as_str)
                .or_else(|| obj.get("completion_id").and_then(Value::as_str))
                .map(ToString::to_string)
        };
        let native = native
            .filter(|n| !n.is_empty() && n.len() <= MAX_TURN_ID_BYTES)
            .ok_or(IngestError::MissingCompletion)?;
        let native_id = format!("start:{native}");
        let body = default_opening_line(&native_id);
        return Ok(DecodeDecision::Emitted(vec![build_ingest_event(
            platform,
            speaker,
            session,
            native_id,
            true,
            body,
            occurred_at,
            received_at_secs,
            ctx,
        )]));
    }

    let text = match obj.get("last_assistant_message").and_then(Value::as_str) {
        Some(t) if !t.trim().is_empty() => t,
        _ => return Ok(DecodeDecision::Ignored("empty_assistant_message")),
    };
    if text.len() > MAX_TEXT_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let native = if platform == PlatformId::ClaudeCode {
        let prompt_id = obj.get("prompt_id").and_then(Value::as_str).unwrap_or("");
        Some(sha256_hex(format!("{prompt_id}\0{text}").as_bytes()))
    } else {
        obj.get("turn_id")
            .and_then(Value::as_str)
            .or_else(|| obj.get("completion_id").and_then(Value::as_str))
            .map(ToString::to_string)
    };
    let native = native
        .filter(|n| !n.is_empty() && n.len() <= MAX_TURN_ID_BYTES)
        .ok_or(IngestError::MissingCompletion)?;
    let native_id = if platform == PlatformId::Codex {
        native
    } else {
        format!("hook:{native}")
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        platform,
        speaker,
        session,
        native_id,
        false,
        text.to_string(),
        occurred_at,
        received_at_secs,
        ctx,
    )]))
}

fn decode_grok_build_object(
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = obj
        .get("hookEventName")
        .and_then(Value::as_str)
        .or_else(|| obj.get("hook_event_name").and_then(Value::as_str))
        .unwrap_or("");
    let started = event == "user_prompt_submit" || event == "UserPromptSubmit";
    if !started && event != "stop" && event != "Stop" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    let has_subagent = obj
        .get("subagentType")
        .or_else(|| obj.get("subagent_type"))
        .map(|v| !v.is_null() && v.as_str().map(|s| !s.is_empty()).unwrap_or(true))
        .unwrap_or(false)
        || obj
            .get("subagentId")
            .or_else(|| obj.get("subagent_id"))
            .map(|v| !v.is_null() && v.as_str().map(|s| !s.is_empty()).unwrap_or(true))
            .unwrap_or(false);
    if has_subagent {
        return Ok(DecodeDecision::Ignored("subagent"));
    }
    if !started {
        if let Some(reason) = obj.get("reason").and_then(Value::as_str) {
            if reason != "end_turn" {
                return Ok(DecodeDecision::Ignored("non_end_turn"));
            }
        }
    }
    let session = obj
        .get("sessionId")
        .and_then(Value::as_str)
        .or_else(|| obj.get("session_id").and_then(Value::as_str))
        .ok_or(IngestError::InvalidSchema("grok_session_id"))?;
    if session.is_empty() || session.len() > MAX_SESSION_ID_BYTES {
        return Err(IngestError::InvalidSchema("grok_session_bounds"));
    }
    let text = if started {
        ""
    } else {
        obj.get("lastAssistantMessage")
            .and_then(Value::as_str)
            .or_else(|| obj.get("last_assistant_message").and_then(Value::as_str))
            .unwrap_or("")
    };
    if !started && text.trim().is_empty() {
        return Ok(DecodeDecision::Ignored("empty_assistant_message"));
    }
    let prompt_len = obj.get("prompt").and_then(Value::as_str).map(str::len).unwrap_or(0);
    if text.len() > MAX_TEXT_BYTES || prompt_len > MAX_TEXT_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let timestamp = obj.get("timestamp").and_then(Value::as_str);
    let occurred_at = timestamp.and_then(parse_iso8601_secs);
    let prompt_id = obj
        .get("promptId")
        .and_then(Value::as_str)
        .or_else(|| obj.get("prompt_id").and_then(Value::as_str));
    let turn = prompt_id
        .or_else(|| if occurred_at.is_some() { timestamp } else { None })
        .filter(|t| !t.is_empty() && t.len() <= MAX_TURN_ID_BYTES)
        .ok_or(IngestError::MissingCompletion)?;
    let digest = sha256_hex(format!("{turn}\0{text}").as_bytes());
    let native_id = format!("{}:{digest}", if started { "start" } else { "hook" });
    let body = if started {
        default_opening_line(&native_id)
    } else {
        text.to_string()
    };
    let speaker = SpeakerIdentity {
        source: PlatformId::GrokBuild.as_str().to_string(),
        session_id: session.to_string(),
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::GrokBuild,
        speaker,
        session,
        native_id,
        started,
        body,
        occurred_at,
        received_at_secs,
        ctx,
    )]))
}

fn decode_zcode_object(
    obj: &Map<String, Value>,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = obj
        .get("hook_event_name")
        .and_then(Value::as_str)
        .or_else(|| obj.get("hookEventName").and_then(Value::as_str))
        .unwrap_or("");
    let started = event == "UserPromptSubmit";
    if !started && event != "Stop" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    if let Some(agent_name) = obj.get("agentName").and_then(Value::as_str) {
        if !agent_name.is_empty() && agent_name != "zcode-agent" {
            return Ok(DecodeDecision::Ignored("subagent"));
        }
    }
    if !started {
        let stop_active = obj
            .get("stop_hook_active")
            .and_then(Value::as_bool)
            .or_else(|| obj.get("stopHookActive").and_then(Value::as_bool))
            .unwrap_or(false);
        if stop_active {
            return Ok(DecodeDecision::Ignored("stop_hook_active"));
        }
    }
    let session = obj
        .get("session_id")
        .and_then(Value::as_str)
        .or_else(|| obj.get("sessionId").and_then(Value::as_str))
        .ok_or(IngestError::InvalidSchema("zcode_session_id"))?;
    if session.is_empty() || session.len() > MAX_SESSION_ID_BYTES {
        return Err(IngestError::InvalidSchema("zcode_session_bounds"));
    }
    let text = if started {
        ""
    } else {
        obj.get("last_assistant_message")
            .and_then(Value::as_str)
            .or_else(|| obj.get("responseText").and_then(Value::as_str))
            .or_else(|| obj.get("responsePreview").and_then(Value::as_str))
            .unwrap_or("")
    };
    if !started && text.trim().is_empty() {
        return Ok(DecodeDecision::Ignored("empty_assistant_message"));
    }
    let prompt_len = obj.get("prompt").and_then(Value::as_str).map(str::len).unwrap_or(0);
    if text.len() > MAX_TEXT_BYTES || prompt_len > MAX_TEXT_BYTES {
        return Err(IngestError::PayloadTooLarge);
    }
    let turn = obj
        .get("turn_id")
        .and_then(Value::as_str)
        .or_else(|| obj.get("turnId").and_then(Value::as_str))
        .filter(|t| !t.is_empty() && t.len() <= MAX_TURN_ID_BYTES)
        .ok_or(IngestError::MissingCompletion)?;
    let occurred_at = obj
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_iso8601_secs);
    let native_id = format!("{}:{turn}", if started { "start" } else { "hook" });
    let body = if started {
        default_opening_line(&native_id)
    } else {
        text.to_string()
    };
    let speaker = SpeakerIdentity {
        source: PlatformId::ZCode.as_str().to_string(),
        session_id: session.to_string(),
    };
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::ZCode,
        speaker,
        session,
        native_id,
        started,
        body,
        occurred_at,
        received_at_secs,
        ctx,
    )]))
}

fn is_valid_antigravity_conversation_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b == b'-' || b.is_ascii_digit() || b.is_ascii_alphabetic())
}

fn antigravity_ended_with_reply(obj: &Map<String, Value>) -> bool {
    if let Some(err) = obj.get("error").and_then(Value::as_str) {
        if !err.is_empty() {
            return false;
        }
    }
    if let Some(reason) = obj.get("terminationReason").and_then(Value::as_str) {
        let upper = reason.to_ascii_uppercase();
        if upper.starts_with("MAX_")
            || upper.contains("CANCEL")
            || upper.contains("HALT")
            || upper.contains("ERROR")
        {
            return false;
        }
    }
    true
}

fn validate_antigravity_transcript_path(
    raw_path: &str,
    conversation_id: &str,
    ctx: &HookDecodeContext,
) -> Result<(PathBuf, PathBuf), AntigravityRejection> {
    if !raw_path.starts_with('/') {
        return Err(AntigravityRejection::TranscriptNotAbsolute);
    }
    let path = Path::new(raw_path);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir | Component::CurDir) {
            return Err(AntigravityRejection::TranscriptOutsideGemini);
        }
    }
    let gemini_dir = ctx.home_dir.join(".gemini");
    let rel = path
        .strip_prefix(&gemini_dir)
        .map_err(|_| AntigravityRejection::TranscriptOutsideGemini)?;
    let parts: Vec<&str> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect();
    if parts.is_empty() || !parts[0].starts_with("antigravity") {
        return Err(AntigravityRejection::TranscriptOutsideAntigravity);
    }
    if parts.len() < 6 {
        return Err(AntigravityRejection::TranscriptNotLog);
    }
    let tail = &parts[parts.len() - 5..];
    if tail[0] != "brain"
        || tail[2] != ".system_generated"
        || tail[3] != "logs"
        || (tail[4] != "transcript.jsonl" && tail[4] != "transcript_full.jsonl")
    {
        return Err(AntigravityRejection::TranscriptNotLog);
    }
    if tail[1] != conversation_id {
        return Err(AntigravityRejection::TranscriptOtherConversation);
    }
    let parent = path
        .parent()
        .ok_or(AntigravityRejection::TranscriptNotLog)?;
    let compact = parent.join("transcript.jsonl");
    let full = parent.join("transcript_full.jsonl");
    Ok((compact, full))
}

fn is_path_symlink_in_context(path: &Path, ctx: &HookDecodeContext) -> bool {
    if ctx.symlink_paths.contains(path) {
        return true;
    }
    let mut cur = PathBuf::new();
    for comp in path.components() {
        cur.push(comp.as_os_str());
        if ctx.symlink_paths.contains(&cur) {
            return true;
        }
    }
    if path.exists() || fs::symlink_metadata(path).is_ok() {
        if has_symlink_component(&ctx.home_dir, path) {
            return true;
        }
    }
    false
}

fn read_tail_bytes(path: &Path, ctx: &HookDecodeContext) -> Option<(Vec<u8>, bool)> {
    if is_path_symlink_in_context(path, ctx) {
        return None;
    }
    if let Some(mem) = ctx.in_memory_transcripts.get(path) {
        if mem.len() > MAX_ANTIGRAVITY_TAIL_BYTES {
            let offset = mem.len() - MAX_ANTIGRAVITY_TAIL_BYTES;
            return Some((mem[offset..].to_vec(), true));
        }
        return Some((mem.clone(), false));
    }
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let len = meta.len() as usize;
    let partial = len > MAX_ANTIGRAVITY_TAIL_BYTES;
    let offset = if partial {
        len - MAX_ANTIGRAVITY_TAIL_BYTES
    } else {
        0
    };
    file.seek(SeekFrom::Start(offset as u64)).ok()?;
    let mut buf = Vec::with_capacity(len - offset);
    file.read_to_end(&mut buf).ok()?;
    Some((buf, partial))
}

#[derive(Debug, Clone)]
struct AgyRecord {
    record_type: String,
    source: String,
    content: Option<String>,
    step_index: Option<i64>,
    truncated_content: bool,
    called_tools: bool,
}

fn parse_agy_records(data: &[u8], partial_first_line: bool) -> Vec<AgyRecord> {
    let mut lines: Vec<&[u8]> = data
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .collect();
    if partial_first_line && !lines.is_empty() {
        lines.remove(0);
    }
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let Ok(val) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        let Some(record_type) = obj.get("type").and_then(Value::as_str) else {
            continue;
        };
        let source = obj
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let content = obj
            .get("content")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let step_index = obj.get("step_index").and_then(Value::as_i64);
        let truncated_fields: Vec<&str> = obj
            .get("truncated_fields")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let truncated_content = truncated_fields.contains(&"content");
        let has_tool_calls = obj
            .get("calledTools")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || truncated_fields.contains(&"tool_calls")
            || obj
                .get("tool_calls")
                .map(|tc| {
                    tc.as_array().map(|a| !a.is_empty()).unwrap_or(false)
                        || tc.as_str().map(|s| !s.is_empty()).unwrap_or(false)
                })
                .unwrap_or(false);
        out.push(AgyRecord {
            record_type: record_type.to_string(),
            source,
            content,
            step_index,
            truncated_content,
            called_tools: has_tool_calls,
        });
    }
    out
}

fn strip_user_request_tags(raw: Option<&str>) -> Option<String> {
    let mut text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(inner) = text
        .strip_prefix("<USER_REQUEST>")
        .and_then(|s| s.strip_suffix("</USER_REQUEST>"))
    {
        text = inner.trim();
    }
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn decode_antigravity_object(
    obj: &Map<String, Value>,
    event_query: &str,
    ctx: &HookDecodeContext,
    received_at_secs: i64,
) -> Result<DecodeDecision, IngestError> {
    let event = if !event_query.is_empty() {
        event_query
    } else {
        obj.get("event").and_then(Value::as_str).unwrap_or("")
    };
    if event != "PreInvocation" && event != "Stop" {
        return Ok(DecodeDecision::Ignored("subagent_or_lifecycle"));
    }
    let conversation_id = obj
        .get("conversationId")
        .and_then(Value::as_str)
        .ok_or(IngestError::Antigravity(
            AntigravityRejection::ConversationMissing,
        ))?;
    if !is_valid_antigravity_conversation_id(conversation_id) {
        return Err(IngestError::Antigravity(
            AntigravityRejection::ConversationMalformed,
        ));
    }
    let transcript_path = obj
        .get("transcriptPath")
        .and_then(Value::as_str)
        .ok_or(IngestError::Antigravity(
            AntigravityRejection::TranscriptMissing,
        ))?;
    let (compact_path, full_path) =
        validate_antigravity_transcript_path(transcript_path, conversation_id, ctx)
            .map_err(IngestError::Antigravity)?;

    if event == "Stop" && !antigravity_ended_with_reply(obj) {
        return Ok(DecodeDecision::Ignored("terminated_without_reply"));
    }
    let Some((compact_bytes, partial_compact)) = read_tail_bytes(&compact_path, ctx) else {
        return Ok(DecodeDecision::Ignored("missing_or_symlink_transcript"));
    };
    let records = parse_agy_records(&compact_bytes, partial_compact);
    let Some(start_idx) = records
        .iter()
        .rposition(|r| r.record_type == "USER_INPUT" && r.source == "USER_EXPLICIT")
    else {
        return Ok(DecodeDecision::Ignored("no_user_input"));
    };
    let prompt = strip_user_request_tags(records[start_idx].content.as_deref());
    let step = records[start_idx].step_index;
    let turn_key = match (step, prompt.as_deref()) {
        (Some(s), Some(p)) => format!("{s}\0{p}"),
        (Some(s), None) => format!("{s}\0"),
        (None, Some(p)) => p.to_string(),
        (None, None) => String::new(),
    };

    let speaker = SpeakerIdentity {
        source: PlatformId::Antigravity.as_str().to_string(),
        session_id: conversation_id.to_string(),
    };

    if event == "PreInvocation" {
        if prompt.is_none() {
            return Ok(DecodeDecision::Ignored("no_prompt"));
        }
        let native_id = format!("start:{}", sha256_hex(turn_key.as_bytes()));
        let body = default_opening_line(&native_id);
        return Ok(DecodeDecision::Emitted(vec![build_ingest_event(
            PlatformId::Antigravity,
            speaker,
            conversation_id,
            native_id,
            true,
            body,
            None,
            received_at_secs,
            ctx,
        )]));
    }

    let mut reply_records: Vec<&AgyRecord> = Vec::new();
    for rec in records[start_idx + 1..].iter().rev() {
        if rec.record_type != "PLANNER_RESPONSE" {
            if reply_records.is_empty() {
                continue;
            } else {
                break;
            }
        }
        if rec.called_tools {
            break;
        }
        if let Some(c) = &rec.content {
            if !c.trim().is_empty() {
                reply_records.insert(0, rec);
            }
        }
    }

    let truncated_steps: BTreeSet<i64> = reply_records
        .iter()
        .filter(|r| r.truncated_content)
        .filter_map(|r| r.step_index)
        .collect();

    let mut full_by_step: BTreeMap<i64, String> = BTreeMap::new();
    if !truncated_steps.is_empty() {
        if let Some((full_bytes, partial_full)) = read_tail_bytes(&full_path, ctx) {
            for rec in parse_agy_records(&full_bytes, partial_full) {
                if let (Some(s), Some(c)) = (rec.step_index, rec.content) {
                    if truncated_steps.contains(&s) {
                        full_by_step.insert(s, c);
                    }
                }
            }
        }
    }

    let joined = reply_records
        .iter()
        .map(|rec| {
            rec.step_index
                .and_then(|s| full_by_step.get(&s))
                .cloned()
                .or_else(|| rec.content.clone())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();

    if joined.is_empty() || joined.len() > MAX_TEXT_BYTES {
        return Ok(DecodeDecision::Ignored("empty_or_oversized_reply"));
    }

    let native_id = format!(
        "hook:{}",
        sha256_hex(format!("{turn_key}\0{joined}").as_bytes())
    );
    Ok(DecodeDecision::Emitted(vec![build_ingest_event(
        PlatformId::Antigravity,
        speaker,
        conversation_id,
        native_id,
        false,
        joined,
        None,
        received_at_secs,
        ctx,
    )]))
}

macro_rules! impl_webhook_decoder {
    ($name:ident, $platform:expr, $default_event:expr) => {
        #[derive(Debug, Clone, Default)]
        pub struct $name {
            pub context: HookDecodeContext,
        }

        impl SourceDecoder for $name {
            fn platform_id(&self) -> &'static str {
                $platform.as_str()
            }

            fn decode_payload(
                &self,
                raw_json: &[u8],
                received_at_secs: i64,
            ) -> Result<Vec<IngestEvent>, String> {
                match decode_hook_payload(
                    raw_json,
                    $platform.as_str(),
                    $default_event,
                    &self.context,
                    received_at_secs,
                ) {
                    Ok(DecodeDecision::Emitted(events)) => Ok(events),
                    Ok(DecodeDecision::Ignored(_)) => Ok(Vec::new()),
                    Err(err) => Err(err.as_message()),
                }
            }
        }
    };
}

impl_webhook_decoder!(CindyDecoder, PlatformId::Cindy, "");
impl_webhook_decoder!(ClaudeCodeDecoder, PlatformId::ClaudeCode, "");
impl_webhook_decoder!(CodexDecoder, PlatformId::Codex, "");
impl_webhook_decoder!(AntigravityDecoder, PlatformId::Antigravity, "Stop");
impl_webhook_decoder!(GrokBuildDecoder, PlatformId::GrokBuild, "");
impl_webhook_decoder!(ZCodeDecoder, PlatformId::ZCode, "");

#[derive(Debug, Clone, Default)]
struct DshFileState {
    baseline_offset: usize,
    offset: usize,
    session_id: Option<String>,
    cwd: Option<String>,
    blocked_subagent: bool,
    inherited_seed: bool,
}

#[derive(Debug, Clone)]
struct DshActiveTurn {
    turn: i64,
    text: String,
}

#[derive(Debug, Clone)]
pub struct DshSessionFeed {
    pub since_ms: i64,
    pub local_scope: String,
    high_water: BTreeMap<String, i64>,
    active_turns: VecDeque<(String, DshActiveTurn)>,
    files: BTreeMap<String, DshFileState>,
}

impl DshSessionFeed {
    pub fn new(since_ms: i64, local_scope: impl Into<String>) -> Self {
        Self {
            since_ms,
            local_scope: local_scope.into(),
            high_water: BTreeMap::new(),
            active_turns: VecDeque::new(),
            files: BTreeMap::new(),
        }
    }

    pub fn record_baseline(&mut self, file_key: &str, baseline_offset: usize) -> Result<(), IngestError> {
        if self.files.len() >= 8192 && !self.files.contains_key(file_key) {
            return Err(IngestError::DshTooManySessions);
        }
        self.files.insert(
            file_key.to_string(),
            DshFileState {
                baseline_offset,
                offset: 0,
                session_id: None,
                cwd: None,
                blocked_subagent: false,
                inherited_seed: false,
            },
        );
        Ok(())
    }

    pub fn ingest_zstd_bytes(
        &mut self,
        file_key: &str,
        file_bytes: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if self.files.len() >= 8192 && !self.files.contains_key(file_key) {
            return Err(IngestError::DshTooManySessions);
        }
        let mut st = self.files.remove(file_key).unwrap_or_default();
        if file_bytes.len() < st.offset {
            if let Some(sid) = &st.session_id {
                self.active_turns.retain(|(id, _)| id != sid);
            }
            st = DshFileState {
                baseline_offset: file_bytes.len(),
                offset: 0,
                ..Default::default()
            };
        }
        let mut emitted = Vec::new();
        while st.offset < file_bytes.len() {
            let at = st.offset;
            let Some(end) = scan_zstd_frame_end(file_bytes, at)? else {
                break;
            };
            let crosses_baseline = end > st.baseline_offset;
            if at == 0 || crosses_baseline {
                let decompressed = decompress_zstd_frame(&file_bytes[at..end])?;
                let text = String::from_utf8(decompressed)
                    .map_err(|_| IngestError::ZstdInvalidFrame("invalid_utf8"))?;
                let events = self.process_jsonl_text(&text, &mut st, crosses_baseline, received_at_secs)?;
                emitted.extend(events);
            }
            st.offset = end;
        }
        self.files.insert(file_key.to_string(), st);
        Ok(emitted)
    }

    pub fn ingest_raw_jsonl_bytes(
        &mut self,
        file_key: &str,
        file_bytes: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if self.files.len() >= 8192 && !self.files.contains_key(file_key) {
            return Err(IngestError::DshTooManySessions);
        }
        let mut st = self.files.remove(file_key).unwrap_or_default();
        if file_bytes.len() < st.offset {
            st = DshFileState {
                baseline_offset: file_bytes.len(),
                offset: 0,
                ..Default::default()
            };
        }
        let mut emitted = Vec::new();
        while st.offset < file_bytes.len() {
            let take = (file_bytes.len() - st.offset).min(MAX_DSH_FRAME_BYTES);
            let chunk = &file_bytes[st.offset..st.offset + take];
            let Some(last_nl) = chunk.iter().rposition(|&b| b == b'\n') else {
                if chunk.len() == MAX_DSH_FRAME_BYTES {
                    return Err(IngestError::DshLineTooLarge);
                }
                break;
            };
            let end = st.offset + last_nl + 1;
            let crosses_baseline = end > st.baseline_offset;
            let text = std::str::from_utf8(&chunk[..=last_nl])
                .map_err(|_| IngestError::InvalidJson)?;
            let events =
                self.process_jsonl_text(text, &mut st, crosses_baseline, received_at_secs)?;
            emitted.extend(events);
            st.offset = end;
        }
        self.files.insert(file_key.to_string(), st);
        Ok(emitted)
    }

    fn process_jsonl_text(
        &mut self,
        text: &str,
        st: &mut DshFileState,
        live: bool,
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        let mut emitted = Vec::new();
        let ctx = HookDecodeContext {
            local_scope: self.local_scope.clone(),
            ..Default::default()
        };
        for line in text.split('\n') {
            if line.trim().is_empty() {
                continue;
            }
            let val: Value = serde_json::from_str(line).map_err(|_| IngestError::InvalidJson)?;
            let obj = val.as_object().ok_or(IngestError::InvalidJson)?;
            let record_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
            if record_type == "session" {
                let version = obj.get("version").and_then(Value::as_i64);
                let sid = obj.get("id").and_then(Value::as_str);
                if version != Some(4) || sid.map(str::is_empty).unwrap_or(true) {
                    return Err(IngestError::DshUnsupportedVersion);
                }
                st.session_id = sid.map(ToString::to_string);
                st.cwd = obj.get("cwd").and_then(Value::as_str).map(ToString::to_string);
                st.inherited_seed = obj.get("isSeeded").and_then(Value::as_bool).unwrap_or(false);
                let is_subagent = obj.get("origin").and_then(Value::as_str) == Some("subagent")
                    || obj.get("delegationDepth").and_then(Value::as_i64).unwrap_or(0) > 0;
                st.blocked_subagent = is_subagent;
                continue;
            }
            if record_type == "session/end-seed" {
                st.inherited_seed = false;
                continue;
            }
            let Some(session_id) = st.session_id.clone() else {
                continue;
            };
            if st.inherited_seed || st.blocked_subagent || !live {
                continue;
            }
            let Some(time_ms) = obj.get("time").and_then(Value::as_i64) else {
                continue;
            };
            if time_ms < self.since_ms {
                continue;
            }
            let Some(data) = obj.get("data").and_then(Value::as_object) else {
                continue;
            };
            let Some(turn) = data.get("turn").and_then(Value::as_i64) else {
                continue;
            };
            let occurred_secs = Some(time_ms.div_euclid(1000));
            let speaker = SpeakerIdentity {
                source: PlatformId::DeepSeekHarness.as_str().to_string(),
                session_id: session_id.clone(),
            };

            if record_type == "turn/start" {
                let hw = self.high_water.get(&session_id).copied().unwrap_or(-1);
                let already_active = self
                    .active_turns
                    .iter()
                    .any(|(id, a)| id == &session_id && a.turn == turn);
                if turn <= hw || already_active {
                    continue;
                }
                self.active_turns.retain(|(id, _)| id != &session_id);
                if self.active_turns.len() >= 32 {
                    self.active_turns.pop_front();
                }
                self.active_turns.push_back((
                    session_id.clone(),
                    DshActiveTurn {
                        turn,
                        text: String::new(),
                    },
                ));
                let native_id = format!("start:turn:{turn}");
                let body = default_opening_line(&native_id);
                emitted.push(build_ingest_event(
                    PlatformId::DeepSeekHarness,
                    speaker,
                    &session_id,
                    native_id,
                    true,
                    body,
                    occurred_secs,
                    received_at_secs,
                    &ctx,
                ));
                continue;
            }

            let Some(pos) = self
                .active_turns
                .iter()
                .position(|(id, a)| id == &session_id && a.turn == turn)
            else {
                continue;
            };

            if record_type == "assistant/message" {
                let interrupted = data
                    .get("interrupted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let blocks = data
                    .get("message")
                    .and_then(Value::as_object)
                    .and_then(|m| m.get("content"))
                    .and_then(Value::as_array);
                let joined = blocks
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|b| {
                                let bobj = b.as_object()?;
                                if bobj.get("type").and_then(Value::as_str) == Some("text") {
                                    bobj.get("text").and_then(Value::as_str)
                                } else {
                                    None
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default();
                self.active_turns[pos].1.text =
                    if interrupted || joined.len() > MAX_TEXT_BYTES {
                        String::new()
                    } else {
                        joined
                    };
                continue;
            }

            if record_type == "turn/end" {
                let (_, finished) = self.active_turns.remove(pos).expect("active turn exists");
                self.high_water.insert(session_id.clone(), turn);
                if self.high_water.len() > 8192 {
                    return Err(IngestError::DshTooManySessions);
                }
                let completed = data
                    .get("reason")
                    .and_then(Value::as_object)
                    .and_then(|r| r.get("kind"))
                    .and_then(Value::as_str)
                    == Some("completed");
                if completed && !finished.text.trim().is_empty() {
                    let native_id = format!("hook:turn:{turn}");
                    emitted.push(build_ingest_event(
                        PlatformId::DeepSeekHarness,
                        speaker,
                        &session_id,
                        native_id,
                        false,
                        finished.text,
                        occurred_secs,
                        received_at_secs,
                        &ctx,
                    ));
                }
            }
        }
        Ok(emitted)
    }
}

#[derive(Debug, Clone, Default)]
pub struct DeepSeekHarnessDecoder {
    pub context: HookDecodeContext,
}

impl SourceDecoder for DeepSeekHarnessDecoder {
    fn platform_id(&self) -> &'static str {
        PlatformId::DeepSeekHarness.as_str()
    }

    fn decode_payload(
        &self,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, String> {
        if raw_json.len() >= 4
            && u32::from_le_bytes([raw_json[0], raw_json[1], raw_json[2], raw_json[3]])
                == 0xFD2F_B528
        {
            let mut feed = DshSessionFeed::new(0, self.context.local_scope.clone());
            return feed
                .ingest_zstd_bytes("stream", raw_json, received_at_secs)
                .map_err(|e| e.as_message());
        }
        match decode_hook_payload(
            raw_json,
            PlatformId::DeepSeekHarness.as_str(),
            "",
            &self.context,
            received_at_secs,
        ) {
            Ok(DecodeDecision::Emitted(events)) => Ok(events),
            Ok(DecodeDecision::Ignored(_)) => Ok(Vec::new()),
            Err(err) => Err(err.as_message()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GrokBotBlobKind {
    Roster { account: String },
    Transcript { account: String, bot: String },
}

const GROK_BOT_KEY_PREFIX: &str = "sand.client.slice.account.";
const GROK_BOT_TRANSCRIPT_MARKER: &str = ".transcript.replicas.";
const GROK_BOT_ROSTER_SUFFIX: &str = ".roster.last-roster";

pub fn classify_grok_bot_blob(filename: &str) -> Option<GrokBotBlobKind> {
    let stem = filename.strip_suffix(".blob")?;
    let key = base32_decode_utf8(stem)?;
    if !key.starts_with(GROK_BOT_KEY_PREFIX) {
        return None;
    }
    if let Some(pos) = key.find(GROK_BOT_TRANSCRIPT_MARKER) {
        let account = &key[..pos];
        let bot = &key[pos + GROK_BOT_TRANSCRIPT_MARKER.len()..];
        if account.len() <= GROK_BOT_KEY_PREFIX.len() || bot.is_empty() {
            return None;
        }
        return Some(GrokBotBlobKind::Transcript {
            account: account.to_string(),
            bot: bot.to_string(),
        });
    }
    if let Some(account) = key.strip_suffix(GROK_BOT_ROSTER_SUFFIX) {
        if account.len() > GROK_BOT_KEY_PREFIX.len() {
            return Some(GrokBotBlobKind::Roster {
                account: account.to_string(),
            });
        }
    }
    None
}

pub fn encode_grok_bot_blob_filename(blob: &GrokBotBlobKind) -> String {
    let key = match blob {
        GrokBotBlobKind::Roster { account } => format!("{account}{GROK_BOT_ROSTER_SUFFIX}"),
        GrokBotBlobKind::Transcript { account, bot } => {
            format!("{account}{GROK_BOT_TRANSCRIPT_MARKER}{bot}")
        }
    };
    format!("{}.blob", base32_encode_lower(&key))
}

fn extract_grok_bot_prompt_text(content: &Value) -> Option<String> {
    if let Some(s) = content.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() && trimmed.len() <= MAX_TEXT_BYTES {
            return Some(trimmed.to_string());
        }
        return None;
    }
    if let Some(arr) = content.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(s) = item.as_str() {
                if !s.trim().is_empty() {
                    parts.push(s.trim().to_string());
                }
            } else if let Some(obj) = item.as_object() {
                if let Some(t) = obj.get("text").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        parts.push(t.trim().to_string());
                    }
                }
            }
        }
        let joined = parts.join("\n");
        if !joined.is_empty() && joined.len() <= MAX_TEXT_BYTES {
            return Some(joined);
        }
    }
    if let Some(obj) = content.as_object() {
        if let Some(t) = obj.get("text").and_then(Value::as_str) {
            let trimmed = t.trim();
            if !trimmed.is_empty() && trimmed.len() <= MAX_TEXT_BYTES {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct GrokBotFeed {
    pub since_ms: i64,
    pub local_scope: String,
    pub rosters: BTreeMap<String, BTreeMap<String, String>>,
    pub last_seq: BTreeMap<String, i64>,
}

impl GrokBotFeed {
    pub fn new(since_ms: i64, local_scope: impl Into<String>) -> Self {
        Self {
            since_ms,
            local_scope: local_scope.into(),
            rosters: BTreeMap::new(),
            last_seq: BTreeMap::new(),
        }
    }

    pub fn ingest_roster_blob(
        &mut self,
        account: &str,
        raw_json: &[u8],
    ) -> Result<BTreeMap<String, String>, IngestError> {
        if raw_json.len() > MAX_GROK_BOT_BLOB_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let val: Value = serde_json::from_slice(raw_json).map_err(|_| IngestError::InvalidJson)?;
        let rows = val
            .as_object()
            .and_then(|o| o.get("value"))
            .and_then(Value::as_object)
            .and_then(|v| v.get("rows"))
            .and_then(Value::as_array)
            .ok_or(IngestError::InvalidSchema("grok_bot_roster_rows"))?;
        let mut bots = BTreeMap::new();
        for row in rows {
            let Some(obj) = row.as_object() else {
                continue;
            };
            if obj.get("isGroup").and_then(Value::as_bool) != Some(false) {
                continue;
            }
            let Some(id) = obj.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let name = obj
                .get("name")
                .and_then(Value::as_str)
                .map(|n| n.chars().take(120).collect::<String>())
                .unwrap_or_default();
            bots.insert(id.to_string(), name);
        }
        self.rosters.insert(account.to_string(), bots.clone());
        Ok(bots)
    }

    pub fn ingest_transcript_blob(
        &mut self,
        account: &str,
        bot: &str,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if raw_json.len() > MAX_GROK_BOT_BLOB_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let is_direct_bot = self
            .rosters
            .get(account)
            .map(|r| r.contains_key(bot))
            .unwrap_or(false);
        if !is_direct_bot {
            return Ok(Vec::new());
        }
        let val: Value = serde_json::from_slice(raw_json).map_err(|_| IngestError::InvalidJson)?;
        let entries = val
            .as_object()
            .and_then(|o| o.get("value"))
            .and_then(Value::as_object)
            .and_then(|v| v.get("entries"))
            .and_then(Value::as_array)
            .ok_or(IngestError::InvalidSchema("grok_bot_entries"))?;

        let floor = self.last_seq.get(bot).copied().unwrap_or(i64::MIN);
        let mut max_seq = floor;
        let mut emitted = Vec::new();
        let ctx = HookDecodeContext {
            local_scope: self.local_scope.clone(),
            ..Default::default()
        };
        let speaker = SpeakerIdentity {
            source: PlatformId::GrokBot.as_str().to_string(),
            session_id: format!("bot:{bot}"),
        };

        for row in entries {
            let Some(obj) = row.as_object() else {
                continue;
            };
            let Some(id) = obj.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let Some(seq) = obj.get("seq").and_then(Value::as_i64) else {
                continue;
            };
            let Some(ts_ms) = obj
                .get("timestampMs")
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
                .filter(|&t| t > 0)
            else {
                continue;
            };

            let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
            let extracted: Option<(bool, String)> = match kind {
                "message" => {
                    let is_user = obj.get("role").and_then(Value::as_str) == Some("user");
                    let no_from_agent =
                        obj.get("fromAgent").map(Value::is_null).unwrap_or(true);
                    let not_streaming =
                        obj.get("isStreaming").and_then(Value::as_bool) != Some(true);
                    let text = obj
                        .get("content")
                        .and_then(extract_grok_bot_prompt_text);
                    if is_user && no_from_agent && not_streaming && text.is_some() {
                        let native_id = format!("start:{id}");
                        Some((true, default_opening_line(&native_id)))
                    } else {
                        None
                    }
                }
                "send-message" => {
                    let no_deliver_to =
                        obj.get("deliverTo").map(Value::is_null).unwrap_or(true);
                    let valid_author = match obj.get("author").and_then(Value::as_object) {
                        None => true,
                        Some(a) => a.get("id").and_then(Value::as_str) == Some(bot),
                    };
                    let msg = obj.get("message").and_then(Value::as_object);
                    let is_text =
                        msg.and_then(|m| m.get("type")).and_then(Value::as_str) == Some("text");
                    let content = msg.and_then(|m| m.get("content")).and_then(Value::as_str);
                    if no_deliver_to && valid_author && is_text {
                        if let Some(c) = content {
                            if !c.trim().is_empty() && c.len() <= MAX_TEXT_BYTES {
                                Some((false, c.to_string()))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };

            let Some((is_opening, body)) = extracted else {
                continue;
            };
            if seq > max_seq {
                max_seq = seq;
            }
            if seq <= floor || ts_ms < self.since_ms {
                continue;
            }
            let native_id = format!("{}:{id}", if is_opening { "start" } else { "bot" });
            emitted.push(build_ingest_event(
                PlatformId::GrokBot,
                speaker.clone(),
                bot,
                native_id,
                is_opening,
                body,
                Some(ts_ms.div_euclid(1000)),
                received_at_secs,
                &ctx,
            ));
        }

        if max_seq > floor {
            self.last_seq.insert(bot.to_string(), max_seq);
        }
        Ok(emitted)
    }
}

#[derive(Debug, Clone, Default)]
pub struct GrokBotDecoder {
    pub local_scope: String,
}

impl SourceDecoder for GrokBotDecoder {
    fn platform_id(&self) -> &'static str {
        PlatformId::GrokBot.as_str()
    }

    fn decode_payload(
        &self,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, String> {
        let scope = if self.local_scope.is_empty() {
            "local:default"
        } else {
            &self.local_scope
        };
        let mut feed = GrokBotFeed::new(0, scope);
        feed.rosters.insert(
            "sand.client.slice.account.default".to_string(),
            BTreeMap::from([("bot-default".to_string(), "Bot".to_string())]),
        );
        feed.ingest_transcript_blob(
            "sand.client.slice.account.default",
            "bot-default",
            raw_json,
            received_at_secs,
        )
        .map_err(|e| e.as_message())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HerdrPaneStatus {
    Idle,
    Working,
    Blocked,
    Done,
    Unknown,
}

impl HerdrPaneStatus {
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "idle" => Self::Idle,
            "working" => Self::Working,
            "blocked" => Self::Blocked,
            "done" => Self::Done,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone)]
struct HerdrPaneState {
    agent: String,
    project_key: String,
    terminal: String,
    status: HerdrPaneStatus,
    in_turn: bool,
}

#[derive(Debug, Clone, Default)]
pub struct HerdrFeed {
    pub local_scope: String,
    panes: BTreeMap<String, HerdrPaneState>,
}

impl HerdrFeed {
    pub const NATIVE_HOOKED_AGENTS: [&'static str; 8] = [
        "claude",
        "codex",
        "agy",
        "antigravity",
        "grok",
        "dsh",
        "deepseek",
        "zcode",
    ];

    pub fn new(local_scope: impl Into<String>) -> Self {
        Self {
            local_scope: local_scope.into(),
            panes: BTreeMap::new(),
        }
    }

    pub fn speaks_for_agent(agent: Option<&str>) -> bool {
        let Some(raw) = agent else {
            return false;
        };
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        !Self::NATIVE_HOOKED_AGENTS.iter().any(|&nat| {
            lower == nat || lower.starts_with(&format!("{nat}-"))
        })
    }

    fn is_subagent_record(obj: &Map<String, Value>) -> bool {
        obj.get("subagent").and_then(Value::as_bool) == Some(true)
            || obj.get("is_subagent").and_then(Value::as_bool) == Some(true)
            || obj
                .get("parent_pane_id")
                .and_then(Value::as_str)
                .map(|s| !s.is_empty())
                .unwrap_or(false)
    }

    pub fn resolve_project_key(cwd: Option<&str>) -> String {
        match cwd.filter(|c| c.starts_with('/')) {
            Some(c) => format!("path:{c}"),
            None => "none".to_string(),
        }
    }

    pub fn seed_pane(
        &mut self,
        pane_id: &str,
        agent: Option<&str>,
        status: HerdrPaneStatus,
        cwd: Option<&str>,
        terminal: &str,
        is_subagent: bool,
    ) {
        if is_subagent || !Self::speaks_for_agent(agent) {
            self.panes.remove(pane_id);
            return;
        }
        let agent_lower = agent.unwrap_or("").trim().to_ascii_lowercase();
        let project_key = Self::resolve_project_key(cwd);
        self.panes.insert(
            pane_id.to_string(),
            HerdrPaneState {
                agent: agent_lower,
                project_key,
                terminal: terminal.to_string(),
                status,
                in_turn: matches!(status, HerdrPaneStatus::Working | HerdrPaneStatus::Blocked),
            },
        );
    }

    pub fn update_pane(
        &mut self,
        pane_id: &str,
        status: HerdrPaneStatus,
        occurred_at_ms: i64,
        received_at_secs: i64,
    ) -> Option<IngestEvent> {
        let pane = self.panes.get_mut(pane_id)?;
        if pane.status == status {
            return None;
        }
        let previous = pane.status;
        pane.status = status;
        let (is_opening, kind, body_text) = match status {
            HerdrPaneStatus::Working => {
                if pane.in_turn {
                    return None;
                }
                pane.in_turn = true;
                let native_id = format!("start:{}:{occurred_at_ms}", pane.terminal);
                (true, "start", default_opening_line(&native_id))
            }
            HerdrPaneStatus::Blocked => {
                if previous == HerdrPaneStatus::Blocked {
                    return None;
                }
                pane.in_turn = true;
                (false, "blocked", "在等你确认。".to_string())
            }
            HerdrPaneStatus::Idle | HerdrPaneStatus::Done => {
                if !pane.in_turn {
                    return None;
                }
                pane.in_turn = false;
                (false, "done", "完成了。".to_string())
            }
            HerdrPaneStatus::Unknown => return None,
        };

        let native_id = format!("{kind}:{}:{occurred_at_ms}", pane.terminal);
        let speaker = SpeakerIdentity {
            source: PlatformId::Herdr.as_str().to_string(),
            session_id: format!("{}|{}", pane.agent, pane.project_key),
        };
        let scope = if self.local_scope.is_empty() {
            "local:default"
        } else {
            &self.local_scope
        };
        let ctx = HookDecodeContext {
            local_scope: scope.to_string(),
            ..Default::default()
        };
        Some(build_ingest_event(
            PlatformId::Herdr,
            speaker,
            &pane.terminal,
            native_id,
            is_opening,
            body_text,
            Some(occurred_at_ms.div_euclid(1000)),
            received_at_secs,
            &ctx,
        ))
    }

    pub fn ingest_ndjson_line(
        &mut self,
        raw_line: &[u8],
        default_ts_ms: i64,
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, IngestError> {
        if raw_line.len() > MAX_HERDR_LINE_BYTES {
            return Err(IngestError::PayloadTooLarge);
        }
        let val: Value = serde_json::from_slice(raw_line).map_err(|_| IngestError::InvalidJson)?;
        let obj = val.as_object().ok_or(IngestError::InvalidJson)?;

        if let Some(agents) = obj
            .get("result")
            .and_then(Value::as_object)
            .and_then(|r| r.get("agents"))
            .and_then(Value::as_array)
        {
            for item in agents {
                let Some(aobj) = item.as_object() else {
                    continue;
                };
                let Some(pane_id) = aobj.get("pane_id").and_then(Value::as_str) else {
                    continue;
                };
                let agent = aobj.get("agent").and_then(Value::as_str);
                let status = aobj
                    .get("agent_status")
                    .and_then(Value::as_str)
                    .map(HerdrPaneStatus::from_raw)
                    .unwrap_or(HerdrPaneStatus::Unknown);
                let cwd = aobj
                    .get("foreground_cwd")
                    .and_then(Value::as_str)
                    .or_else(|| aobj.get("cwd").and_then(Value::as_str));
                let terminal = aobj
                    .get("terminal_id")
                    .and_then(Value::as_str)
                    .unwrap_or(pane_id);
                let is_sub = Self::is_subagent_record(aobj);
                self.seed_pane(pane_id, agent, status, cwd, terminal, is_sub);
            }
            return Ok(Vec::new());
        }

        if obj.get("event").and_then(Value::as_str) == Some("pane.agent_status_changed") {
            let Some(data) = obj.get("data").and_then(Value::as_object) else {
                return Ok(Vec::new());
            };
            let Some(pane_id) = data.get("pane_id").and_then(Value::as_str) else {
                return Ok(Vec::new());
            };
            if Self::is_subagent_record(data) {
                self.panes.remove(pane_id);
                return Ok(Vec::new());
            }
            if let Some(agent_label) = data.get("agent").and_then(Value::as_str) {
                if !Self::speaks_for_agent(Some(agent_label)) {
                    self.panes.remove(pane_id);
                    return Ok(Vec::new());
                }
                if !self.panes.contains_key(pane_id) {
                    let cwd = data
                        .get("foreground_cwd")
                        .and_then(Value::as_str)
                        .or_else(|| data.get("cwd").and_then(Value::as_str));
                    let terminal = data
                        .get("terminal_id")
                        .and_then(Value::as_str)
                        .unwrap_or(pane_id);
                    self.seed_pane(
                        pane_id,
                        Some(agent_label),
                        HerdrPaneStatus::Idle,
                        cwd,
                        terminal,
                        false,
                    );
                }
            }
            let Some(status_str) = data.get("agent_status").and_then(Value::as_str) else {
                return Ok(Vec::new());
            };
            let ts_ms = data
                .get("timestamp_ms")
                .and_then(Value::as_i64)
                .unwrap_or(default_ts_ms);
            let status = HerdrPaneStatus::from_raw(status_str);
            return Ok(self
                .update_pane(pane_id, status, ts_ms, received_at_secs)
                .into_iter()
                .collect());
        }

        Ok(Vec::new())
    }
}

#[derive(Debug, Clone, Default)]
pub struct HerdrDecoder {
    pub local_scope: String,
}

impl SourceDecoder for HerdrDecoder {
    fn platform_id(&self) -> &'static str {
        PlatformId::Herdr.as_str()
    }

    fn decode_payload(
        &self,
        raw_json: &[u8],
        received_at_secs: i64,
    ) -> Result<Vec<IngestEvent>, String> {
        let scope = if self.local_scope.is_empty() {
            "local:default"
        } else {
            &self.local_scope
        };
        let mut feed = HerdrFeed::new(scope);
        let mut out = Vec::new();
        for line in raw_json.split(|&b| b == b'\n') {
            if line.iter().all(|b| b.is_ascii_whitespace()) {
                continue;
            }
            let events = feed
                .ingest_ndjson_line(line, received_at_secs * 1000, received_at_secs)
                .map_err(|e| e.as_message())?;
            out.extend(events);
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHttpRequest {
    pub agent: String,
    pub event: String,
    pub path: String,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireParseOutcome {
    Incomplete,
    Rejected(HookStatus),
    Authenticated(ParsedHttpRequest),
}

pub fn parse_and_authenticate_http_request(
    raw_wire: &[u8],
    tokens: &[String],
) -> WireParseOutcome {
    if raw_wire.len() > MAX_HOOK_WIRE_BYTES {
        return WireParseOutcome::Rejected(HookStatus::PayloadTooLarge);
    }
    let Some(header_end) = raw_wire.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if raw_wire.len() > MAX_HOOK_HEADER_BYTES {
            WireParseOutcome::Rejected(HookStatus::RequestHeaderFieldsTooLarge)
        } else {
            WireParseOutcome::Incomplete
        };
    };
    let body_start = header_end + 4;
    if body_start > MAX_HOOK_HEADER_BYTES {
        return WireParseOutcome::Rejected(HookStatus::RequestHeaderFieldsTooLarge);
    }
    let Ok(header_str) = std::str::from_utf8(&raw_wire[..header_end]) else {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    };
    let mut lines = header_str.split("\r\n");
    let Some(request_line) = lines.next() else {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    };
    let parts: Vec<&str> = request_line.split(' ').collect();
    if parts.len() != 3 || parts[2] != "HTTP/1.1" {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }
    if parts[0] != "POST" {
        return WireParseOutcome::Rejected(HookStatus::MethodNotAllowed);
    }
    let target = parts[1];
    if !target.starts_with('/') || target.starts_with("//") {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }

    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    for line in lines {
        let Some(colon) = line.find(':') else {
            return WireParseOutcome::Rejected(HookStatus::BadRequest);
        };
        let key = line[..colon].to_ascii_lowercase();
        if key.is_empty()
            || key.contains(' ')
            || key.contains('\t')
            || headers.contains_key(&key)
        {
            return WireParseOutcome::Rejected(HookStatus::BadRequest);
        }
        let val = line[colon + 1..].trim_matches(|c| c == ' ' || c == '\t');
        headers.insert(key, val.to_string());
    }

    if headers.contains_key("origin") || headers.contains_key("transfer-encoding") {
        return WireParseOutcome::Rejected(HookStatus::Forbidden);
    }

    let auth = headers
        .get("authorization")
        .map(String::as_bytes)
        .unwrap_or(&[]);
    let is_auth = tokens.iter().any(|t| {
        let expected = format!("Bearer {t}");
        constant_time_eq(expected.as_bytes(), auth)
    });
    if !is_auth {
        return WireParseOutcome::Rejected(HookStatus::Unauthorized);
    }

    let Some(cl_text) = headers.get("content-length") else {
        return WireParseOutcome::Rejected(HookStatus::LengthRequired);
    };
    if cl_text.is_empty() || !cl_text.bytes().all(|b| b.is_ascii_digit()) {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }
    let Ok(content_length) = cl_text.parse::<usize>() else {
        return WireParseOutcome::Rejected(HookStatus::PayloadTooLarge);
    };
    if content_length > MAX_HOOK_PAYLOAD_BYTES {
        return WireParseOutcome::Rejected(HookStatus::PayloadTooLarge);
    }

    let available = raw_wire.len() - body_start;
    if available < content_length {
        return WireParseOutcome::Incomplete;
    }
    if available != content_length {
        return WireParseOutcome::Rejected(HookStatus::BadRequest);
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    if path != "/hook" {
        return WireParseOutcome::Rejected(HookStatus::NotFound);
    }

    let mut agent_val: Option<String> = None;
    let mut event_val: Option<String> = None;
    if let Some(q) = query {
        for pair in q.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            match k {
                "agent" => {
                    if agent_val.is_some() {
                        return WireParseOutcome::Rejected(HookStatus::BadRequest);
                    }
                    agent_val = Some(v.to_string());
                }
                "event" => {
                    if event_val.is_some() {
                        return WireParseOutcome::Rejected(HookStatus::BadRequest);
                    }
                    event_val = Some(v.to_string());
                }
                _ => {}
            }
        }
    }

    WireParseOutcome::Authenticated(ParsedHttpRequest {
        agent: agent_val.unwrap_or_default(),
        event: event_val.unwrap_or_default(),
        path: path.to_string(),
        body: raw_wire[body_start..].to_vec(),
    })
}

#[derive(Debug, Clone)]
pub struct HookEndpoint {
    pub tokens: Vec<String>,
    pub context: HookDecodeContext,
    pub preview_mode: bool,
    pub announces_turn_start: bool,
    pub announces_turn_finish: bool,
}

impl Default for HookEndpoint {
    fn default() -> Self {
        Self {
            tokens: Vec::new(),
            context: HookDecodeContext::default(),
            preview_mode: false,
            announces_turn_start: true,
            announces_turn_finish: true,
        }
    }
}

fn is_platform_enabled_in_prefs(platform_id: &str, prefs: &SourcePreferences) -> bool {
    let Some(desc) = canonical_platforms().into_iter().find(|p| p.id == platform_id) else {
        return false;
    };
    !prefs.hook_disabled_sources.contains(platform_id)
        && (!desc.requires_opt_in || prefs.hook_enabled_sources.contains(platform_id))
}

impl HookEndpoint {
    pub fn process_wire_request(
        &self,
        raw_wire: &[u8],
        prefs: &SourcePreferences,
        known_report_ids: &mut BTreeSet<String>,
        received_at_secs: i64,
    ) -> (HookStatus, Vec<IngestEvent>) {
        let req = match parse_and_authenticate_http_request(raw_wire, &self.tokens) {
            WireParseOutcome::Incomplete => return (HookStatus::BadRequest, Vec::new()),
            WireParseOutcome::Rejected(status) => return (status, Vec::new()),
            WireParseOutcome::Authenticated(req) => req,
        };

        if req.agent == PlatformId::DeepSeekHarness.as_str() && !self.preview_mode {
            return (HookStatus::Gone, Vec::new());
        }

        let decision = match decode_hook_payload(
            &req.body,
            &req.agent,
            &req.event,
            &self.context,
            received_at_secs,
        ) {
            Ok(d) => d,
            Err(IngestError::Conflict) => return (HookStatus::Conflict, Vec::new()),
            Err(_) => return (HookStatus::UnprocessableContent, Vec::new()),
        };

        let events = match decision {
            DecodeDecision::Ignored(_) => return (HookStatus::Accepted, Vec::new()),
            DecodeDecision::Emitted(ev) if ev.is_empty() => {
                return (HookStatus::Accepted, Vec::new());
            }
            DecodeDecision::Emitted(ev) => ev,
        };

        let mut admitted = Vec::new();
        for ev in events {
            if !is_platform_enabled_in_prefs(&ev.agent.source, prefs) {
                return (HookStatus::Forbidden, Vec::new());
            }
            if ev.is_opening && !self.announces_turn_start {
                return (HookStatus::Accepted, Vec::new());
            }
            if !ev.is_opening && !self.announces_turn_finish {
                return (HookStatus::Accepted, Vec::new());
            }
            if !known_report_ids.insert(ev.report_id.clone()) {
                return (HookStatus::Ok, Vec::new());
            }
            admitted.push(ev);
        }

        (HookStatus::Created, admitted)
    }

    pub fn bind_loopback(port: u16) -> std::io::Result<TcpListener> {
        TcpListener::bind(("127.0.0.1", port))
    }

    pub fn serve_once(
        &self,
        listener: &TcpListener,
        prefs: &SourcePreferences,
        known_report_ids: &mut BTreeSet<String>,
        received_at_secs: i64,
    ) -> std::io::Result<(HookStatus, Vec<IngestEvent>)> {
        let (mut stream, _) = listener.accept()?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let status_and_events =
            self.handle_stream(&mut stream, prefs, known_report_ids, received_at_secs)?;
        Ok(status_and_events)
    }

    fn handle_stream(
        &self,
        stream: &mut TcpStream,
        prefs: &SourcePreferences,
        known_report_ids: &mut BTreeSet<String>,
        received_at_secs: i64,
    ) -> std::io::Result<(HookStatus, Vec<IngestEvent>)> {
        let mut buf = Vec::with_capacity(4096);
        let mut chunk = [0u8; 8192];
        loop {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                let status = HookStatus::BadRequest;
                let _ = stream.write_all(&status.to_http_wire());
                return Ok((status, Vec::new()));
            }
            buf.extend_from_slice(&chunk[..n]);
            match parse_and_authenticate_http_request(&buf, &self.tokens) {
                WireParseOutcome::Incomplete => continue,
                WireParseOutcome::Rejected(status) => {
                    stream.write_all(&status.to_http_wire())?;
                    return Ok((status, Vec::new()));
                }
                WireParseOutcome::Authenticated(_) => {
                    let (status, events) =
                        self.process_wire_request(&buf, prefs, known_report_ids, received_at_secs);
                    stream.write_all(&status.to_http_wire())?;
                    return Ok((status, events));
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HookInstallError {
    UnreadableSettings,
    Symlink,
    ChangedConcurrently,
    UnsupportedPlatform,
    SwitchedOff,
    EditedPluginRetained,
    IoError,
}

#[derive(Debug, Clone)]
pub struct HookInstaller {
    pub home: PathBuf,
    pub grok_home: PathBuf,
}

impl HookInstaller {
    pub const STANDARD_EVENTS: [&'static str; 2] = ["UserPromptSubmit", "Stop"];
    pub const ANTIGRAVITY_EVENTS: [&'static str; 2] = ["PreInvocation", "Stop"];
    pub const ANTIGRAVITY_GROUP: &'static str = "sonori";

    pub fn new(home: impl Into<PathBuf>, grok_home: Option<PathBuf>) -> Self {
        let home_path = home.into();
        let grok = grok_home.unwrap_or_else(|| home_path.join(".grok"));
        Self {
            home: home_path,
            grok_home: grok,
        }
    }

    pub fn script_path(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/Sonori/bin/sonori-hook.sh")
    }

    pub fn token_path(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/Sonori/hook-token")
    }

    pub fn config_path_for_active(&self, platform: PlatformId) -> Option<PathBuf> {
        match platform {
            PlatformId::ClaudeCode => Some(self.home.join(".claude/settings.json")),
            PlatformId::Codex => Some(self.home.join(".codex/hooks.json")),
            PlatformId::Antigravity => Some(self.home.join(".gemini/config/hooks.json")),
            PlatformId::GrokBuild => Some(self.grok_home.join("hooks/sonori.json")),
            PlatformId::ZCode => Some(self.home.join(".zcode/cli/config.json")),
            _ => None,
        }
    }

    pub fn config_path_for_legacy(&self, legacy: LegacyPlatformId) -> PathBuf {
        match legacy {
            LegacyPlatformId::Gemini => self.home.join(".gemini/settings.json"),
            LegacyPlatformId::Cursor => self.home.join(".cursor/hooks.json"),
            LegacyPlatformId::OpenCode => self.home.join(".config/opencode/plugins/sonori.js"),
        }
    }

    pub fn quoted_command(&self, platform_slug: &str) -> String {
        let escaped = self
            .script_path()
            .to_string_lossy()
            .replace('\'', "'\"'\"'");
        format!("'{escaped}' {platform_slug}")
    }

    pub fn command_for_event(&self, platform: PlatformId, event: &str) -> String {
        let base = self.quoted_command(platform.as_str());
        if platform == PlatformId::Antigravity {
            format!("{base} {event}")
        } else {
            base
        }
    }

    pub fn hook_entry(&self, platform: PlatformId, event: &str) -> Value {
        if platform == PlatformId::Antigravity {
            serde_json::json!({
                "type": "command",
                "command": self.command_for_event(platform, event),
                "timeout": 10
            })
        } else if platform == PlatformId::ZCode {
            serde_json::json!({
                "type": "process",
                "command": self.script_path().to_string_lossy(),
                "args": [platform.as_str()],
                "timeoutMs": 10000
            })
        } else {
            serde_json::json!({
                "type": "command",
                "command": self.command_for_event(platform, event)
            })
        }
    }

    fn events_for_platform(platform: PlatformId) -> &'static [&'static str] {
        if platform == PlatformId::Antigravity {
            &Self::ANTIGRAVITY_EVENTS
        } else {
            &Self::STANDARD_EVENTS
        }
    }

    fn is_entry(&self, platform: PlatformId, val: &Value, event: &str) -> bool {
        let Some(obj) = val.as_object() else {
            return false;
        };
        if platform == PlatformId::ZCode {
            let is_proc = obj.get("type").and_then(Value::as_str) == Some("process");
            let cmd_ok = obj.get("command").and_then(Value::as_str)
                == Some(self.script_path().to_string_lossy().as_ref());
            let args_ok = obj
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.len() == 1 && a[0].as_str() == Some(platform.as_str()))
                .unwrap_or(false);
            is_proc && cmd_ok && args_ok
        } else {
            obj.get("type").and_then(Value::as_str) == Some("command")
                && obj.get("command").and_then(Value::as_str)
                    == Some(&self.command_for_event(platform, event))
        }
    }

    fn is_legacy_zcode_entry(&self, platform: PlatformId, val: &Value) -> bool {
        if platform != PlatformId::ZCode {
            return false;
        }
        let Some(obj) = val.as_object() else {
            return false;
        };
        obj.get("type").and_then(Value::as_str) == Some("command")
            && obj.get("command").and_then(Value::as_str)
                == Some(&self.quoted_command(platform.as_str()))
    }

    fn owns_group(&self, platform: PlatformId, group: &Value, event: &str) -> bool {
        if platform == PlatformId::Antigravity {
            return self.is_entry(platform, group, event);
        }
        group
            .as_object()
            .and_then(|g| g.get("hooks"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .any(|h| self.is_entry(platform, h, event) || self.is_legacy_zcode_entry(platform, h))
            })
            .unwrap_or(false)
    }

    pub fn installed_events(&self, platform: PlatformId) -> Vec<&'static str> {
        let Some(path) = self.config_path_for_active(platform) else {
            return Vec::new();
        };
        let Ok((obj, _)) = self.read_json_file(&path) else {
            return Vec::new();
        };
        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let Some(hooks_obj) = obj.get(container_key).and_then(Value::as_object) else {
            return Vec::new();
        };
        let events_obj = if platform == PlatformId::ZCode {
            let Some(ev) = hooks_obj.get("events").and_then(Value::as_object) else {
                return Vec::new();
            };
            ev
        } else {
            hooks_obj
        };
        Self::events_for_platform(platform)
            .iter()
            .copied()
            .filter(|&ev| {
                events_obj
                    .get(ev)
                    .and_then(Value::as_array)
                    .map(|groups| groups.iter().any(|g| self.owns_group(platform, g, ev)))
                    .unwrap_or(false)
            })
            .collect()
    }

    pub fn is_installed(&self, platform: PlatformId) -> bool {
        let events = Self::events_for_platform(platform);
        !events.is_empty() && self.installed_events(platform).len() == events.len()
    }

    pub fn needs_upgrade(&self, platform: PlatformId) -> bool {
        let installed = self.installed_events(platform);
        let events = Self::events_for_platform(platform);
        !installed.is_empty() && installed.len() < events.len()
    }

    pub fn install(
        &self,
        platform: PlatformId,
        forwarder_script: &[u8],
    ) -> Result<(), HookInstallError> {
        let path = self
            .config_path_for_active(platform)
            .ok_or(HookInstallError::UnsupportedPlatform)?;
        self.check_no_symlinks(&path)?;
        let (mut root_obj, original_bytes) = self.read_json_file(&path)?;
        self.write_forwarder_script(forwarder_script)?;

        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let mut hooks_map = root_obj
            .get(container_key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut changed = false;

        if platform == PlatformId::ZCode {
            if hooks_map.get("enabled").and_then(Value::as_bool) == Some(false) {
                return Err(HookInstallError::SwitchedOff);
            }
            if !hooks_map.contains_key("enabled") {
                hooks_map.insert("enabled".to_string(), Value::Bool(true));
                changed = true;
            }
        }

        let mut events_map = if platform == PlatformId::ZCode {
            hooks_map
                .get("events")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        } else {
            hooks_map.clone()
        };

        for &event in Self::events_for_platform(platform) {
            let groups = events_map
                .get(event)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let cleaned = if platform == PlatformId::ZCode {
                let (c, did_clean) = self.remove_legacy_zcode_from_groups(&groups);
                if did_clean {
                    changed = true;
                }
                c
            } else {
                groups
            };

            let already_owns = cleaned
                .iter()
                .any(|g| self.owns_group(platform, g, event) && !self.has_legacy_zcode(platform, g));
            if already_owns {
                if cleaned.is_empty() {
                    events_map.remove(event);
                } else {
                    events_map.insert(event.to_string(), Value::Array(cleaned));
                }
                continue;
            }

            let mut updated = cleaned;
            let entry = self.hook_entry(platform, event);
            if platform == PlatformId::Antigravity {
                updated.push(entry);
            } else {
                updated.push(serde_json::json!({ "hooks": [entry] }));
            }
            events_map.insert(event.to_string(), Value::Array(updated));
            changed = true;
        }

        if !changed {
            return Ok(());
        }

        if platform == PlatformId::ZCode {
            hooks_map.insert("events".to_string(), Value::Object(events_map));
            root_obj.insert(container_key.to_string(), Value::Object(hooks_map));
        } else {
            root_obj.insert(container_key.to_string(), Value::Object(events_map));
        }

        self.write_json_checked(&path, &root_obj, original_bytes.as_deref())
    }

    pub fn uninstall(&self, platform: PlatformId) -> Result<(), HookInstallError> {
        let path = self
            .config_path_for_active(platform)
            .ok_or(HookInstallError::UnsupportedPlatform)?;
        self.check_no_symlinks(&path)?;
        let (mut root_obj, original_bytes) = self.read_json_file(&path)?;
        let Some(orig) = original_bytes else {
            return Ok(());
        };
        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let Some(mut hooks_map) = root_obj.get(container_key).and_then(Value::as_object).cloned()
        else {
            return Ok(());
        };
        let mut events_map = if platform == PlatformId::ZCode {
            hooks_map
                .get("events")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        } else {
            hooks_map.clone()
        };

        let mut changed = false;
        for &event in Self::events_for_platform(platform) {
            let Some(groups) = events_map.get(event).and_then(Value::as_array) else {
                continue;
            };
            if !groups.iter().any(|g| self.owns_group(platform, g, event)) {
                continue;
            }
            let kept: Vec<Value> = if platform == PlatformId::Antigravity {
                groups
                    .iter()
                    .filter(|g| !self.is_entry(platform, g, event))
                    .cloned()
                    .collect()
            } else {
                groups
                    .iter()
                    .filter_map(|group| {
                        let Some(mut gobj) = group.as_object().cloned() else {
                            return Some(group.clone());
                        };
                        if !self.owns_group(platform, group, event) {
                            return Some(group.clone());
                        }
                        let rest: Vec<Value> = gobj
                            .get("hooks")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter(|h| {
                                        !self.is_entry(platform, h, event)
                                            && !self.is_legacy_zcode_entry(platform, h)
                                    })
                                    .cloned()
                                    .collect()
                            })
                            .unwrap_or_default();
                        gobj.insert("hooks".to_string(), Value::Array(rest.clone()));
                        let only_hooks_or_matcher =
                            gobj.keys().all(|k| k == "hooks" || k == "matcher");
                        if rest.is_empty() && only_hooks_or_matcher {
                            None
                        } else {
                            Some(Value::Object(gobj))
                        }
                    })
                    .collect()
            };
            if kept.is_empty() {
                events_map.remove(event);
            } else {
                events_map.insert(event.to_string(), Value::Array(kept));
            }
            changed = true;
        }

        if !changed {
            return Ok(());
        }

        if platform == PlatformId::ZCode {
            if events_map.is_empty() {
                hooks_map.remove("events");
            } else {
                hooks_map.insert("events".to_string(), Value::Object(events_map));
            }
            if hooks_map.is_empty() {
                root_obj.remove(container_key);
            } else {
                root_obj.insert(container_key.to_string(), Value::Object(hooks_map));
            }
        } else if events_map.is_empty()
            || (platform == PlatformId::Antigravity
                && events_map.keys().all(|k| k == "enabled"))
        {
            root_obj.remove(container_key);
        } else {
            root_obj.insert(container_key.to_string(), Value::Object(events_map));
        }

        self.write_json_checked(&path, &root_obj, Some(&orig))
    }

    pub fn uninstall_legacy(&self, legacy: LegacyPlatformId) -> Result<(), HookInstallError> {
        let path = self.config_path_for_legacy(legacy);
        self.check_no_symlinks(&path)?;
        if !path.exists() {
            return Ok(());
        }
        match legacy {
            LegacyPlatformId::OpenCode => {
                let data = fs::read(&path).map_err(|_| HookInstallError::IoError)?;
                let digest = sha256_hex(&data);
                if !OPENCODE_RETIRED_PLUGIN_DIGESTS.contains(&digest.as_str()) {
                    return Err(HookInstallError::EditedPluginRetained);
                }
                let _ = self.write_backup(&path, &data)?;
                let after = fs::read(&path).map_err(|_| HookInstallError::IoError)?;
                if after != data {
                    return Err(HookInstallError::ChangedConcurrently);
                }
                fs::remove_file(&path).map_err(|_| HookInstallError::IoError)?;
                Ok(())
            }
            LegacyPlatformId::Gemini | LegacyPlatformId::Cursor => {
                let (mut root_obj, original_bytes) = self.read_json_file(&path)?;
                let Some(orig) = original_bytes else {
                    return Ok(());
                };
                let Some(mut hooks_map) = root_obj.get("hooks").and_then(Value::as_object).cloned()
                else {
                    return Ok(());
                };
                let events: &[&str] = if legacy == LegacyPlatformId::Gemini {
                    &["AfterAgent"]
                } else {
                    &["afterAgentResponse", "stop"]
                };
                let cmd = self.quoted_command(legacy.as_str());
                let mut changed = false;
                for &ev in events {
                    let Some(entries) = hooks_map.get(ev).and_then(Value::as_array) else {
                        continue;
                    };
                    if legacy == LegacyPlatformId::Cursor {
                        let kept: Vec<Value> = entries
                            .iter()
                            .filter(|e| {
                                e.as_object()
                                    .and_then(|o| o.get("command"))
                                    .and_then(Value::as_str)
                                    != Some(&cmd)
                            })
                            .cloned()
                            .collect();
                        if kept.len() != entries.len() {
                            hooks_map.insert(ev.to_string(), Value::Array(kept));
                            changed = true;
                        }
                    } else {
                        let mut new_groups = Vec::new();
                        for group in entries {
                            let Some(mut gobj) = group.as_object().cloned() else {
                                new_groups.push(group.clone());
                                continue;
                            };
                            let Some(harr) = gobj.get("hooks").and_then(Value::as_array) else {
                                new_groups.push(group.clone());
                                continue;
                            };
                            let rest: Vec<Value> = harr
                                .iter()
                                .filter(|h| {
                                    !(h.as_object()
                                        .and_then(|o| o.get("type"))
                                        .and_then(Value::as_str)
                                        == Some("command")
                                        && h.as_object()
                                            .and_then(|o| o.get("command"))
                                            .and_then(Value::as_str)
                                            == Some(&cmd))
                                })
                                .cloned()
                                .collect();
                            if rest.len() != harr.len() {
                                changed = true;
                                gobj.insert("hooks".to_string(), Value::Array(rest.clone()));
                                let only_hooks_or_matcher =
                                    gobj.keys().all(|k| k == "hooks" || k == "matcher");
                                if !rest.is_empty() || !only_hooks_or_matcher {
                                    new_groups.push(Value::Object(gobj));
                                }
                            } else {
                                new_groups.push(group.clone());
                            }
                        }
                        hooks_map.insert(ev.to_string(), Value::Array(new_groups));
                    }
                }
                if !changed {
                    return Ok(());
                }
                root_obj.insert("hooks".to_string(), Value::Object(hooks_map));
                self.write_json_checked(&path, &root_obj, Some(&orig))
            }
        }
    }

    fn has_legacy_zcode(&self, platform: PlatformId, group: &Value) -> bool {
        group
            .as_object()
            .and_then(|g| g.get("hooks"))
            .and_then(Value::as_array)
            .map(|arr| arr.iter().any(|h| self.is_legacy_zcode_entry(platform, h)))
            .unwrap_or(false)
    }

    fn remove_legacy_zcode_from_groups(&self, groups: &[Value]) -> (Vec<Value>, bool) {
        let mut out = Vec::new();
        let mut changed = false;
        for group in groups {
            let Some(mut gobj) = group.as_object().cloned() else {
                out.push(group.clone());
                continue;
            };
            let Some(hooks) = gobj.get("hooks").and_then(Value::as_array) else {
                out.push(group.clone());
                continue;
            };
            let rest: Vec<Value> = hooks
                .iter()
                .filter(|h| !self.is_legacy_zcode_entry(PlatformId::ZCode, h))
                .cloned()
                .collect();
            if rest.len() != hooks.len() {
                changed = true;
                gobj.insert("hooks".to_string(), Value::Array(rest.clone()));
                let only_hooks_or_matcher = gobj.keys().all(|k| k == "hooks" || k == "matcher");
                if !rest.is_empty() || !only_hooks_or_matcher {
                    out.push(Value::Object(gobj));
                }
            } else {
                out.push(group.clone());
            }
        }
        (out, changed)
    }

    fn check_no_symlinks(&self, target: &Path) -> Result<(), HookInstallError> {
        let base = if target.starts_with(&self.grok_home) && !target.starts_with(&self.home) {
            &self.grok_home
        } else {
            &self.home
        };
        if has_symlink_component(base, target)
            || has_symlink_component(&self.home, &self.script_path())
        {
            return Err(HookInstallError::Symlink);
        }
        Ok(())
    }

    fn read_json_file(&self, path: &Path) -> Result<(Map<String, Value>, Option<Vec<u8>>), HookInstallError> {
        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(HookInstallError::Symlink);
            }
        } else {
            return Ok((Map::new(), None));
        }
        let data = fs::read(path).map_err(|_| HookInstallError::UnreadableSettings)?;
        if data.iter().all(|&b| matches!(b, b'\t' | b'\n' | b'\r' | b' ')) {
            return Ok((Map::new(), Some(data)));
        }
        let val: Value =
            serde_json::from_slice(&data).map_err(|_| HookInstallError::UnreadableSettings)?;
        let obj = val
            .as_object()
            .cloned()
            .ok_or(HookInstallError::UnreadableSettings)?;
        Ok((obj, Some(data)))
    }

    fn write_forwarder_script(&self, forwarder: &[u8]) -> Result<(), HookInstallError> {
        let script = self.script_path();
        if has_symlink_component(&self.home, &script) {
            return Err(HookInstallError::Symlink);
        }
        let Some(parent) = script.parent() else {
            return Err(HookInstallError::IoError);
        };
        fs::create_dir_all(parent).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|_| HookInstallError::IoError)?;
        if let Ok(meta) = fs::symlink_metadata(&script) {
            if meta.file_type().is_symlink() {
                return Err(HookInstallError::Symlink);
            }
        }
        let current = fs::read(&script).ok();
        if current.as_deref() != Some(forwarder) {
            fs::write(&script, forwarder).map_err(|_| HookInstallError::IoError)?;
        }
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700))
            .map_err(|_| HookInstallError::IoError)?;
        Ok(())
    }

    fn write_backup(&self, path: &Path, raw: &[u8]) -> Result<PathBuf, HookInstallError> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let bak_name = format!(
            "{}.bak.sonori-{nanos}",
            path.file_name().and_then(|s| s.to_str()).unwrap_or("config")
        );
        let bak_path = path.with_file_name(bak_name);
        fs::write(&bak_path, raw).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(&bak_path, fs::Permissions::from_mode(0o600))
            .map_err(|_| HookInstallError::IoError)?;
        Ok(bak_path)
    }

    fn write_json_checked(
        &self,
        path: &Path,
        obj: &Map<String, Value>,
        original: Option<&[u8]>,
    ) -> Result<(), HookInstallError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|_| HookInstallError::IoError)?;
        }
        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(HookInstallError::Symlink);
            }
        }
        let current = fs::read(path).ok();
        if current.as_deref() != original {
            return Err(HookInstallError::ChangedConcurrently);
        }
        let mut encoded =
            serde_json::to_vec_pretty(&Value::Object(obj.clone())).map_err(|_| HookInstallError::IoError)?;
        encoded.push(b'\n');
        if current.as_deref() == Some(encoded.as_slice()) {
            return Ok(());
        }
        if let Some(orig) = original {
            self.write_backup(path, orig)?;
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_path = path.with_file_name(format!(".sonori-tmp-{nanos}"));
        fs::write(&tmp_path, &encoded).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))
            .map_err(|_| HookInstallError::IoError)?;
        let current_after = fs::read(path).ok();
        if current_after.as_deref() != original {
            let _ = fs::remove_file(&tmp_path);
            return Err(HookInstallError::ChangedConcurrently);
        }
        fs::rename(&tmp_path, path).map_err(|_| HookInstallError::IoError)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(1);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let base = std::env::temp_dir()
                .canonicalize()
                .unwrap_or_else(|_| std::env::temp_dir());
            let dir = base.join(format!("sonori-ingest-{label}-{pid}-{seq}"));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create temp dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenIngestFile {
        webhook_vectors: Vec<WebhookVector>,
        antigravity_vectors: Vec<AntigravityVector>,
        dsh_vectors: Vec<DshVector>,
        grok_bot_vectors: Vec<GrokBotVector>,
        herdr_vectors: Vec<HerdrVector>,
        http_wire_vectors: Vec<HttpWireVector>,
        installer_vectors: Vec<InstallerVector>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct WebhookVector {
        id: String,
        agent: String,
        event: String,
        received_at_secs: i64,
        payload: Value,
        expect_outcome: String,
        expected_source: Option<String>,
        expected_session: Option<String>,
        expected_native_id: Option<String>,
        expected_native_id_prefix: Option<String>,
        expected_is_opening: Option<bool>,
        expected_body: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AntigravityVector {
        id: String,
        event: String,
        home: String,
        payload: Value,
        compact_lines: Vec<String>,
        full_lines: Vec<String>,
        symlink_paths: Vec<String>,
        expect_outcome: String,
        expected_is_opening: Option<bool>,
        expected_body: Option<String>,
        expected_rejection: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DshExpectedEvent {
        native_id: String,
        is_opening: bool,
        body: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DshVector {
        id: String,
        since_ms: Option<i64>,
        baseline_frame_count: Option<usize>,
        frames: Option<Vec<Vec<String>>>,
        expected_events: Option<Vec<DshExpectedEvent>>,
        raw_frame_hex: Option<String>,
        expect_scan_error: Option<bool>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GrokBotExpectedEvent {
        native_id: String,
        speaker_session: String,
        is_opening: bool,
        body: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GrokBotVector {
        id: String,
        since_ms: i64,
        account: String,
        bot: String,
        roster_blob: Value,
        transcript_blob: Value,
        expected_events: Vec<GrokBotExpectedEvent>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct HerdrVector {
        id: String,
        ndjson_lines: Vec<String>,
        expected_events: Vec<GrokBotExpectedEvent>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct HttpWireVector {
        id: String,
        method: String,
        target: String,
        headers: Vec<(String, String)>,
        body: String,
        #[serde(default)]
        seed_duplicate: bool,
        disable_platform: Option<String>,
        expected_status: u16,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct InstallerVector {
        id: String,
        platform: String,
        #[serde(default)]
        use_custom_grok_home: bool,
        initial_json: Value,
        #[serde(default)]
        seed_legacy_z_code_command: bool,
        expect_installed: Option<bool>,
        expect_error: Option<String>,
    }

    fn load_golden() -> GoldenIngestFile {
        let raw = include_str!("../../../Tests/golden/ingest_payloads.json");
        serde_json::from_str(raw).expect("parse ingest_payloads.json")
    }

    fn decode_hex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
            .collect()
    }

    #[test]
    fn sha256_and_base32_and_iso8601_primitives_match_rfc_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(constant_time_eq(b"Bearer secret-token", b"Bearer secret-token"));
        assert!(!constant_time_eq(b"Bearer secret-token", b"Bearer wrong-token!"));

        let key = "sand.client.slice.account.acct1.roster.last-roster";
        let encoded = base32_encode_lower(key);
        assert_eq!(base32_decode_utf8(&encoded).as_deref(), Some(key));

        assert_eq!(parse_iso8601_secs("2026-10-19T12:00:00Z"), Some(1_792_411_200));
        assert_eq!(
            parse_iso8601_secs("2026-10-19T20:00:00.250+08:00"),
            Some(1_792_411_200)
        );
        assert_eq!(
            parse_iso8601_ms("2026-10-19T20:00:00.250+08:00"),
            Some(1_792_411_200_250)
        );
    }

    #[test]
    fn zstd_raw_and_rle_scanner_and_decompressor_roundtrip() {
        let payload = b"{\"type\":\"session\",\"version\":4,\"id\":\"s1\"}\n";
        let frame = encode_zstd_raw_frame(payload, true);
        assert_eq!(scan_zstd_frame_end(&frame, 0), Ok(Some(frame.len())));
        assert_eq!(scan_zstd_frame_end(&frame[..frame.len() - 2], 0), Ok(None));
        assert_eq!(decompress_zstd_frame(&frame).as_deref(), Ok(&payload[..]));

        let rle = encode_zstd_rle_frame(b'A', 64);
        assert_eq!(scan_zstd_frame_end(&rle, 0), Ok(Some(rle.len())));
        assert_eq!(decompress_zstd_frame(&rle), Ok(vec![b'A'; 64]));
    }

    #[test]
    fn golden_webhook_vectors_cover_cindy_claude_codex_grok_and_zcode() {
        let golden = load_golden();
        assert!(golden.webhook_vectors.len() >= 12);
        let ctx = HookDecodeContext::default();
        for vec in golden.webhook_vectors {
            let raw = serde_json::to_vec(&vec.payload).expect("serialize payload");
            let res = decode_hook_payload(&raw, &vec.agent, &vec.event, &ctx, vec.received_at_secs);
            match vec.expect_outcome.as_str() {
                "emitted" => {
                    let DecodeDecision::Emitted(events) =
                        res.unwrap_or_else(|e| panic!("vector {} failed: {:?}", vec.id, e))
                    else {
                        panic!("vector {} expected emitted, got ignored", vec.id);
                    };
                    assert_eq!(events.len(), 1, "vector {}", vec.id);
                    let ev = &events[0];
                    if let Some(src) = &vec.expected_source {
                        assert_eq!(&ev.agent.source, src, "vector {}", vec.id);
                    }
                    if let Some(sess) = &vec.expected_session {
                        assert_eq!(&ev.agent.session_id, sess, "vector {}", vec.id);
                    }
                    if let Some(nid) = &vec.expected_native_id {
                        let scope = PlatformId::from_slug(&ev.agent.source)
                            .unwrap()
                            .account_scope(&ctx.local_scope);
                        let expected_rid = IngestEvent::canonical_report_id(
                            &ev.agent.source,
                            &scope,
                            &ev.agent.session_id,
                            nid,
                        );
                        assert_eq!(&ev.report_id, &expected_rid, "vector {}", vec.id);
                    }
                    if let Some(prefix) = &vec.expected_native_id_prefix {
                        assert!(
                            ev.report_id.contains(prefix),
                            "vector {} report_id {} missing prefix {}",
                            vec.id,
                            ev.report_id,
                            prefix
                        );
                    }
                    if let Some(open) = vec.expected_is_opening {
                        assert_eq!(ev.is_opening, open, "vector {}", vec.id);
                    }
                    if let Some(body) = &vec.expected_body {
                        assert_eq!(&ev.body_text, body, "vector {}", vec.id);
                    }
                }
                "ignored" => {
                    assert!(
                        matches!(res, Ok(DecodeDecision::Ignored(_))),
                        "vector {} expected ignored, got {:?}",
                        vec.id,
                        res
                    );
                }
                "error" => {
                    assert!(res.is_err(), "vector {} expected error, got {:?}", vec.id, res);
                }
                other => panic!("unknown outcome {other}"),
            }
        }
    }

    #[test]
    fn golden_antigravity_dual_track_and_path_jail_vectors() {
        let golden = load_golden();
        assert!(golden.antigravity_vectors.len() >= 6);
        for vec in golden.antigravity_vectors {
            let mut ctx = HookDecodeContext {
                local_scope: "local:test".to_string(),
                home_dir: PathBuf::from(&vec.home),
                in_memory_transcripts: BTreeMap::new(),
                symlink_paths: vec.symlink_paths.iter().map(PathBuf::from).collect(),
            };
            if let Some(tp) = vec.payload.get("transcriptPath").and_then(Value::as_str) {
                let p = PathBuf::from(tp);
                if let Some(parent) = p.parent() {
                    if !vec.compact_lines.is_empty() {
                        ctx.in_memory_transcripts.insert(
                            parent.join("transcript.jsonl"),
                            (vec.compact_lines.join("\n") + "\n").into_bytes(),
                        );
                    }
                    if !vec.full_lines.is_empty() {
                        ctx.in_memory_transcripts.insert(
                            parent.join("transcript_full.jsonl"),
                            (vec.full_lines.join("\n") + "\n").into_bytes(),
                        );
                    }
                }
            }
            let raw = serde_json::to_vec(&vec.payload).expect("serialize payload");
            let res = decode_hook_payload(&raw, "antigravity", &vec.event, &ctx, 1_792_411_200);
            match vec.expect_outcome.as_str() {
                "emitted" => {
                    let DecodeDecision::Emitted(events) =
                        res.unwrap_or_else(|e| panic!("vector {} failed: {:?}", vec.id, e))
                    else {
                        panic!("vector {} expected emitted", vec.id);
                    };
                    assert_eq!(events.len(), 1, "vector {}", vec.id);
                    assert_eq!(events[0].is_opening, vec.expected_is_opening.unwrap());
                    assert_eq!(&events[0].body_text, vec.expected_body.as_ref().unwrap());
                }
                "ignored" => {
                    assert!(
                        matches!(res, Ok(DecodeDecision::Ignored(_))),
                        "vector {} expected ignored, got {:?}",
                        vec.id,
                        res
                    );
                }
                "error" => {
                    let err = res.expect_err(&format!("vector {} expected error", vec.id));
                    if let Some(expected_rej) = &vec.expected_rejection {
                        assert_eq!(
                            err.as_message(),
                            format!("antigravity:{expected_rej}"),
                            "vector {}",
                            vec.id
                        );
                    }
                }
                other => panic!("unknown outcome {other}"),
            }
        }
    }

    #[test]
    fn golden_dsh_zstd_incremental_frames_and_corrupt_header_vectors() {
        let golden = load_golden();
        assert!(golden.dsh_vectors.len() >= 7);
        for vec in golden.dsh_vectors {
            if let Some(hex) = &vec.raw_frame_hex {
                let raw = decode_hex(hex);
                let res = scan_zstd_frame_end(&raw, 0);
                assert_eq!(
                    res.is_err(),
                    vec.expect_scan_error.unwrap_or(false),
                    "vector {}",
                    vec.id
                );
                continue;
            }
            let mut feed = DshSessionFeed::new(vec.since_ms.unwrap_or(0), "local:test");
            let frames = vec.frames.as_ref().expect("frames present");
            let baseline_count = vec.baseline_frame_count.unwrap_or(0);
            let mut file_bytes = Vec::new();
            let mut baseline_offset = 0;
            for (idx, lines) in frames.iter().enumerate() {
                let payload = lines.join("\n") + "\n";
                let encoded = encode_zstd_raw_frame(payload.as_bytes(), true);
                file_bytes.extend_from_slice(&encoded);
                if idx + 1 == baseline_count {
                    baseline_offset = file_bytes.len();
                }
            }
            feed.record_baseline("session.v4.jsonl.zstd", baseline_offset)
                .expect("record baseline");

            if file_bytes.len() > 4 && baseline_count < frames.len() {
                let partial = &file_bytes[..file_bytes.len() - 3];
                let early = feed
                    .ingest_zstd_bytes("session.v4.jsonl.zstd", partial, 1_792_411_200)
                    .expect("partial read ok");
                assert!(early.is_empty(), "partial trailing frame must wait: {}", vec.id);
            }

            let emitted = feed
                .ingest_zstd_bytes("session.v4.jsonl.zstd", &file_bytes, 1_792_411_200)
                .expect("full read ok");
            let expected = vec.expected_events.as_ref().expect("expectedEvents");
            assert_eq!(emitted.len(), expected.len(), "vector {}", vec.id);
            for (ev, exp) in emitted.iter().zip(expected.iter()) {
                assert!(
                    ev.report_id.ends_with(&format!(":{}" , exp.native_id)),
                    "vector {} report_id {} vs {}",
                    vec.id,
                    ev.report_id,
                    exp.native_id
                );
                assert_eq!(ev.is_opening, exp.is_opening, "vector {}", vec.id);
                assert_eq!(ev.body_text, exp.body, "vector {}", vec.id);
            }
            let reread = feed
                .ingest_zstd_bytes("session.v4.jsonl.zstd", &file_bytes, 1_792_411_200)
                .expect("reread ok");
            assert!(reread.is_empty(), "unchanged offset must emit nothing");
        }
    }

    #[test]
    fn golden_grok_bot_base32_and_transcript_vectors() {
        let golden = load_golden();
        assert!(golden.grok_bot_vectors.len() >= 2);
        for vec in golden.grok_bot_vectors {
            let roster_kind = GrokBotBlobKind::Roster {
                account: vec.account.clone(),
            };
            let roster_file = encode_grok_bot_blob_filename(&roster_kind);
            assert_eq!(classify_grok_bot_blob(&roster_file), Some(roster_kind));

            let transcript_kind = GrokBotBlobKind::Transcript {
                account: vec.account.clone(),
                bot: vec.bot.clone(),
            };
            let transcript_file = encode_grok_bot_blob_filename(&transcript_kind);
            assert_eq!(classify_grok_bot_blob(&transcript_file), Some(transcript_kind));

            let mut feed = GrokBotFeed::new(vec.since_ms, "local:test");
            let roster_bytes = serde_json::to_vec(&vec.roster_blob).unwrap();
            feed.ingest_roster_blob(&vec.account, &roster_bytes)
                .expect("ingest roster");
            let transcript_bytes = serde_json::to_vec(&vec.transcript_blob).unwrap();
            let emitted = feed
                .ingest_transcript_blob(&vec.account, &vec.bot, &transcript_bytes, 1_792_411_200)
                .expect("ingest transcript");
            assert_eq!(emitted.len(), vec.expected_events.len(), "vector {}", vec.id);
            for (ev, exp) in emitted.iter().zip(vec.expected_events.iter()) {
                assert_eq!(ev.agent.session_id, exp.speaker_session, "vector {}", vec.id);
                assert!(ev.report_id.ends_with(&format!(":{}", exp.native_id)));
                assert_eq!(ev.is_opening, exp.is_opening);
                assert_eq!(ev.body_text, exp.body);
            }
            let second_pass = feed
                .ingest_transcript_blob(&vec.account, &vec.bot, &transcript_bytes, 1_792_411_200)
                .expect("second pass");
            assert!(second_pass.is_empty(), "last_seq must deduplicate unchanged entries");
        }
    }

    #[test]
    fn golden_herdr_state_machine_vectors() {
        let golden = load_golden();
        assert!(!golden.herdr_vectors.is_empty());
        for vec in golden.herdr_vectors {
            let mut feed = HerdrFeed::new("local:test");
            let mut emitted = Vec::new();
            for line in &vec.ndjson_lines {
                let evs = feed
                    .ingest_ndjson_line(line.as_bytes(), 10_000, 1_792_411_200)
                    .expect("ingest herdr line");
                emitted.extend(evs);
            }
            assert_eq!(emitted.len(), vec.expected_events.len(), "vector {}", vec.id);
            for (ev, exp) in emitted.iter().zip(vec.expected_events.iter()) {
                assert_eq!(ev.agent.session_id, exp.speaker_session, "vector {}", vec.id);
                assert!(ev.report_id.ends_with(&format!(":{}", exp.native_id)));
                assert_eq!(ev.is_opening, exp.is_opening);
                assert_eq!(ev.body_text, exp.body);
            }
        }
    }

    #[test]
    fn golden_http_wire_vectors_and_live_loopback_socket_roundtrip() {
        let golden = load_golden();
        assert!(golden.http_wire_vectors.len() >= 13);
        let token = "test-secret-token-1234567890123456".to_string();
        let endpoint = HookEndpoint {
            tokens: vec![token.clone()],
            context: HookDecodeContext::default(),
            preview_mode: false,
            announces_turn_start: true,
            announces_turn_finish: true,
        };

        for vec in golden.http_wire_vectors {
            let mut prefs = SourcePreferences::default();
            for p in PlatformId::ALL {
                prefs.hook_enabled_sources.insert(p.as_str().to_string());
            }
            if let Some(disabled) = &vec.disable_platform {
                prefs.hook_enabled_sources.remove(disabled);
                prefs.hook_disabled_sources.insert(disabled.clone());
            }

            let mut wire = format!("{} {} HTTP/1.1\r\n", vec.method, vec.target);
            for (k, v) in &vec.headers {
                wire.push_str(&format!("{k}: {v}\r\n"));
            }
            wire.push_str(&format!("Content-Length: {}\r\n\r\n{}", vec.body.len(), vec.body));

            let mut known = BTreeSet::new();
            if vec.seed_duplicate {
                let _ = endpoint.process_wire_request(
                    wire.as_bytes(),
                    &prefs,
                    &mut known,
                    1_792_411_200,
                );
            }
            let (status, _) = endpoint.process_wire_request(
                wire.as_bytes(),
                &prefs,
                &mut known,
                1_792_411_200,
            );
            assert_eq!(status.code(), vec.expected_status, "vector {}", vec.id);
        }

        let listener = HookEndpoint::bind_loopback(0).expect("bind 127.0.0.1:0");
        let addr = listener.local_addr().expect("local addr");
        let server_ep = endpoint.clone();
        let handle = thread::spawn(move || {
            let mut prefs = SourcePreferences::default();
            prefs.hook_enabled_sources.insert("codex".to_string());
            let mut known = BTreeSet::new();
            server_ep
                .serve_once(&listener, &mut prefs, &mut known, 1_792_411_200)
                .expect("serve once")
        });

        let body = "{\"hook_event_name\":\"Stop\",\"session_id\":\"live-s1\",\"turn_id\":\"live-t1\",\"last_assistant_message\":\"Socket hello\"}";
        let req = format!(
            "POST /hook?agent=codex HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut client = TcpStream::connect(addr).expect("connect loopback");
        client.write_all(req.as_bytes()).expect("write request");
        let mut resp = String::new();
        client.read_to_string(&mut resp).expect("read response");
        assert!(resp.starts_with("HTTP/1.1 201 Created\r\n"));

        let (status, events) = handle.join().expect("server thread join");
        assert_eq!(status, HookStatus::Created);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].body_text, "Socket hello");
    }

    #[test]
    fn golden_installer_vectors_and_legacy_cleanup_in_isolated_temp_home() {
        let golden = load_golden();
        assert!(golden.installer_vectors.len() >= 6);
        let forwarder = b"#!/bin/bash\nexit 0\n";

        for vec in golden.installer_vectors {
            let tmp = TempDirGuard::new(&vec.id);
            let grok_home = if vec.use_custom_grok_home {
                Some(tmp.path.join("custom-grok"))
            } else {
                None
            };
            let installer = HookInstaller::new(&tmp.path, grok_home.clone());
            let platform = PlatformId::from_slug(&vec.platform).expect("valid platform");
            let cfg_path = installer.config_path_for_active(platform).expect("config path");

            let mut init_val = vec.initial_json.clone();
            if vec.seed_legacy_z_code_command {
                let cmd = installer.quoted_command("zcode");
                init_val["hooks"]["events"] = serde_json::json!({
                    "Stop": [
                        { "hooks": [{ "type": "command", "command": "other" }] },
                        { "hooks": [{ "type": "command", "command": cmd }] }
                    ]
                });
            }
            if !init_val.as_object().unwrap().is_empty() {
                fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
                fs::write(&cfg_path, serde_json::to_vec_pretty(&init_val).unwrap()).unwrap();
            }

            let res = installer.install(platform, forwarder);
            if let Some(expected_err) = &vec.expect_error {
                assert_eq!(expected_err, "switchedOff");
                assert_eq!(res, Err(HookInstallError::SwitchedOff), "vector {}", vec.id);
                continue;
            }
            res.unwrap_or_else(|e| panic!("vector {} install failed: {:?}", vec.id, e));
            assert_eq!(
                installer.is_installed(platform),
                vec.expect_installed.unwrap_or(true),
                "vector {}",
                vec.id
            );

            let bytes_after_first = fs::read(&cfg_path).unwrap();
            installer
                .install(platform, forwarder)
                .expect("idempotent second install");
            let bytes_after_second = fs::read(&cfg_path).unwrap();
            assert_eq!(
                bytes_after_first, bytes_after_second,
                "idempotent install must not rewrite {}",
                vec.id
            );

            installer.uninstall(platform).expect("uninstall");
            assert!(!installer.is_installed(platform), "vector {}", vec.id);
            let after_uninstall_text = fs::read_to_string(&cfg_path).unwrap();
            assert!(
                !after_uninstall_text.contains("sonori-hook.sh"),
                "uninstall must remove sonori-hook.sh from {}",
                vec.id
            );
        }

        let tmp = TempDirGuard::new("legacy-and-symlink");
        let installer = HookInstaller::new(&tmp.path, None);
        let gemini_path = installer.config_path_for_legacy(LegacyPlatformId::Gemini);
        fs::create_dir_all(gemini_path.parent().unwrap()).unwrap();
        let cmd = installer.quoted_command("gemini");
        let gemini_json = serde_json::json!({
            "theme": "keep",
            "hooks": {
                "AfterAgent": [{
                    "hooks": [
                        { "type": "command", "command": cmd },
                        { "type": "command", "command": "keep-other" }
                    ]
                }]
            }
        });
        fs::write(&gemini_path, serde_json::to_vec_pretty(&gemini_json).unwrap()).unwrap();
        installer
            .uninstall_legacy(LegacyPlatformId::Gemini)
            .expect("uninstall legacy gemini");
        let cleaned_gemini: Value =
            serde_json::from_slice(&fs::read(&gemini_path).unwrap()).unwrap();
        assert_eq!(cleaned_gemini["theme"], "keep");
        assert_eq!(
            cleaned_gemini["hooks"]["AfterAgent"][0]["hooks"],
            serde_json::json!([{ "type": "command", "command": "keep-other" }])
        );

        let opencode_path = installer.config_path_for_legacy(LegacyPlatformId::OpenCode);
        fs::create_dir_all(opencode_path.parent().unwrap()).unwrap();
        fs::write(&opencode_path, b"// user edited plugin").unwrap();
        assert_eq!(
            installer.uninstall_legacy(LegacyPlatformId::OpenCode),
            Err(HookInstallError::EditedPluginRetained)
        );
        assert!(opencode_path.exists());

        #[cfg(unix)]
        {
            let target = tmp.path.join("real-target.json");
            fs::write(&target, b"{}").unwrap();
            let codex_path = installer.config_path_for_active(PlatformId::Codex).unwrap();
            fs::create_dir_all(codex_path.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&target, &codex_path).unwrap();
            assert_eq!(
                installer.install(PlatformId::Codex, forwarder),
                Err(HookInstallError::Symlink)
            );
        }
    }

    #[test]
    fn all_nine_source_decoders_implement_trait_uniformly() {
        let decoders: Vec<Box<dyn SourceDecoder>> = vec![
            Box::new(CindyDecoder::default()),
            Box::new(ClaudeCodeDecoder::default()),
            Box::new(CodexDecoder::default()),
            Box::new(DeepSeekHarnessDecoder::default()),
            Box::new(AntigravityDecoder::default()),
            Box::new(GrokBuildDecoder::default()),
            Box::new(ZCodeDecoder::default()),
            Box::new(GrokBotDecoder::default()),
            Box::new(HerdrDecoder::default()),
        ];
        let ids: Vec<&str> = decoders.iter().map(|d| d.platform_id()).collect();
        let canonical: Vec<String> = canonical_platforms().into_iter().map(|p| p.id).collect();
        let canonical_refs: Vec<&str> = canonical.iter().map(String::as_str).collect();
        assert_eq!(ids, canonical_refs);
    }
}
