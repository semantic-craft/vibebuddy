use crate::{BroadcastStyle, BulletinSettings, PrefixMode, SummaryForm};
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
        self.migrate_persona();
        self.custom_delivery_cue = self.custom_delivery_cue.take().map(|c| clean_cue(c.trim()));
    }

    fn migrate_persona(&mut self) {
        let legacy =
            BroadcastStyle::normalize_override_slug(self.legacy_delivery_id.take().as_deref());
        let current = BroadcastStyle::normalize_override_slug(self.persona_id.as_deref());
        self.persona_id = if legacy.as_deref().is_some_and(|s| s != "standard") {
            legacy
        } else {
            current.or(legacy)
        };
    }

    pub fn resolve_with(&self, fallback: Option<&Self>) -> SpeakerDeliveryConfig {
        SpeakerDeliveryConfig::resolve_layers(fallback, None, Some(self))
    }
}

impl SpeakerDeliveryConfig {
    pub fn resolve_layers(
        platform: Option<&SpeakerDeliveryOverride>,
        project: Option<&SpeakerDeliveryOverride>,
        session: Option<&SpeakerDeliveryOverride>,
    ) -> Self {
        let mut config = Self::default();
        for layer in [platform, project, session].into_iter().flatten() {
            config.apply_layer(layer);
        }
        config
    }

    fn apply_layer(&mut self, layer: &SpeakerDeliveryOverride) {
        self.rate_milli = layer.rate_milli.unwrap_or(self.rate_milli);
        self.volume_milli = layer.volume_milli.unwrap_or(self.volume_milli);
        self.muted = layer.muted.unwrap_or(self.muted);
        self.reading_shape = layer.reading_shape.or(self.reading_shape);
        // Cues are specific to a persona. An explicit empty cue also blocks inheritance.
        if layer.persona_id.is_some() && layer.persona_id != self.persona_id {
            self.custom_delivery_cue.clear();
            self.persona_id.clone_from(&layer.persona_id);
        }
        if let Some(cue) = &layer.custom_delivery_cue {
            self.custom_delivery_cue = cue.trim().to_owned();
        }
    }
}

fn clean_cue(cue: &str) -> String {
    cue.chars()
        .filter(|ch| !ch.is_control() || *ch == ' ')
        .take(crate::MAX_BULLETIN_STYLE_PROMPT_CHARS)
        .collect()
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
        self.quiet_hours_start = self.quiet_hours_start.min(23);
        self.quiet_hours_end = self.quiet_hours_end.min(23);
        self.custom_prefix = self.custom_prefix.trim().to_string();
        self.global_persona_id =
            BroadcastStyle::normalize_global_slug(self.global_persona_id.as_deref());
        self
    }

    /// The legacy style was persisted on the bulletin, before playback owned personas.
    pub fn restore_with_bulletin(self, bulletin: BulletinSettings) -> (Self, BulletinSettings) {
        let mut policy = self.sanitized();
        if policy.global_persona_id.is_none()
            && matches!(
                bulletin.legacy_style_preset.as_deref().map(str::trim),
                Some("actionBrief" | "action_brief")
            )
        {
            policy.global_persona_id = Some(BroadcastStyle::ShapeAction.slug().to_owned());
        }
        (policy, bulletin.sanitized())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_persona_blocks_platform_cue_but_preserves_other_inherited_values() {
        let platform = SpeakerDeliveryOverride {
            rate_milli: Some(1450),
            persona_id: Some("reviewer".into()),
            custom_delivery_cue: Some("brief".into()),
            ..Default::default()
        };
        let project = SpeakerDeliveryOverride {
            volume_milli: Some(750),
            persona_id: Some("serious".into()),
            ..Default::default()
        };
        let session = SpeakerDeliveryOverride {
            muted: Some(true),
            ..Default::default()
        };
        let delivery =
            SpeakerDeliveryConfig::resolve_layers(Some(&platform), Some(&project), Some(&session));
        assert_eq!(delivery.rate_milli, 1450);
        assert_eq!(delivery.volume_milli, 750);
        assert!(delivery.muted);
        assert_eq!(delivery.persona_id.as_deref(), Some("serious"));
        assert_eq!(delivery.custom_delivery_cue, "");
    }
}
