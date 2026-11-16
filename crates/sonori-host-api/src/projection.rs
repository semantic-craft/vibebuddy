use crate::snapshot::{
    MenuBarSnapshot, NowPlayingSnapshot, PersonaChipSnapshot, RecentDeliverySnapshot,
    StyleGroupSnapshot, WorkbenchSnapshot,
};
use crate::snapshot_bulletin::project_bulletin_overlay;
use crate::snapshot_lineup::{project_lineup_wall, project_voice_drawer};
use crate::snapshot_settings::{project_onboarding, project_settings};
use crate::state::{HostRuntimeCore, SuzuBellState};
use sonori_app::{LiveHostSession, SourceRunState};
use sonori_contract::{
    canonical_platforms, compose_style_custom_hint, persona_display_title, AxIdentifier,
    BroadcastMode, BroadcastStyle, PlatformLink, PlatformSnapshotEntry, PlaybackPhase, QuietMode,
    ReportPlaybackState, SpeakerIdentity, StyleCategory,
};
use std::collections::BTreeMap;

pub const DEFAULT_SYSTEM_VOICE: &str = "zh-CN-XiaoxiaoNeural";

pub fn project_workbench(core: &HostRuntimeCore) -> WorkbenchSnapshot {
    let store = core.session.core.app_store_snapshot(DEFAULT_SYSTEM_VOICE);
    let is_paused = core.session.core.ephemeral.is_paused || core.session.machine.is_paused;
    let bulletin = project_bulletin_overlay(core);
    let menu_bar = project_menu_bar(
        core,
        &store.playback_phase,
        store.pending_queue_count,
        bulletin.unread_count,
        true,
    );
    let now_playing = project_now_playing(core, &store.playback_phase, is_paused);
    let recent_deliveries = project_recent_deliveries(core);
    let lineup_wall = project_lineup_wall(core, &store);
    let voice_drawer = project_voice_drawer(core);
    let settings = project_settings(core, &store.platforms);
    let onboarding = project_onboarding(core, &store.platforms);

    WorkbenchSnapshot {
        api_version: crate::SONORI_HOST_API_VERSION,
        revision: core.revision,
        activation_policy: core.session.machine.activation_policy(),
        visible_windows: core.session.machine.visible_windows.iter().copied().collect(),
        key_window: core.session.machine.key_window,
        menu_bar,
        now_playing,
        recent_deliveries,
        capsule: core.session.machine.capsule.clone(),
        bulletin,
        lineup_wall,
        voice_drawer,
        settings,
        onboarding,
        relaunch_requested: core.session.relaunch_requested,
    }
}

