use super::{valid_voice, DomainSettings};
use sonori_contract::{
    canonical_platforms_slice, is_canonical_platform, BroadcastStyle, SpeakerDeliveryConfig,
    SpeakerDeliveryOverride, SpeakerIdentity, SpeakerPolicy, SpeakerProfile, SummaryForm,
    VoiceResolution, VoiceSource, MAX_BULLETIN_STYLE_PROMPT_CHARS,
};

pub(crate) enum DeliveryEdit {
    Rate(u16),
    Volume(u16),
    Muted(bool),
    Persona(Option<String>),
    Cue(String),
    Shape(SummaryForm),
}

fn speaker_policy(source: &str) -> Option<SpeakerPolicy> {
    canonical_platforms_slice()
        .iter()
        .find(|platform| platform.id == source)
        .map(|platform| platform.speaker_policy)
}

impl DomainSettings {
    fn profile_mut(&mut self, identity: SpeakerIdentity) -> &mut SpeakerProfile {
        self.speakers
            .entry(identity.clone())
            .or_insert_with(|| SpeakerProfile::new(identity))
    }

    pub(crate) fn ensure_speaker_provisioned(&mut self, agent: &SpeakerIdentity) {
        if is_canonical_platform(&agent.source) {
            self.profile_mut(SpeakerIdentity::platform_speaker(&agent.source));
            if Self::should_provision_speaker_profile(agent) {
                self.profile_mut(agent.clone());
            }
        }
    }

    pub(crate) fn edit_delivery(&mut self, speaker: SpeakerIdentity, edit: DeliveryEdit) -> bool {
        if !is_canonical_platform(&speaker.source) {
            return false;
        }
        self.ensure_speaker_provisioned(&speaker);
        let entry = self.delivery_mut(speaker.clone());
        match edit {
            DeliveryEdit::Rate(rate) => entry.rate_milli = Some(rate.clamp(500, 2000)),
            DeliveryEdit::Volume(volume) => entry.volume_milli = Some(volume.min(2000)),
            DeliveryEdit::Muted(muted) => entry.muted = Some(muted),
            DeliveryEdit::Shape(shape) => entry.reading_shape = Some(shape),
            DeliveryEdit::Persona(persona) => {
                entry.persona_id = BroadcastStyle::normalize_override_slug(persona.as_deref());
                if persona.as_deref().is_none_or(|id| id.trim().is_empty()) {
                    entry.custom_delivery_cue = None;
                }
            }
            DeliveryEdit::Cue(cue) => {
                entry.custom_delivery_cue = None;
                self.set_delivery_cue(&speaker, &cue);
            }
        }
        if self
            .speaker_delivery
            .get(&speaker)
            .is_some_and(SpeakerDeliveryOverride::is_empty)
        {
            self.speaker_delivery.remove(&speaker);
        }
        true
    }

    pub fn delivery_mut(&mut self, speaker: SpeakerIdentity) -> &mut SpeakerDeliveryOverride {
        self.speaker_delivery.entry(speaker).or_default()
    }

    fn set_delivery_cue(&mut self, speaker: &SpeakerIdentity, cue: &str) {
        let cleaned: String = cue
            .chars()
            .filter(|c| !c.is_control() || *c == ' ')
            .take(MAX_BULLETIN_STYLE_PROMPT_CHARS)
            .collect();
        // Resolve without the old cue. Store an explicit blank only to mask an inherited cue.
        let cue = if cleaned.trim().is_empty() {
            (!self
                .resolve_delivery(speaker)
                .custom_delivery_cue
                .is_empty())
            .then(String::new)
        } else {
            Some(cleaned)
        };
        self.delivery_mut(speaker.clone()).custom_delivery_cue = cue;
    }

