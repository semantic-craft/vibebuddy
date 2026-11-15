use crate::{PrefixMode, SummaryForm};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpeakerDeliveryConfig {
    pub rate_milli: u16,
    pub volume_milli: u16,
    pub muted: bool,
    pub persona_id: Option<String>,
    pub delivery_id: Option<String>,
    pub custom_delivery_cue: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_shape: Option<SummaryForm>,
}

impl Default for SpeakerDeliveryConfig {
    fn default() -> Self {
        Self {
            rate_milli: 1000,
            volume_milli: 1000,
            muted: false,
            persona_id: None,
            delivery_id: None,
            custom_delivery_cue: String::new(),
            reading_shape: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpeakerDeliveryOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_milli: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume_milli: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_delivery_cue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_shape: Option<SummaryForm>,
}

impl SpeakerDeliveryOverride {
    pub fn is_empty(&self) -> bool {
        self.rate_milli.is_none()
            && self.volume_milli.is_none()
            && self.muted.is_none()
            && self.persona_id.is_none()
            && self.delivery_id.is_none()
            && self.custom_delivery_cue.is_none()
            && self.reading_shape.is_none()
    }

    pub fn resolve_with(&self, fallback: Option<&Self>) -> SpeakerDeliveryConfig {
        let base = SpeakerDeliveryConfig::default();
        SpeakerDeliveryConfig {
            rate_milli: self
                .rate_milli
                .or_else(|| fallback.and_then(|f| f.rate_milli))
                .unwrap_or(base.rate_milli),
            volume_milli: self
                .volume_milli
                .or_else(|| fallback.and_then(|f| f.volume_milli))
                .unwrap_or(base.volume_milli),
            muted: self
                .muted
                .or_else(|| fallback.and_then(|f| f.muted))
                .unwrap_or(base.muted),
            persona_id: self
                .persona_id
                .clone()
                .or_else(|| fallback.and_then(|f| f.persona_id.clone())),
            delivery_id: self
                .delivery_id
                .clone()
                .or_else(|| fallback.and_then(|f| f.delivery_id.clone())),
            custom_delivery_cue: self
                .custom_delivery_cue
                .clone()
                .or_else(|| fallback.and_then(|f| f.custom_delivery_cue.clone()))
                .unwrap_or(base.custom_delivery_cue),
            reading_shape: self
                .reading_shape
                .or_else(|| fallback.and_then(|f| f.reading_shape)),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_quiet_hours_start() -> u8 {
    23
}

fn default_quiet_hours_end() -> u8 {
    8
}

fn default_prefix_mode() -> PrefixMode {
    PrefixMode::PlatformProject
}

fn deserialize_hour_with_default<'de, D>(deserializer: D, default_val: u8) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RawHour {
        Num(u8),
        Text(String),
    }

    match Option::<RawHour>::deserialize(deserializer)? {
        None => Ok(default_val),
        Some(RawHour::Num(h)) => Ok(h.min(23)),
        Some(RawHour::Text(text)) => {
            let trimmed = text.trim();
            let head = trimmed.split(':').next().unwrap_or(trimmed);
            head.parse::<u8>()
                .map(|h| h.min(23))
                .map_err(serde::de::Error::custom)
        }
    }
}

fn deserialize_quiet_start<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    deserialize_hour_with_default(deserializer, default_quiet_hours_start())
}

fn deserialize_quiet_end<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    deserialize_hour_with_default(deserializer, default_quiet_hours_end())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackPolicySettings {
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default = "default_true")]
    pub show_top_capsule: bool,
    #[serde(default = "default_true")]
    pub show_menu_bar: bool,
    #[serde(default = "default_true")]
    pub automatic_speech: bool,
    #[serde(default)]
    pub quiet_hours_enabled: bool,
    #[serde(
        default = "default_quiet_hours_start",
        deserialize_with = "deserialize_quiet_start"
    )]
    pub quiet_hours_start: u8,
    #[serde(
        default = "default_quiet_hours_end",
        deserialize_with = "deserialize_quiet_end"
    )]
    pub quiet_hours_end: u8,
    #[serde(default = "default_true")]
    pub announces_turn_finish: bool,
    #[serde(default)]
    pub announces_turn_start: bool,
    #[serde(default)]
    pub introduces_sessions: bool,
    #[serde(default = "default_prefix_mode")]
    pub prefix_mode: PrefixMode,
    #[serde(default)]
    pub custom_prefix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_persona_id: Option<String>,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub onboarding_deferred: bool,
}