pub(crate) fn project_menu_bar(
    core: &HostRuntimeCore,
    playback_phase: &PlaybackPhase,
    pending_queue_count: usize,
    unread_bulletin_count: usize,
    include_persona_chips: bool,
) -> MenuBarSnapshot {
    let quiet_mode = core.session.core.ephemeral.quiet_mode;
    let is_dnd = core.session.machine.manual_dnd || !matches!(quiet_mode, QuietMode::Off);
    let is_paused = core.session.core.ephemeral.is_paused || core.session.machine.is_paused;
    let broadcast_mode = core.session.core.settings.bulletin.mode;

    let bell_state = if is_dnd {
        SuzuBellState::DoNotDisturb
    } else if is_paused {
        SuzuBellState::Paused
    } else if broadcast_mode == BroadcastMode::SilentBulletin {
        SuzuBellState::SilentBulletin
    } else if matches!(
        playback_phase,
        PlaybackPhase::Speaking { .. } | PlaybackPhase::Preparing { .. }
    ) {
        SuzuBellState::Speaking
    } else if pending_queue_count > 0 {
        SuzuBellState::Pending
    } else {
        SuzuBellState::Quiet
    };

    let status_headline = match bell_state {
        SuzuBellState::Quiet => "安静待命".to_string(),
        SuzuBellState::Speaking => "正在朗读".to_string(),
        SuzuBellState::Pending => "等待播报".to_string(),
        SuzuBellState::Paused => "已暂停".to_string(),
        SuzuBellState::DoNotDisturb => "勿扰模式".to_string(),
        SuzuBellState::SilentBulletin => {
            if unread_bulletin_count > 0 {
                format!("静音简报 · {} 待阅", unread_bulletin_count)
            } else {
                "静音简报".to_string()
            }
        }
    };

    let badge_count = if broadcast_mode == BroadcastMode::SilentBulletin {
        unread_bulletin_count
    } else {
        pending_queue_count
    };
    let pending_badge_text = if broadcast_mode == BroadcastMode::SilentBulletin {
        if unread_bulletin_count > 0 {
            format!("待阅 {} 条", unread_bulletin_count)
        } else {
            "没有待阅".to_string()
        }
    } else if pending_queue_count > 0 {
        format!("待播 {} 条", pending_queue_count)
    } else {
        "没有待播".to_string()
    };

    let global_persona_id = core.session.core.settings.playback.global_persona_id.clone();
    let persona_chips = if include_persona_chips {
        build_persona_chips(global_persona_id.as_deref())
    } else {
        Vec::new()
    };
    let update_pill = match &core.session.update_state.phase {
        sonori_contract::UpdatePhase::UpdateAvailable { target_version, .. } => {
            Some(crate::snapshot::MenuBarUpdatePillSnapshot {
                title: format!("发现新版本 v{}", target_version),
                action_label: "查看".to_string(),
                is_ready_to_install: false,
                ax_id: AxIdentifier::MENU_UPDATE_PILL.to_string(),
            })
        }
        sonori_contract::UpdatePhase::ReadyToInstall { target_version, .. } => {
            Some(crate::snapshot::MenuBarUpdatePillSnapshot {
                title: format!("新版本 v{} 就绪", target_version),
                action_label: "前往安装".to_string(),
                is_ready_to_install: true,
                ax_id: AxIdentifier::MENU_UPDATE_PILL.to_string(),
            })
        }
        _ => None,
    };

    MenuBarSnapshot {
        bell_state,
        status_headline,
        pending_queue_count: badge_count,
        pending_badge_text,
        is_panel_open: core.session.machine.is_menu_panel_open(),
        show_menu_bar: core.session.core.settings.playback.show_menu_bar,
        manual_dnd: core.session.machine.manual_dnd,
        quiet_mode,
        broadcast_mode,
        unread_bulletin_count,
        global_persona_id,
        persona_chips,
        update_pill,
        ax_menu_icon: AxIdentifier::MENU_ICON.to_string(),
        ax_menu_phase: AxIdentifier::MENU_PHASE.to_string(),
    }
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
                        && parts_list[other_idx]
                            .as_deref()
                            .is_some_and(|other| !other.is_empty() && path_suffix(other, k) == candidate)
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

pub(crate) fn project_now_playing(
    core: &HostRuntimeCore,
    phase: &PlaybackPhase,
    is_paused: bool,
) -> NowPlayingSnapshot {
    let active_id = match phase {
        PlaybackPhase::Speaking { report_id, .. }
        | PlaybackPhase::Preparing { report_id, .. }
        | PlaybackPhase::Failed { report_id, .. } => Some(report_id.clone()),
        _ => core.session.core.ephemeral.queued_report_ids.first().cloned(),
    };
    let report = active_id.as_ref().and_then(|id| {
        core.session
            .core
            .ephemeral
            .reports
            .iter()
            .find(|r| &r.report_id == id)
    });
    let speaker = report.map(|r| r.agent.clone());
    let (speaker_title, voice_summary, body_text) = if let Some(rep) = report {
        let res = core.session.core.resolve_voice(&rep.agent, DEFAULT_SYSTEM_VOICE);
        let persona_id = core.session.core.settings.resolve_persona_id(&rep.agent);
        let cfg = core.session.core.settings.resolve_delivery(&rep.agent);
        let combined_cue = compose_style_custom_hint(
            &core.session.core.settings.bulletin.style_prompt,
            &cfg.custom_delivery_cue,
        );
        let mut parts = vec![persona_display_title(persona_id.as_deref()).to_string()];
        if !combined_cue.is_empty() {
            parts.push(combined_cue);
        }
        if cfg.rate_milli != 1000 {
            parts.push(format!("{:.1}x", cfg.rate_milli as f32 / 1000.0));
        }
        parts.push(res.voice_id);
        (
            speaker_display_name(&rep.agent),
            parts.join(" · "),
            rep.body_text.clone(),
        )
    } else {
        (
            "当前没有正在朗读的回报".to_string(),
            "空闲".to_string(),
            "当智能体完成会话或需要你确认时，这里会显示两句话内的新闻式摘要卡片。".to_string(),
        )
    };
    let is_speaking = matches!(
        phase,
        PlaybackPhase::Speaking { .. } | PlaybackPhase::Preparing { .. }
    );
    NowPlayingSnapshot {
        phase: phase.clone(),
        is_speaking,
        is_paused,
        active_report_id: active_id,
        speaker,
        speaker_title,
        voice_summary,
        body_text,
        can_pause_or_resume: is_speaking
            || is_paused
            || !core.session.core.ephemeral.queued_report_ids.is_empty(),
        can_skip: is_speaking || !core.session.core.ephemeral.queued_report_ids.is_empty(),
        ax_pause_id: AxIdentifier::PANEL_PAUSE.to_string(),
        ax_skip_id: AxIdentifier::PANEL_SKIP.to_string(),
        ax_quiet_id: AxIdentifier::PANEL_QUIET.to_string(),
    }
}

pub(crate) fn project_recent_deliveries(core: &HostRuntimeCore) -> Vec<RecentDeliverySnapshot> {
    let platforms = canonical_platforms();
    core.session
        .core
        .ephemeral
        .reports
        .iter()
        .rev()
        .take(3)
        .map(|rep| {
            let platform_name = platforms
                .iter()
                .find(|p| p.id == rep.agent.source)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| rep.agent.source.clone());
            let playback_state = core
                .session
                .core
                .report_state(&rep.report_id)
                .unwrap_or(ReportPlaybackState::Queued);
            RecentDeliverySnapshot {
                report_id: rep.report_id.clone(),
                speaker: rep.agent.clone(),
                platform_id: rep.agent.source.clone(),
                platform_name,
                speaker_label: speaker_display_name(&rep.agent),
                body_excerpt: rep.body_text.chars().take(120).collect(),
                is_opening: rep.is_opening,
                occurred_at_secs: rep.occurred_at_secs,
                playback_state,
            }
        })
        .collect()
}

pub(crate) fn effective_platform_link(session: &LiveHostSession, p: &PlatformSnapshotEntry) -> (PlatformLink, String, String) {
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
                return (PlatformLink::Unlinked, "正在启动本机监听 · 等待首条回报".to_string(), "正在启动".to_string());
            }
            Some(SourceRunState::Ready | SourceRunState::Disabled) | None => {}
        }
    }
    let fallback_health = if p.link.is_connected() { "正常" } else { "待接入" };
    (p.link, p.link.label(), fallback_health.to_string())
}
