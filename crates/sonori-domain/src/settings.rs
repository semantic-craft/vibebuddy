use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms_slice, is_canonical_platform, BroadcastStyle, BulletinSettings,
    PlatformDescriptor, PlaybackPolicySettings, SourcePreferences, SpeakerDeliveryConfig,
    SpeakerDeliveryOverride, SpeakerIdentity, SpeakerProfile, SummaryForm, SummaryProvider,
};
use std::collections::{BTreeMap, BTreeSet};

pub const CURRENT_SCHEMA_VERSION: u32 = 5;

pub(crate) fn is_retired_voice_token(voice: &str) -> bool {
    let trimmed = voice.trim();
    if let Some((prefix, _)) = trimmed.split_once(':') {
        let slug = prefix.trim();
        return slug.eq_ignore_ascii_case("grok")
            || slug.eq_ignore_ascii_case("xai")
            || slug.eq_ignore_ascii_case("mimo")
            || slug.eq_ignore_ascii_case("xiaomi");
    }
    trimmed.eq_ignore_ascii_case("eve")
        || trimmed.eq_ignore_ascii_case("ara")
        || trimmed.eq_ignore_ascii_case("rex")
        || trimmed.eq_ignore_ascii_case("sal")
        || trimmed.eq_ignore_ascii_case("grok-eve")
        || trimmed.eq_ignore_ascii_case("mimo_default")
}

pub fn is_platform_enabled(platform: &PlatformDescriptor, prefs: &SourcePreferences) -> bool {
    !prefs.hook_disabled_sources.contains(&platform.id)
        && (!platform.requires_opt_in || prefs.hook_enabled_sources.contains(&platform.id))
}

pub fn is_platform_id_enabled(platform_id: &str, prefs: &SourcePreferences) -> bool {
    canonical_platforms_slice()
        .iter()
        .find(|p| p.id == platform_id)
        .is_some_and(|p| is_platform_enabled(p, prefs))
}

pub fn platform_awaits_opt_in(platform: &PlatformDescriptor, prefs: &SourcePreferences) -> bool {
    platform.requires_opt_in
        && !prefs.hook_enabled_sources.contains(&platform.id)
        && !prefs.hook_disabled_sources.contains(&platform.id)
}

pub fn set_platform_enabled(
    platform_id: &str,
    enabled: bool,
    prefs: &mut SourcePreferences,
) {
    if !is_canonical_platform(platform_id) {
        return;
    }
    if enabled {
        prefs.hook_enabled_sources.insert(platform_id.to_string());
        prefs.hook_disabled_sources.remove(platform_id);
    } else {
        prefs.hook_disabled_sources.insert(platform_id.to_string());
        prefs.hook_enabled_sources.remove(platform_id);
    }
}

fn default_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainSettings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub preferences: SourcePreferences,
    #[serde(default)]
    pub platform_defaults: BTreeMap<String, String>,
    #[serde(default, with = "speakers_vec_serde")]
    pub speakers: BTreeMap<SpeakerIdentity, SpeakerProfile>,
    #[serde(default)]
    pub pinned_speakers: BTreeSet<SpeakerIdentity>,
    #[serde(default, skip_serializing_if = "BulletinSettings::is_default")]
    pub bulletin: BulletinSettings,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_summary_provider"
    )]
    pub summary_provider: Option<SummaryProvider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_form: Option<SummaryForm>,
    #[serde(default, skip_serializing_if = "PlaybackPolicySettings::is_default")]
    pub playback: PlaybackPolicySettings,
    #[serde(default, with = "delivery_vec_serde", skip_serializing_if = "BTreeMap::is_empty")]
    pub speaker_delivery: BTreeMap<SpeakerIdentity, SpeakerDeliveryOverride>,
}

