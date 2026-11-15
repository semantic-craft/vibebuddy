use crate::state::{BrandTileSpec, HostRuntimeCore};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    BroadcastMode, BulletinCapacity, BulletinStage, BulletinStylePreset, BulletinSurface,
    ConversationKey, CornerAnchor, JumpFailureReason, QuietMode, SlipReadState, SpeakerIdentity,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulletinStyleChipSnapshot {
    pub preset: BulletinStylePreset,
    pub title: String,
    pub directive_hint: String,
    pub is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulletinSettingsSnapshot {
    pub mode: BroadcastMode,
    pub surface: BulletinSurface,
    pub capacity: BulletinCapacity,
    pub anchor: CornerAnchor,
    pub style_preset: BulletinStylePreset,
    pub style_prompt: String,
    pub style_chips: Vec<BulletinStyleChipSnapshot>,
    pub decision_triage_enabled: bool,
    pub gemini_decision_key_configured: bool,
    pub gemini_decision_status_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulletinSlipSnapshot {
    pub conversation_key: ConversationKey,
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub brand_tile: BrandTileSpec,
    pub project_title: String,
    pub session_disambiguator: Option<String>,
    pub headline: String,
    pub lead: String,
    pub highlights: Vec<String>,
    pub stage: BulletinStage,
    pub read_state: SlipReadState,
    pub status_badge_label: String,
    pub turn_count: u32,
    pub updated_at_secs: i64,
    pub jump_label: String,
    pub jump_failure: Option<JumpFailureReason>,
    pub jump_failure_text: Option<String>,
    pub ax_slip_id: String,
    pub ax_dismiss_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulletinOverlaySnapshot {
    pub is_visible: bool,
    pub mode: BroadcastMode,
    pub surface: BulletinSurface,
    pub capacity: BulletinCapacity,
    pub anchor: CornerAnchor,
    pub notch_expanded: bool,
    pub overflow_expanded: bool,
    pub unread_count: usize,
    pub visited_count: usize,
    pub overflow_total: usize,
    pub overflow_unread: usize,
    pub overflow_badge_label: Option<String>,
    pub collapsed_badge_title: String,
    pub collapsed_badge_headline: String,
    pub visible_slips: Vec<BulletinSlipSnapshot>,
}

pub(crate) fn project_bulletin_settings(core: &HostRuntimeCore) -> BulletinSettingsSnapshot {
    let b = &core.session.core.settings.bulletin;
    let style_chips = [
        (BulletinStylePreset::Wire, "电报快讯"),
        (BulletinStylePreset::ActionBrief, "行动督办"),
        (BulletinStylePreset::WarmDesk, "案头简报"),
        (BulletinStylePreset::Custom, "自定义文风"),
    ]
    .into_iter()
    .map(|(preset, title)| BulletinStyleChipSnapshot {
        preset,
        title: title.to_string(),
        directive_hint: preset.directive().to_string(),
        is_selected: b.style_preset == preset,
    })
    .collect();
    let gemini_state = core
        .session
        .provider_states
        .get(&sonori_contract::VoiceProvider::Gemini)
        .cloned()
        .unwrap_or(sonori_contract::ProviderConnectionState::NotConnected);
    BulletinSettingsSnapshot {
        mode: b.mode,
        surface: b.surface,
        capacity: b.capacity,
        anchor: b.anchor,
        style_preset: b.style_preset,
        style_prompt: b.style_prompt.clone(),
        style_chips,
        decision_triage_enabled: b.decision_triage_enabled,
        gemini_decision_key_configured: gemini_state.has_stored_key(),
        gemini_decision_status_text: gemini_state.status_text().to_string(),
    }
}

pub(crate) fn project_bulletin_overlay(core: &HostRuntimeCore) -> BulletinOverlaySnapshot {
    let cfg = &core.session.core.settings.bulletin;
    let board = &core.session.core.ephemeral.bulletin_board;
    let part = board.partition(cfg.capacity);
    let is_dnd = core.session.machine.manual_dnd
        || !matches!(core.session.core.ephemeral.quiet_mode, QuietMode::Off);

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for slip in &board.entries {
        *counts.entry(slip.project_title.as_str()).or_default() += 1;
    }

    let visible_slips = part
        .visible
        .iter()
        .map(|s| {
            let disambig = (counts.get(s.project_title.as_str()).copied().unwrap_or(0) > 1).then(|| {
                let n = s.conversation_key.session_key.chars().count();
                let tail: String = s.conversation_key.session_key.chars().skip(n.saturating_sub(4)).collect();
                format!("#{tail}")
            });
            let status_badge_label = if s.read_state == SlipReadState::Unread { "新回报" } else { "已跳转" }.to_string();
            let slug = format!("{}.{}", s.conversation_key.platform, s.conversation_key.session_key);
            BulletinSlipSnapshot {
                conversation_key: s.conversation_key.clone(),
                report_id: s.report_id.clone(),
                speaker: s.speaker.clone(),
                brand_tile: BrandTileSpec::for_platform(&s.conversation_key.platform),
                project_title: s.project_title.clone(),
                session_disambiguator: disambig,
                headline: s.content.headline.clone(),
                lead: s.content.lead.clone(),
                highlights: s.content.highlights.clone(),
                stage: s.stage,
                read_state: s.read_state,
                status_badge_label,
                turn_count: s.turn_count,
                updated_at_secs: s.updated_at_secs,
                jump_label: s.locator.jump_hint_label().to_string(),
                jump_failure: s.last_jump_failure,
                jump_failure_text: s.last_jump_failure.map(|f| f.user_message().to_string()),
                ax_slip_id: format!("sonori.bulletin.slip.{slug}"),
                ax_dismiss_id: format!("sonori.bulletin.dismiss.{slug}"),
            }
        })
        .collect();

    let overflow_badge_label = if part.overflow_total == 0 {
        None
    } else if board.overflow_expanded {
        Some("收起更多便签".to_string())
    } else if part.overflow_unread > 0 {
        Some(format!("+{} 待阅", part.overflow_unread))
    } else {
        Some(format!("+{} 已阅", part.overflow_total))
    };

    BulletinOverlaySnapshot {
        is_visible: cfg.mode.shows_bulletin() && !is_dnd && !board.entries.is_empty(),
        mode: cfg.mode,
        surface: cfg.surface,
        capacity: cfg.capacity,
        anchor: cfg.anchor,
        notch_expanded: board.notch_expanded,
        overflow_expanded: board.overflow_expanded && part.overflow_total > 0,
        unread_count: part.total_unread,
        visited_count: part.total_visited,
        overflow_total: part.overflow_total,
        overflow_unread: part.overflow_unread,
        overflow_badge_label,
        collapsed_badge_title: if part.total_unread > 0 {
            format!("{} 待阅", part.total_unread)
        } else {
            format!("{} 便签", board.entries.len())
        },
        collapsed_badge_headline: board
            .entries
            .iter()
            .max_by_key(|s| (s.updated_at_secs, s.generation.0))
            .map(|s| s.content.headline.clone())
            .unwrap_or_else(|| "静音简报待命".to_string()),
        visible_slips,
    }
}
