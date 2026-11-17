use crate::projection::{
    build_style_groups, disambiguated_lineup_display_names, effective_platform_link,
    speaker_display_name, DEFAULT_SYSTEM_VOICE,
};
use crate::snapshot::StyleGroupSnapshot;
use crate::state::{
    BrandTileSpec, DrawerComboField, DrawerTabId, HostRuntimeCore, LineupLifecycleFilter,
};
use serde::{Deserialize, Serialize};
use sonori_app::{resolve_voice_language, LiveHostSession, StateBootstrap};
use sonori_contract::{
    canonical_platforms_slice, persona_display_title, AppStoreSnapshot, AxIdentifier,
    OverriddenField, PlatformLink, SpeakerDeliveryConfig, SpeakerIdentity, SpeakerPolicy,
    SpeakerSnapshotEntry, SummaryForm, VoiceProvider, VoiceResolution, VoiceSource,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupPlatformRowSnapshot {
    pub id: String,
    pub name: String,
    pub brand_tile: BrandTileSpec,
    pub enabled: bool,
    pub awaits_opt_in: bool,
    pub link: PlatformLink,
    pub link_label: String,
    pub speaker_count: usize,
    pub default_voice_id: String,
    pub is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupSpeakerCardSnapshot {
    pub identity: SpeakerIdentity,
    pub resolved_speaker: SpeakerIdentity,
    pub display_name: String,
    pub scope_badge: String,
    pub brand_tile: BrandTileSpec,
    pub voice_resolution: VoiceResolution,
    pub voice_chip_label: String,
    pub provider_tile: BrandTileSpec,
    pub is_pinned: bool,
    pub is_muted: bool,
    pub overrides_defaults: bool,
    pub overridden_fields: Vec<OverriddenField>,
    pub rate_milli: u16,
    pub volume_milli: u16,
    pub last_report_excerpt: Option<String>,
    pub last_occurred_at_secs: Option<i64>,
    pub is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupWallSnapshot {
    pub window_title: String,
    pub subtitle: String,
    pub selected_platform_id: Option<String>,
    pub lifecycle_filter: LineupLifecycleFilter,
    pub search_query: String,
    pub is_search_focused: bool,
    pub active_speaker_count: usize,
    pub inactive_speaker_count: usize,
    pub muted_speaker_count: usize,
    pub pending_queue_count: usize,
    pub platforms: Vec<LineupPlatformRowSnapshot>,
    pub speakers: Vec<LineupSpeakerCardSnapshot>,
    pub selected_speaker: Option<SpeakerIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComboRowSnapshot {
    pub field: DrawerComboField,
    pub title: String,
    pub summary_label: String,
    pub source_badge: String,
    pub is_overridden: bool,
    pub is_expanded: bool,
    pub ax_row_id: String,
    pub ax_toggle_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceCatalogItemSnapshot {
    pub voice_id: String,
    pub display_name: String,
    pub provider: Option<VoiceProvider>,
    pub provider_tile: BrandTileSpec,
    pub language: String,
    pub is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePickerSnapshot {
    pub search_query: String,
    pub current_voice_id: String,
    pub can_reset_to_inherited: bool,
    pub items: Vec<VoiceCatalogItemSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComboSampleSnapshot {
    pub sample_text: String,
    pub char_count: usize,
    pub synthesis_instruction: String,
    pub ax_preview_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDrawerSnapshot {
    pub is_open: bool,
    pub target_speaker: Option<SpeakerIdentity>,
    pub target_brand_tile: BrandTileSpec,
    pub speaker_title: String,
    pub scope_caption: String,
    pub active_tab: DrawerTabId,
    pub tabs: Vec<DrawerTabId>,
    pub expanded_combo_field: Option<DrawerComboField>,
    pub combo_rows: Vec<ComboRowSnapshot>,
    pub voice_picker: VoicePickerSnapshot,
    pub style_groups: Vec<StyleGroupSnapshot>,
    pub delivery_cue: String,
    pub reading_shape: SummaryForm,
    pub rate_milli: u16,
    pub volume_milli: u16,
    pub is_muted: bool,
    pub sample: ComboSampleSnapshot,
}

struct LineupCandidate {
    platform_order_idx: usize,
    platform_enabled: bool,
    entry: SpeakerSnapshotEntry,
    lifecycle: LineupLifecycleFilter,
}

pub(crate) fn speaker_project_path(identity: &SpeakerIdentity) -> Option<&str> {
    if let Some(path) = identity.session_id.strip_prefix("project:") {
        return Some(path);
    }
    if let Some((_, right)) = identity.session_id.split_once('|') {
        if let Some(path) = right.strip_prefix("path:") {
            return Some(path);
        }
    }
    None
}

pub(crate) fn speaker_lifecycle(
    core: &HostRuntimeCore,
    identity: &SpeakerIdentity,
    is_pinned: bool,
) -> LineupLifecycleFilter {
    if identity.is_platform_speaker() || is_pinned || core.is_isolated {
        return LineupLifecycleFilter::Active;
    }
    let has_report = core.session.core.ephemeral.reports.iter().any(|r| {
        &r.agent == identity || core.session.core.resolve_speaker(&r.agent) == *identity
    });
    if has_report {
        return LineupLifecycleFilter::Active;
    }
    if let Some(path) = speaker_project_path(identity) {
        if path.starts_with('/') && !core.path_prober.is_alive(path) {
            return LineupLifecycleFilter::Inactive;
        }
    }
    LineupLifecycleFilter::Active
}

fn build_speaker_card(
    core: &HostRuntimeCore,
    entry: SpeakerSnapshotEntry,
    display_name: String,
) -> LineupSpeakerCardSnapshot {
    let (prov, _) = StateBootstrap::split_voice_token(&entry.voice_resolution.voice_id);
    let voice_chip_label = match &entry.voice_resolution.source {
        VoiceSource::Own => format!("自定义 · {}", entry.voice_resolution.voice_id),
        VoiceSource::PlatformDefault => format!("跟随平台 · {}", entry.voice_resolution.voice_id),
        VoiceSource::Speaker(parent) => {
            format!("继承 {} · {}", parent.source, entry.voice_resolution.voice_id)
        }
    };
    let card_ov = core
        .session
        .core
        .settings
        .speaker_delivery
        .get(&entry.identity);
    let mut overridden_fields = Vec::new();
    if entry.overrides_defaults {
        overridden_fields.push(OverriddenField::Voice);
    }
    if card_ov.is_some_and(|o| o.persona_id.is_some() || o.custom_delivery_cue.is_some()) {
        overridden_fields.push(OverriddenField::Persona);
    }
    let last_rep = core
        .session
        .core
        .ephemeral
        .reports
        .iter()
        .rev()
        .find(|r| {
            r.agent == entry.identity
                || core.session.core.resolve_speaker(&r.agent) == entry.identity
        });
    let cfg = core.session.core.settings.resolve_delivery(&entry.identity);
    let scope_badge = if entry.identity.is_platform_speaker() {
        "平台默认".to_string()
    } else if entry.identity.is_project_speaker() {
        "项目".to_string()
    } else {
        "会话".to_string()
    };
    let brand_tile = BrandTileSpec::for_platform(&entry.identity.source);
    let is_selected = core.workbench.selected_speaker.as_ref() == Some(&entry.identity);
    LineupSpeakerCardSnapshot {
        identity: entry.identity,
        resolved_speaker: entry.resolved_speaker,
        display_name,
        scope_badge,
        brand_tile,
        voice_resolution: entry.voice_resolution,
        voice_chip_label,
        provider_tile: BrandTileSpec::for_voice_provider(prov),
        is_pinned: entry.is_pinned,
        is_muted: cfg.muted,
        overrides_defaults: entry.overrides_defaults,
        overridden_fields,
        rate_milli: cfg.rate_milli,
        volume_milli: cfg.volume_milli,
        last_report_excerpt: last_rep.map(|r| r.body_text.chars().take(80).collect()),
        last_occurred_at_secs: last_rep.map(|r| r.occurred_at_secs),
        is_selected,
    }
}

pub(crate) fn project_lineup_wall(
    core: &HostRuntimeCore,
    store: &AppStoreSnapshot,
) -> LineupWallSnapshot {
    let selected_platform = core.workbench.selected_lineup_platform.as_deref();
    let query = core.workbench.lineup_search_query.trim().to_lowercase();
    let canonical = canonical_platforms_slice();

    let mut candidates = Vec::new();
    let mut platforms = Vec::with_capacity(store.platforms.len());

    for (platform_order_idx, p) in store.platforms.iter().enumerate() {
        let speaker_policy = canonical
            .iter()
            .find(|c| c.id == p.id)
            .map(|c| c.speaker_policy)
            .unwrap_or(SpeakerPolicy::Platform);
        let plat_id = SpeakerIdentity::platform_speaker(&p.id);
        let plat_entry = store
            .speakers
            .iter()
            .find(|s| s.identity == plat_id)
            .cloned()
            .unwrap_or_else(|| SpeakerSnapshotEntry {
                identity: plat_id.clone(),
                resolved_speaker: core.session.core.resolve_speaker(&plat_id),
                voice_resolution: core.session.core.resolve_voice(&plat_id, DEFAULT_SYSTEM_VOICE),
                is_pinned: core.session.core.settings.pinned_speakers.contains(&plat_id),
                overrides_defaults: false,
            });

        let mut platform_entries = vec![plat_entry];
        if speaker_policy == SpeakerPolicy::Project {
            for s in &store.speakers {
                if s.identity.source == p.id && s.identity.is_project_speaker() {
                    platform_entries.push(s.clone());
                }
            }
        }

        let mut active_for_platform = 0usize;
        for entry in platform_entries {
            let lifecycle = speaker_lifecycle(core, &entry.identity, entry.is_pinned);
            if lifecycle == LineupLifecycleFilter::Active {
                active_for_platform += 1;
            }
            candidates.push(LineupCandidate {
                platform_order_idx,
                platform_enabled: p.enabled,
                entry,
                lifecycle,
            });
        }

        let (link, link_label, _) = effective_platform_link(&core.session, p);
        platforms.push(LineupPlatformRowSnapshot {
            id: p.id.clone(),
            name: p.name.clone(),
            brand_tile: BrandTileSpec::for_platform(&p.id),
            enabled: p.enabled,
            awaits_opt_in: p.awaits_opt_in,
            link,
            link_label,
            speaker_count: if p.enabled { active_for_platform } else { 0 },
            default_voice_id: p.default_voice_id.clone(),
            is_selected: selected_platform == Some(p.id.as_str()),
        });
    }

    let all_identities: Vec<SpeakerIdentity> =
        candidates.iter().map(|c| c.entry.identity.clone()).collect();
    let display_names = disambiguated_lineup_display_names(&all_identities);

    let mut active_speaker_count = 0usize;
    let mut inactive_speaker_count = 0usize;
    let mut filtered = Vec::new();
    for cand in candidates {
        let in_platform_scope = match selected_platform {
            Some(plat) => cand.entry.identity.source == plat,
            None => cand.platform_enabled,
        };
        if !in_platform_scope {
            continue;
        }
        let display_name = display_names
            .get(&cand.entry.identity)
            .cloned()
            .unwrap_or_else(|| speaker_display_name(&cand.entry.identity));
        if !query.is_empty()
            && !display_name.to_lowercase().contains(&query)
            && !cand.entry.voice_resolution.voice_id.to_lowercase().contains(&query)
        {
            continue;
        }
        match cand.lifecycle {
            LineupLifecycleFilter::Active => active_speaker_count += 1,
            LineupLifecycleFilter::Inactive => inactive_speaker_count += 1,
        }
        if cand.lifecycle == core.workbench.lineup_lifecycle_filter {
            let name_lower = display_name.to_lowercase();
            filtered.push((cand, display_name, name_lower));
        }
    }

    filtered.sort_by(|a, b| {
        let a_scope = if a.0.entry.identity.is_platform_speaker() { 0u8 } else { 1u8 };
        let b_scope = if b.0.entry.identity.is_platform_speaker() { 0u8 } else { 1u8 };
        (
            a.0.platform_order_idx,
            a_scope,
            !a.0.entry.is_pinned,
            &a.2,
            &a.0.entry.identity.session_id,
        )
            .cmp(&(
                b.0.platform_order_idx,
                b_scope,
                !b.0.entry.is_pinned,
                &b.2,
                &b.0.entry.identity.session_id,
            ))
    });

    let mut muted_count = 0usize;
    let mut speakers = Vec::with_capacity(filtered.len());
    for (cand, display_name, _) in filtered {
        let card = build_speaker_card(core, cand.entry, display_name);
        if card.is_muted {
            muted_count += 1;
        }
        speakers.push(card);
    }

    LineupWallSnapshot {
        window_title: "阵容".to_string(),
        subtitle: format!("{} 个声音配置 · {} 个项目已静音", speakers.len(), muted_count),
        selected_platform_id: core.workbench.selected_lineup_platform.clone(),
        lifecycle_filter: core.workbench.lineup_lifecycle_filter,
        search_query: core.workbench.lineup_search_query.clone(),
        is_search_focused: core.session.machine.is_search_focused,
        active_speaker_count,
        inactive_speaker_count,
        muted_speaker_count: muted_count,
        pending_queue_count: store.pending_queue_count,
        platforms,
        speakers,
        selected_speaker: core.workbench.selected_speaker.clone(),
    }
}

pub(crate) fn project_voice_drawer(core: &HostRuntimeCore) -> VoiceDrawerSnapshot {
    let onboarding_closed_drawer = !core.workbench.drawer_open
        && core
            .session
            .machine
            .visible_windows
            .contains(&sonori_contract::ShellWindowId::Onboarding);
    let target = if onboarding_closed_drawer {
        SpeakerIdentity::platform_speaker("codex")
    } else {
        core.workbench
            .selected_speaker
            .clone()
            .unwrap_or_else(|| SpeakerIdentity::platform_speaker("codex"))
    };
    let res = core.session.core.resolve_voice(&target, DEFAULT_SYSTEM_VOICE);
    let cfg: SpeakerDeliveryConfig = core.session.core.settings.resolve_delivery(&target);
    let own_ov = core.session.core.settings.speaker_delivery.get(&target);
    let expanded = core.workbench.expanded_combo_field;
    let voice_overridden = matches!(res.source, VoiceSource::Own);
    let global_persona_title = persona_display_title(
        core.session
            .core
            .settings
            .playback
            .global_persona_id
            .as_deref(),
    );
    let resolved_persona = core.session.core.settings.resolve_persona_id(&target);
    let own_persona = own_ov.and_then(|o| o.persona_id.as_deref());
    let own_cue = own_ov.is_some_and(|o| o.custom_delivery_cue.is_some());
    let persona_overridden = own_persona.is_some() || own_cue;
    let base_persona_label = match (own_persona, cfg.persona_id.as_deref()) {
        (Some(p), _) => persona_display_title(Some(p)).to_string(),
        (None, _) if own_cue => persona_display_title(resolved_persona.as_deref()).to_string(),
        (None, Some(p)) => format!("继承平台（{}）", persona_display_title(Some(p))),
        (None, None) => format!("跟随全局（{global_persona_title}）"),
    };
    let persona_summary_label = if cfg.custom_delivery_cue.is_empty() {
        base_persona_label
    } else {
        format!("{base_persona_label} · {}", cfg.custom_delivery_cue)
    };
    let persona_source_badge = if persona_overridden {
        "当前覆盖"
    } else if cfg.persona_id.is_some() || !cfg.custom_delivery_cue.is_empty() {
        "继承平台"
    } else {
        "跟随全局"
    };
    let own_shape = own_ov.is_some_and(|o| o.reading_shape.is_some());
    let shape_source_badge = if own_shape {
        "当前覆盖"
    } else if cfg.reading_shape.is_some() {
        "继承平台"
    } else {
        "默认"
    };

    let combo_rows = vec![
        ComboRowSnapshot {
            field: DrawerComboField::Voice,
            title: "音色".to_string(),
            summary_label: res.voice_id.clone(),
            source_badge: if voice_overridden { "当前覆盖" } else { "继承默认" }.to_string(),
            is_overridden: voice_overridden,
            is_expanded: expanded == Some(DrawerComboField::Voice),
            ax_row_id: AxIdentifier::COMBO_VOICE.to_string(),
            ax_toggle_id: AxIdentifier::COMBO_VOICE_TOGGLE.to_string(),
        },
        ComboRowSnapshot {
            field: DrawerComboField::Persona,
            title: "播报风格".to_string(),
            summary_label: persona_summary_label,
            source_badge: persona_source_badge.to_string(),
            is_overridden: persona_overridden,
            is_expanded: expanded == Some(DrawerComboField::Persona),
            ax_row_id: AxIdentifier::COMBO_PERSONA.to_string(),
            ax_toggle_id: AxIdentifier::COMBO_PERSONA_TOGGLE.to_string(),
        },
        ComboRowSnapshot {
            field: DrawerComboField::Shape,
            title: "播报篇幅".to_string(),
            summary_label: core.session.core.settings.reading_shape(&target).title().to_string(),
            source_badge: shape_source_badge.to_string(),
            is_overridden: own_shape,
            is_expanded: expanded == Some(DrawerComboField::Shape),
            ax_row_id: AxIdentifier::COMBO_SHAPE.to_string(),
            ax_toggle_id: AxIdentifier::COMBO_SHAPE_TOGGLE.to_string(),
        },
    ];

    let raw_search = if onboarding_closed_drawer {
        ""
    } else {
        core.workbench.drawer_voice_search.as_str()
    };
    let search_q = raw_search.trim().to_lowercase();
    let catalog = VoiceProvider::ALL
        .iter()
        .flat_map(|&prov| {
            let selected_voice = &res.voice_id;
            let voices = if prov == VoiceProvider::Deepseek {
                vec!["stella", "tide"]
            } else {
                vec![LiveHostSession::default_voice_for_provider(prov)]
            };
            voices.into_iter().map(move |def_v| {
                let full_id = format!("{}:{def_v}", prov.slug());
                VoiceCatalogItemSnapshot {
                    voice_id: full_id.clone(),
                    display_name: if prov == VoiceProvider::Deepseek {
                        format!("DeepSeek · {}", StateBootstrap::voice_display_name_for_token(&full_id))
                    } else {
                        format!("{} · {def_v}", prov.slug())
                    },
                    provider: Some(prov),
                    provider_tile: BrandTileSpec::for_voice_provider(Some(prov)),
                    language: resolve_voice_language(Some(prov), def_v)
                        .unwrap_or("zh-CN")
                        .to_string(),
                    is_selected: selected_voice == &full_id || selected_voice == def_v,
                }
            })
        })
        .filter(|item| {
            search_q.is_empty()
                || item.display_name.to_lowercase().contains(&search_q)
                || item.voice_id.to_lowercase().contains(&search_q)
        })
        .collect();

    let active_style = sonori_contract::BroadcastStyle::from_persisted_opt(resolved_persona.as_deref());
    let sample_text = active_style.preview_sample().to_string();
    let delivery_cue = own_ov
        .and_then(|o| o.custom_delivery_cue.clone())
        .unwrap_or_else(|| cfg.custom_delivery_cue.clone());
    VoiceDrawerSnapshot {
        is_open: core.workbench.drawer_open,
        target_speaker: Some(target.clone()),
        target_brand_tile: BrandTileSpec::for_platform(&target.source),
        speaker_title: speaker_display_name(&target),
        scope_caption: if target.is_platform_speaker() {
            "作用于该平台下所有未单独覆盖的项目与会话".to_string()
        } else {
            "仅作用于当前说话者，可随时恢复跟随平台默认".to_string()
        },
        active_tab: core.workbench.active_drawer_tab,
        tabs: vec![
            DrawerTabId::Voice,
            DrawerTabId::Announce,
            DrawerTabId::Sessions,
            DrawerTabId::Advanced,
        ],
        expanded_combo_field: expanded,
        combo_rows,
        voice_picker: VoicePickerSnapshot {
            search_query: raw_search.to_string(),
            current_voice_id: res.voice_id.clone(),
            can_reset_to_inherited: voice_overridden,
            items: catalog,
        },
        style_groups: build_style_groups(resolved_persona.as_deref()),
        delivery_cue,
        reading_shape: core.session.core.settings.reading_shape(&target),
        rate_milli: cfg.rate_milli,
        volume_milli: cfg.volume_milli,
        is_muted: cfg.muted,
        sample: ComboSampleSnapshot {
            char_count: sample_text.chars().count(),
            sample_text,
            synthesis_instruction: format!(
                "voice={} style={} rate={:.2}x volume={}%",
                res.voice_id,
                active_style.slug(),
                cfg.rate_milli as f32 / 1000.0,
                cfg.volume_milli / 10
            ),
            ax_preview_id: AxIdentifier::PREVIEW_BUTTON.to_string(),
        },
    }
}
