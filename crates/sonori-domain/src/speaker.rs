use crate::settings::DomainSettings;
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms_slice, is_canonical_platform, RetentionLimits, SpeakerIdentity,
    SpeakerPolicy, VoiceResolution, VoiceSource,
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