impl Default for PlaybackPolicySettings {
    fn default() -> Self {
        Self {
            launch_at_login: false,
            show_top_capsule: true,
            show_menu_bar: true,
            automatic_speech: true,
            quiet_hours_enabled: false,
            quiet_hours_start: default_quiet_hours_start(),
            quiet_hours_end: default_quiet_hours_end(),
            announces_turn_finish: true,
            announces_turn_start: false,
            introduces_sessions: false,
            prefix_mode: default_prefix_mode(),
            custom_prefix: String::new(),
            global_persona_id: None,
            onboarding_completed: false,
            onboarding_deferred: false,
        }
    }
}

impl PlaybackPolicySettings {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn sanitized(mut self) -> Self {
        self.announces_turn_start = false;
        self.introduces_sessions = false;
        self.quiet_hours_start = self.quiet_hours_start.min(23);
        self.quiet_hours_end = self.quiet_hours_end.min(23);
        self.custom_prefix = self.custom_prefix.trim().to_string();
        self.global_persona_id = self
            .global_persona_id
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty() && id != "standard");
        self
    }

    pub fn is_quiet_hour(&self, local_hour: u8) -> bool {
        if !self.quiet_hours_enabled {
            return false;
        }
        let hour = local_hour % 24;
        let start = self.quiet_hours_start.min(23);
        let end = self.quiet_hours_end.min(23);
        if start < end {
            hour >= start && hour < end
        } else if start > end {
            hour >= start || hour < end
        } else {
            true
        }
    }

    pub fn is_quiet_at(&self, now_secs: i64, local_utc_offset_secs: i32) -> bool {
        if !self.quiet_hours_enabled {
            return false;
        }
        let local_secs = now_secs.saturating_add(i64::from(local_utc_offset_secs));
        let hour = local_secs.div_euclid(3600).rem_euclid(24) as u8;
        self.is_quiet_hour(hour)
    }
}

pub fn persona_display_title(persona_id: Option<&str>) -> &'static str {
    match persona_id.map(str::trim) {
        None | Some("" | "standard") => "标准",
        Some("serious") => "新闻联播",
        Some("sajiao") => "撒娇",
        Some("coquettish") => "娇媚",
        Some("sultry") => "妩媚",
        Some("huola") => "火辣",
        Some(_) => "自定义",
    }
}

pub fn resolve_voice_style_instructions(
    persona_id: Option<&str>,
    delivery_id: Option<&str>,
    custom_cue: &str,
) -> Option<String> {
    let style_id = delivery_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| persona_id.map(str::trim).filter(|s| !s.is_empty()));
    let base = match style_id {
        Some("serious") => "请以中国中央电视台《新闻联播》资深男女主播的播音腔调朗读：字正腔圆、端庄大气、胸腔共鸣饱满、吐字铿锵有力、节奏稳健庄重、抑扬顿挫富有权威感。",
        Some("sajiao") => "请用软糯亲昵、轻快活泼带一点撒娇尾音的语气朗读。",
        Some("coquettish") => "请用清甜灵动、俏皮自然的口吻朗读。",
        Some("sultry") => "请用慵懒松弛、温润柔和的轻熟口吻朗读。",
        Some("huola") => "请用直率热情、干脆爽利、节奏明快的口吻朗读。",
        None | Some("standard" | "default") | Some(_) => "",
    };
    let custom = custom_cue.trim();
    match (base.is_empty(), custom.is_empty()) {
        (true, true) => None,
        (true, false) => Some(custom.to_string()),
        (false, true) => Some(base.to_string()),
        (false, false) => Some(format!("{base} 补充演绎要求：{custom}")),
    }
}

