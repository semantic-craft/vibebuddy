use serde::{Deserialize, Serialize};
use sonori_contract::{RetentionLimits, SpeakerIdentity};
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