mod speakers_vec_serde {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S>(
        map: &BTreeMap<SpeakerIdentity, SpeakerProfile>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let values: Vec<&SpeakerProfile> = map.values().collect();
        values.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<SpeakerIdentity, SpeakerProfile>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let list = Option::<Vec<SpeakerProfile>>::deserialize(deserializer)?.unwrap_or_default();
        let mut out = BTreeMap::new();
        for profile in list {
            out.insert(profile.identity.clone(), profile);
        }
        Ok(out)
    }
}

impl Default for DomainSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            preferences: SourcePreferences::default(),
            platform_defaults: BTreeMap::new(),
            speakers: BTreeMap::new(),
            pinned_speakers: BTreeSet::new(),
            bulletin: BulletinSettings::default(),
            summary_provider: None,
            summary_form: None,
            playback: PlaybackPolicySettings::default(),
            speaker_delivery: BTreeMap::new(),
        }
    }
}

impl DomainSettings {
    pub fn summary_provider(&self) -> SummaryProvider {
        self.summary_provider.unwrap_or(SummaryProvider::Openai)
    }

    pub fn summary_form(&self) -> SummaryForm {
        self.summary_form.unwrap_or(SummaryForm::Short)
    }

    pub fn resolve_delivery(&self, speaker: &SpeakerIdentity) -> SpeakerDeliveryConfig {
        let resolved = self.resolve_speaker(speaker);
        let platform = SpeakerIdentity::platform_speaker(&resolved.source);
        let plat_ov = self.speaker_delivery.get(&platform);
        let proj_ov = (resolved != platform)
            .then(|| self.speaker_delivery.get(&resolved))
            .flatten();
        let own_ov = (speaker != &resolved && speaker != &platform)
            .then(|| self.speaker_delivery.get(speaker))
            .flatten();

        let inherited = match (proj_ov, plat_ov) {
            (Some(proj), Some(plat)) => {
                let inherit_plat_cue =
                    proj.persona_id.is_none() || proj.persona_id == plat.persona_id;
                SpeakerDeliveryOverride {
                    rate_milli: proj.rate_milli.or(plat.rate_milli),
                    volume_milli: proj.volume_milli.or(plat.volume_milli),
                    muted: proj.muted.or(plat.muted),
                    persona_id: proj.persona_id.clone().or_else(|| plat.persona_id.clone()),
                    legacy_delivery_id: None,
                    custom_delivery_cue: proj.custom_delivery_cue.clone().or_else(|| {
                        inherit_plat_cue
                            .then(|| plat.custom_delivery_cue.clone())
                            .flatten()
                    }),
                    reading_shape: proj.reading_shape.or(plat.reading_shape),
                }
            }
            (Some(proj), None) => proj.clone(),
            (None, Some(plat)) => plat.clone(),
            (None, None) => SpeakerDeliveryOverride::default(),
        };

        match own_ov {
            Some(own) => own.resolve_with(Some(&inherited)),
            None => inherited.resolve_with(None),
        }
    }

    pub fn resolve_persona_id(&self, speaker: &SpeakerIdentity) -> Option<String> {
        self.resolve_delivery(speaker)
            .persona_id
            .or_else(|| self.playback.global_persona_id.clone())
    }

    pub fn reading_shape(&self, speaker: &SpeakerIdentity) -> SummaryForm {
        self.resolve_delivery(speaker).reading_shape.unwrap_or_else(|| self.summary_form())
    }

    pub fn delivery_mut(&mut self, speaker: SpeakerIdentity) -> &mut SpeakerDeliveryOverride {
        self.speaker_delivery.entry(speaker).or_default()
    }

    pub fn from_raw_state_json(raw: &str) -> Result<Self, serde_json::Error> {
        let parsed: Self = serde_json::from_str(raw)?;
        Ok(parsed.sanitized())
    }