    pub(crate) fn set_voice(&mut self, speaker: SpeakerIdentity, voice: &str) -> bool {
        let Some(voice) = valid_voice(voice) else {
            return false;
        };
        let Some(policy) = speaker_policy(&speaker.source) else {
            return false;
        };
        if speaker.is_platform_speaker() || policy == SpeakerPolicy::Platform {
            self.platform_defaults
                .insert(speaker.source.clone(), voice.to_owned());
            let profile = self.profile_mut(SpeakerIdentity::platform_speaker(speaker.source));
            profile.overrides_defaults = false;
            profile.custom_voice = None;
        } else {
            let target = self.resolve_speaker(&speaker);
            if target.is_platform_speaker() {
                self.platform_defaults
                    .insert(target.source, voice.to_owned());
            } else {
                let profile = self.profile_mut(target);
                profile.overrides_defaults = true;
                profile.custom_voice = Some(voice.to_owned());
            }
        }
        true
    }

    pub(crate) fn follow_platform_voice(&mut self, speaker: &SpeakerIdentity) {
        if speaker.is_platform_speaker() {
            self.platform_defaults.remove(&speaker.source);
        }
        if let Some(profile) = self.speakers.get_mut(speaker) {
            profile.overrides_defaults = false;
            profile.custom_voice = None;
        }
    }

    pub fn should_provision_speaker_profile(agent: &SpeakerIdentity) -> bool {
        is_canonical_platform(&agent.source)
            && (agent.is_platform_speaker()
                || (agent.is_project_speaker()
                    && speaker_policy(&agent.source) == Some(SpeakerPolicy::Project)))
    }

    pub fn resolve_speaker(&self, target: &SpeakerIdentity) -> SpeakerIdentity {
        if target.is_platform_speaker() || target.is_project_speaker() {
            return target.clone();
        }
        if speaker_policy(&target.source) == Some(SpeakerPolicy::Project) {
            if let Some(project) = self
                .speakers
                .get(target)
                .and_then(|profile| profile.project_speaker.as_ref())
                .filter(|project| self.speakers.contains_key(*project))
            {
                return project.clone();
            }
        }
        SpeakerIdentity::platform_speaker(&target.source)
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

        SpeakerDeliveryConfig::resolve_layers(plat_ov, proj_ov, own_ov)
    }

    pub fn resolve_persona_id(&self, speaker: &SpeakerIdentity) -> Option<String> {
        self.resolve_delivery(speaker)
            .persona_id
            .or_else(|| self.playback.global_persona_id.clone())
    }

    pub fn reading_shape(&self, speaker: &SpeakerIdentity) -> SummaryForm {
        self.resolve_delivery(speaker)
            .reading_shape
            .unwrap_or_else(|| self.summary_form())
    }

    fn custom_voice(&self, speaker: &SpeakerIdentity) -> Option<&str> {
        self.speakers
            .get(speaker)
            .filter(|profile| profile.overrides_defaults)
            .and_then(|profile| profile.custom_voice.as_deref())
            .filter(|voice| !voice.trim().is_empty())
    }

    pub fn resolve_voice(
        &self,
        target: &SpeakerIdentity,
        system_default_voice: &str,
    ) -> VoiceResolution {
        let eff = self.resolve_speaker(target);
        let platform_voice = self
            .platform_defaults
            .get(&target.source)
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| system_default_voice.to_string());

        if target.is_platform_speaker() {
            return VoiceResolution {
                speaker: eff,
                voice_id: platform_voice,
                source: VoiceSource::PlatformDefault,
            };
        }

        if target.is_project_speaker() {
            if let Some(custom) = self.custom_voice(target) {
                return VoiceResolution {
                    speaker: eff,
                    voice_id: custom.to_owned(),
                    source: VoiceSource::Own,
                };
            }
            return VoiceResolution {
                speaker: eff,
                voice_id: platform_voice,
                source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker(&target.source)),
            };
        }

        let eff_res = self.resolve_voice(&eff, system_default_voice);
        VoiceResolution {
            speaker: eff.clone(),
            voice_id: eff_res.voice_id,
            source: VoiceSource::Speaker(eff),
        }
    }
}
