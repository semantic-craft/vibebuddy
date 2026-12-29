use serde::{Deserialize, Serialize};
use sonori_app::{LiveHostSession, SourceRunState};
use sonori_contract::{
    BroadcastStyle, PlatformLink, PlatformSnapshotEntry, SpeakerIdentity, StyleCategory,
};
use std::collections::BTreeMap;

pub const DEFAULT_SYSTEM_VOICE: &str = "zh-CN-XiaoxiaoNeural";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaChipSnapshot {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub is_selected: bool,
    pub ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleGroupSnapshot {
    pub category: StyleCategory,
    pub title: String,
    pub subtitle: String,
    pub items: Vec<PersonaChipSnapshot>,
}

pub(crate) fn build_persona_chips(selected_id: Option<&str>) -> Vec<PersonaChipSnapshot> {
    let effective = BroadcastStyle::from_persisted_opt(selected_id);
    BroadcastStyle::ALL
        .into_iter()
        .map(|style| PersonaChipSnapshot {
            id: style.slug().to_string(),
            title: style.title().to_string(),
            subtitle: style.subtitle().to_string(),
            is_selected: style == effective,
            ax_id: style.ax_id().to_string(),
        })
        .collect()
}

pub(crate) fn build_style_groups(selected_id: Option<&str>) -> Vec<StyleGroupSnapshot> {
    let effective = BroadcastStyle::from_persisted_opt(selected_id);
    StyleCategory::ALL
        .into_iter()
        .map(|category| StyleGroupSnapshot {
            category,
            title: category.title().to_string(),
            subtitle: category.subtitle().to_string(),
            items: BroadcastStyle::ALL
                .into_iter()
                .filter(|style| style.category() == category)
                .map(|style| PersonaChipSnapshot {
                    id: style.slug().to_string(),
                    title: style.title().to_string(),
                    subtitle: style.subtitle().to_string(),
                    is_selected: style == effective,
                    ax_id: style.ax_id().to_string(),
                })
                .collect(),
        })
        .collect()
}

pub(crate) fn speaker_display_name(speaker: &SpeakerIdentity) -> String {
    if speaker.is_platform_speaker() {
        format!("平台 · {}", speaker.source)
    } else if let Some(rest) = speaker.session_id.strip_prefix("project:") {
        let tail = rest.rsplit('/').find(|s| !s.is_empty()).unwrap_or(rest);
        format!("项目 · {tail}")
    } else {
        format!("会话 · {}", speaker.session_id)
    }
}

fn path_suffix<'a>(parts: &'a [&'a str], len: usize) -> &'a [&'a str] {
    &parts[parts.len().saturating_sub(len)..]
}

pub(crate) fn disambiguated_lineup_display_names(
    identities: &[SpeakerIdentity],
) -> BTreeMap<SpeakerIdentity, String> {
    let mut names = BTreeMap::new();
    let mut groups: BTreeMap<(String, String), Vec<SpeakerIdentity>> = BTreeMap::new();
    for id in identities {
        if names.contains_key(id) {
            continue;
        }
        let base = speaker_display_name(id);
        names.insert(id.clone(), base.clone());
        groups
            .entry((id.source.clone(), base))
            .or_default()
            .push(id.clone());
    }

    for ((_, base), group) in groups {
        if group.len() < 2 {
            continue;
        }
        let parts_list: Vec<Option<Vec<&str>>> = group
            .iter()
            .map(|id| {
                id.session_id.strip_prefix("project:").map(|rest| {
                    rest.split('/')
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let max_len = parts_list
            .iter()
            .filter_map(|p| p.as_ref().map(Vec::len))
            .max()
            .unwrap_or(0);
        if max_len == 0 {
            continue;
        }

        for (idx, id) in group.iter().enumerate() {
            let Some(parts) = &parts_list[idx] else {
                continue;
            };
            if parts.is_empty() {
                continue;
            }
            let chosen = (1..=max_len).find_map(|k| {
                let candidate = path_suffix(parts, k);
                let collides = group.iter().enumerate().any(|(other_idx, _)| {
                    other_idx != idx
                        && parts_list[other_idx].as_deref().is_some_and(|other| {
                            !other.is_empty() && path_suffix(other, k) == candidate
                        })
                });
                (!collides).then(|| candidate.join("/"))
            });
            let label = chosen.unwrap_or_else(|| {
                id.session_id
                    .strip_prefix("project:")
                    .unwrap_or(&base)
                    .to_string()
            });
            names.insert(id.clone(), format!("项目 · {label}"));
        }
    }

    names
}

pub(crate) fn effective_platform_link(
    session: &LiveHostSession,
    p: &PlatformSnapshotEntry,
) -> (PlatformLink, String, String) {
    if p.enabled {
        match session.source_state(&p.id) {
            Some(
                SourceRunState::MissingSource { detail }
                | SourceRunState::Disconnected { detail }
                | SourceRunState::Failed { detail },
            ) => {
                return (PlatformLink::Unlinked, detail.clone(), detail.clone());
            }
            Some(SourceRunState::Starting) => {
                return (
                    PlatformLink::Unlinked,
                    "正在启动本机监听 · 等待首条回报".to_string(),
                    "正在启动".to_string(),
                );
            }
            Some(SourceRunState::Ready | SourceRunState::Disabled) | None => {}
        }
    }
    let fallback_health = if p.link.is_connected() {
        "正常"
    } else {
        "待接入"
    };
    (p.link, p.link.label(), fallback_health.to_string())
}
