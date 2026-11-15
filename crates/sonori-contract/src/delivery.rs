use crate::{BroadcastStyle, PrefixMode, SummaryForm};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpeakerDeliveryConfig {
    pub rate_milli: u16,
    pub volume_milli: u16,
    pub muted: bool,
    pub persona_id: Option<String>,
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
    #[serde(default, rename = "deliveryId", skip_serializing)]
    pub legacy_delivery_id: Option<String>,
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
            && self.legacy_delivery_id.is_none()
            && self.custom_delivery_cue.is_none()
            && self.reading_shape.is_none()
    }

    pub fn sanitize(&mut self) {
        self.rate_milli = self.rate_milli.map(|v| v.clamp(500, 2000));
        self.volume_milli = self.volume_milli.map(|v| v.min(2000));
        let legacy = self.legacy_delivery_id.take();
        let legacy_norm = BroadcastStyle::normalize_override_slug(legacy.as_deref());
        let persona_norm = BroadcastStyle::normalize_override_slug(self.persona_id.as_deref());
        self.persona_id = if legacy_norm.as_deref().is_some_and(|s| s != "standard") {
            legacy_norm
        } else {
            persona_norm.or(legacy_norm)
        };
        self.custom_delivery_cue = self.custom_delivery_cue.take().map(|c| {
            c.trim()
                .chars()
                .filter(|ch| !ch.is_control() || *ch == ' ')
                .take(crate::MAX_BULLETIN_STYLE_PROMPT_CHARS)
                .collect()
        });
    }

    pub fn resolve_with(&self, fallback: Option<&Self>) -> SpeakerDeliveryConfig {
        let base = SpeakerDeliveryConfig::default();
        let can_inherit_cue = self.persona_id.is_none()
            || fallback.is_some_and(|f| self.persona_id == f.persona_id);
        let raw_cue = self
            .custom_delivery_cue
            .as_deref()
            .or_else(|| {
                can_inherit_cue
                    .then(|| fallback.and_then(|f| f.custom_delivery_cue.as_deref()))
                    .flatten()
            })
            .unwrap_or(&base.custom_delivery_cue);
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
            custom_delivery_cue: raw_cue.trim().to_string(),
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
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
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
            auto_check_updates: true,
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
        self.global_persona_id =
            BroadcastStyle::normalize_global_slug(self.global_persona_id.as_deref());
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

