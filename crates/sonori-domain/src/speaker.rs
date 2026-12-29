use crate::settings::DomainSettings;
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms_slice, is_canonical_platform, RetentionLimits, SpeakerIdentity,
    SpeakerDeliveryConfig, SpeakerDeliveryOverride, SpeakerPolicy, SummaryForm, VoiceResolution, VoiceSource,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetainedReport {
    pub id: String,
    pub agent: SpeakerIdentity,
    pub occurred_at_secs: i64,
    pub received_at_secs: i64,
    pub source_time_unknown: bool,
}

pub fn is_protected_speaker(
    agent: &SpeakerIdentity,
    pinned: &BTreeSet<SpeakerIdentity>,
) -> bool {
    pinned.contains(agent) || pinned.contains(&SpeakerIdentity::platform_speaker(&agent.source))
}

pub fn ordered_reports(reports: &[RetainedReport]) -> Vec<RetainedReport> {
    let mut sorted = reports.to_vec();
    sorted.sort_by(|a, b| {
        if a.received_at_secs != b.received_at_secs {
            b.received_at_secs.cmp(&a.received_at_secs)
        } else {
            a.id.cmp(&b.id)
        }
    });
    sorted
}

pub fn dropped_report_ids(
    reports: &[RetainedReport],
    now_secs: i64,
    pinned: &BTreeSet<SpeakerIdentity>,
    queued: &BTreeSet<String>,
    limits: RetentionLimits,
) -> BTreeSet<String> {
    let cutoff = now_secs - limits.max_age_secs;
    let mut dropped = BTreeSet::new();
    let mut per_session: BTreeMap<SpeakerIdentity, usize> = BTreeMap::new();

    for report in ordered_reports(reports) {
        if is_protected_speaker(&report.agent, pinned) {
            continue;
        }
        let expired = !(report.source_time_unknown || report.occurred_at_secs > 0)
            || report.received_at_secs <= 0
            || report.received_at_secs < cutoff;
        if expired {
            dropped.insert(report.id);
            continue;
        }
        if queued.contains(&report.id) {
            continue;
        }
        let allowed = match per_session.get(&report.agent) {
            Some(&count) => count < limits.reports_per_session,
            None => per_session.len() < limits.sessions,
        };
        if !allowed {
            dropped.insert(report.id);
            continue;
        }
        *per_session.entry(report.agent).or_insert(0) += 1;
    }
    dropped
}

impl DomainSettings {
    pub fn should_provision_speaker_profile(agent: &SpeakerIdentity) -> bool {
        is_canonical_platform(&agent.source)
            && (agent.is_platform_speaker()
                || (agent.is_project_speaker()
                    && canonical_platforms_slice()
                        .iter()
                        .find(|p| p.id == agent.source)
                        .is_some_and(|p| p.speaker_policy == SpeakerPolicy::Project)))
    }

    pub fn resolve_speaker(&self, target: &SpeakerIdentity) -> SpeakerIdentity {
        if target.is_platform_speaker() || target.is_project_speaker() {
            return target.clone();
        }
        let policy = canonical_platforms_slice()
            .iter()
            .find(|p| p.id == target.source)
            .map(|p| p.speaker_policy)
            .unwrap_or(SpeakerPolicy::Platform);
        if policy == SpeakerPolicy::Project {
            if let Some(profile) = self.speakers.get(target) {
                if let Some(proj) = &profile.project_speaker {
                    if self.speakers.contains_key(proj) {
                        return proj.clone();
                    }
                }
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
            if let Some(profile) = self.speakers.get(target) {
                if profile.overrides_defaults {
                    if let Some(custom) = &profile.custom_voice {
                        if !custom.trim().is_empty() {
                            return VoiceResolution {
                                speaker: eff,
                                voice_id: custom.clone(),
                                source: VoiceSource::Own,
                            };
                        }
                    }
                }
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