    pub fn sanitized(mut self) -> Self {
        self.schema_version = CURRENT_SCHEMA_VERSION;

        let enabled: BTreeSet<String> = self
            .preferences
            .hook_enabled_sources
            .into_iter()
            .filter(|src| is_canonical_platform(src))
            .collect();
        let disabled: BTreeSet<String> = self
            .preferences
            .hook_disabled_sources
            .into_iter()
            .filter(|src| is_canonical_platform(src) && !enabled.contains(src))
            .collect();
        self.preferences.hook_enabled_sources = enabled;
        self.preferences.hook_disabled_sources = disabled;

        self.platform_defaults = self
            .platform_defaults
            .into_iter()
            .filter_map(|(src, voice)| {
                let trimmed = voice.trim().to_string();
                if is_canonical_platform(&src)
                    && !trimmed.is_empty()
                    && !is_retired_voice_token(&trimmed)
                {
                    Some((src, trimmed))
                } else {
                    None
                }
            })
            .collect();

        self.speaker_delivery.retain(|speaker, config| {
            config.sanitize();
            is_canonical_platform(&speaker.source) && !config.is_empty()
        });

        let mut clean_speakers: BTreeMap<SpeakerIdentity, SpeakerProfile> = BTreeMap::new();
        for (_, mut profile) in self.speakers {
            if !is_canonical_platform(&profile.identity.source) {
                continue;
            }
            profile.project_speaker = profile
                .project_speaker
                .filter(|proj| is_canonical_platform(&proj.source));
            if profile.identity.is_platform_speaker() {
                profile.overrides_defaults = false;
                profile.custom_voice = None;
            } else {
                profile.custom_voice = profile
                    .custom_voice
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty() && !is_retired_voice_token(v));
                if profile.custom_voice.is_none() {
                    profile.overrides_defaults = false;
                }
            }
            if !profile.identity.is_platform_speaker()
                && !profile.identity.is_project_speaker()
                && profile.project_speaker.is_none()
                && !profile.overrides_defaults
                && profile.custom_voice.is_none()
                && !self.speaker_delivery.contains_key(&profile.identity)
            {
                continue;
            }
            clean_speakers.insert(profile.identity.clone(), profile);
        }
        self.speakers = clean_speakers;

        self.pinned_speakers.retain(|sp| {
            is_canonical_platform(&sp.source)
                && (sp.is_platform_speaker() || sp.is_project_speaker())
        });
        let legacy_preset = self.bulletin.legacy_style_preset.take();
        self.bulletin = self.bulletin.sanitized();
        self.playback = self.playback.sanitized();
        if self.playback.global_persona_id.is_none()
            && matches!(
                legacy_preset.as_deref().map(str::trim),
                Some("actionBrief" | "action_brief")
            )
        {
            self.playback.global_persona_id = Some(BroadcastStyle::ShapeAction.slug().to_string());
        }

        self
    }
}

fn deserialize_summary_provider<'de, D>(
    deserializer: D,
) -> Result<Option<SummaryProvider>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::IntoDeserializer;
    match Option::<String>::deserialize(deserializer)? {
        None => Ok(None),
        Some(raw) if raw.eq_ignore_ascii_case("grok") => Ok(None),
        Some(raw) => SummaryProvider::deserialize(raw.into_deserializer()).map(Some),
    }
}

mod delivery_vec_serde {
    use super::*;
    use serde::{Deserializer, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Entry {
        speaker: SpeakerIdentity,
        #[serde(flatten)]
        config: SpeakerDeliveryOverride,
    }

    pub fn serialize<S: Serializer>(
        map: &BTreeMap<SpeakerIdentity, SpeakerDeliveryOverride>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        map.iter()
            .map(|(speaker, config)| Entry {
                speaker: speaker.clone(),
                config: config.clone(),
            })
            .collect::<Vec<_>>()
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<SpeakerIdentity, SpeakerDeliveryOverride>, D::Error> {
        let entries = Option::<Vec<Entry>>::deserialize(deserializer)?.unwrap_or_default();
        Ok(entries
            .into_iter()
            .map(|entry| (entry.speaker, entry.config))
            .collect())
    }
}
