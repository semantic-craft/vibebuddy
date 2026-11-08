use crate::menu_panel::PlaybackIndicator;
use crate::theme::{Opacity, Size};
use crate::{
    AccessibilityNode, DrawerInteraction, GpuiComponentBinding, LineupCard,
    LineupSpeakerCandidate, LineupVoiceDrawer, LineupVoiceDrawerProjection,
    LineupVoiceDrawerState, LineupWall, MutedSpeakerEntry, PanelStatusInput, PlatformDetailState,
    SpeakerStanding, UiShellProjection, VoiceDrawerContext,
};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, AxIdentifier, HostTransition, OverriddenField, PlatformLink,
    PlaybackPhase, QuickPresetId, SettingsPanelId, ShellShortcut, ShellWindowId, SpeakerIdentity,
    UserIntent, VoiceSource,
};
use std::collections::{BTreeMap, BTreeSet};

pub mod ax_id {
    pub const WINDOW: &str = "lineup";
    pub const SETUP_CARD: &str = "sonori.lineup.setup";
    pub const SETUP_NEXT: &str = "sonori.lineup.setupNext";
    pub const SIDEBAR_ALL: &str = "sonori.lineup.all";
    pub const SEARCH_FIELD: &str = "sonori.lineup.search";
    pub const NEW_GROUP_BUTTON: &str = "sonori.lineup.newGroup";
    pub const GROUP_NAME_INPUT: &str = "sonori.lineup.groupName";
    pub const CANCEL_GROUP_BUTTON: &str = "sonori.lineup.cancelGroup";
    pub const CREATE_GROUP_BUTTON: &str = "sonori.lineup.createGroup";
    pub const LIFECYCLE_FILTER: &str = "sonori.lineup.lifecycleFilter";
    pub const LIFECYCLE_FILTER_ACTIVE: &str = "sonori.lineup.lifecycleFilter.active";
    pub const LIFECYCLE_FILTER_ENDED: &str = "sonori.lineup.lifecycleFilter.ended";
    pub const FALLBACK_NOTICE: &str = "sonori.lineup.fallbackNotice";
    pub const STOP_PREVIEW_BUTTON: &str = "sonori.lineup.stopPreview";
    pub const PLAYBACK_STATUS: &str = "sonori.lineup.playbackStatus";
    pub const QUEUE_STATUS: &str = "sonori.lineup.queueStatus";
    pub const PLATFORM_DISABLED: &str = "sonori.lineup.platformDisabled";
    pub const ENABLE_PLATFORM_BUTTON: &str = "sonori.lineup.enablePlatform";
    pub const EMPTY_STATE: &str = "sonori.lineup.empty";
    pub const RESET_FILTERS_BUTTON: &str = "sonori.lineup.resetFilters";
    pub const CONNECT_BUTTON: &str = "sonori.lineup.connect";
    pub const NOTICE_TOAST: &str = "sonori.lineup.notice";
    pub const INSPECTOR_DRAWER: &str = "sonori.lineup.inspector";

    pub fn sidebar_platform(platform_id: &str) -> String {
        format!("sonori.lineup.platform.{platform_id}")
    }

    pub fn sidebar_platform_settings(platform_id: &str) -> String {
        format!("sonori.lineup.platform.{platform_id}.settings")
    }

    pub fn sidebar_group(group_name: &str) -> String {
        format!("sonori.lineup.group.{group_name}")
    }

    pub fn sidebar_group_presets(group_name: &str) -> String {
        format!("sonori.lineup.group.{group_name}.presets")
    }

    pub fn section_header(platform_id: &str) -> String {
        format!("sonori.lineup.section.{platform_id}")
    }

    pub fn speaker_row(token: &str) -> String {
        format!("sonori.lineup.row.{token}")
    }

    pub fn speaker_row_subtitle(token: &str) -> String {
        format!("sonori.lineup.row.{token}.subtitle")
    }

    pub fn speaker_row_new(token: &str) -> String {
        format!("sonori.lineup.row.{token}.new")
    }

    pub fn speaker_row_standing(token: &str) -> String {
        format!("sonori.lineup.row.{token}.standing")
    }

    pub fn speaker_row_time(token: &str) -> String {
        format!("sonori.lineup.row.{token}.time")
    }

    pub fn speaker_row_preview(token: &str) -> String {
        format!("sonori.lineup.row.{token}.preview")
    }

    pub fn speaker_row_mute_switch(token: &str) -> String {
        format!("sonori.lineup.row.{token}.muteSwitch")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(tag = "scope", content = "value", rename_all = "camelCase")]
pub enum LineupSidebarScope {
    #[default]
    All,
    Platform(String),
    CustomGroup(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupProgressCard {
    pub linked_count: usize,
    pub total_count: usize,
    pub headline: String,
    pub percent_mono: String,
    pub progress_permille: u16,
    pub progress_ax_label: String,
    pub progress_ax_value: String,
    pub next_step_title: String,
    pub next_step_ax_id: String,
    pub next_step_focusable: bool,
    pub target_platform_id: Option<String>,
}

impl SetupProgressCard {
    pub fn resolve(
        enabled_platforms: &BTreeSet<String>,
        platform_links: &BTreeMap<String, PlatformLink>,
    ) -> Option<Self> {
        let canonical = canonical_platforms();
        let active: Vec<_> = canonical
            .iter()
            .filter(|p| enabled_platforms.contains(&p.id))
            .collect();
        let total_count = active.len().max(1);
        let linked_count = active
            .iter()
            .filter(|p| {
                platform_links
                    .get(&p.id)
                    .copied()
                    .unwrap_or(PlatformLink::AwaitingOptIn)
                    .is_connected()
            })
            .count();

        if linked_count >= active.len() && !active.is_empty() {
            return None;
        }

        let progress_permille = ((linked_count * 1000) / total_count).min(1000) as u16;
        let percent = ((linked_count * 100) / total_count).min(100);
        let next_unlinked = active.iter().find(|p| {
            !platform_links
                .get(&p.id)
                .copied()
                .unwrap_or(PlatformLink::AwaitingOptIn)
                .is_connected()
        });

        let (next_step_copy, target_platform_id) = match next_unlinked {
            Some(p) if p.id == "cindy" => (
                "导入 Cindy 插件接收回报".to_string(),
                Some(p.id.clone()),
            ),
            Some(p) => (
                format!("接入 {} 接收首条回报", p.name),
                Some(p.id.clone()),
            ),
            None => ("打开来源设置启用平台".to_string(), None),
        };

        Some(Self {
            linked_count,
            total_count,
            headline: format!("已接入 {linked_count}/{total_count} 个平台"),
            percent_mono: format!("{percent}%"),
            progress_permille,
            progress_ax_label: "平台接入进度".to_string(),
            progress_ax_value: format!("已接入 {linked_count} 个，共 {total_count} 个"),
            next_step_title: format!("下一步：{next_step_copy} \u{203a}"),
            next_step_ax_id: ax_id::SETUP_NEXT.to_string(),
            next_step_focusable: false,
            target_platform_id,
        })
    }

    pub fn progress_fraction(&self) -> f32 {
        (f32::from(self.progress_permille) / 1000.0).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarAllRow {
    pub ax_id: String,
    pub title: String,
    pub subtitle: String,
    pub speaker_count: usize,
    pub is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarPlatformRow {
    pub platform_id: String,
    pub platform_name: String,
    pub link: PlatformLink,
    pub is_connected: bool,
    pub status_copy: String,
    pub speaker_count: usize,
    pub is_selected: bool,
    pub ax_id: String,
    pub settings_ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomSpeakerGroup {
    pub name: String,
    pub members: Vec<SpeakerIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarCustomGroupRow {
    pub name: String,
    pub speaker_count: usize,
    pub is_selected: bool,
    pub ax_id: String,
    pub presets_ax_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewGroupDialogState {
    pub is_open: bool,
    pub draft_name: String,
}

impl NewGroupDialogState {
    pub fn can_submit(&self) -> bool {
        !self.draft_name.trim().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupToolbarModel {
    pub title: String,
    pub subtitle: String,
    pub search_query: String,
    pub search_placeholder: String,
    pub new_group_dialog: NewGroupDialogState,
    pub selected_group_presets_ax_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleFilterTab {
    pub show_ended: bool,
    pub ax_id: String,
    pub label: String,
    pub count: usize,
    pub is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackStatusBadge {
    pub indicator: PlaybackIndicator,
    pub label: String,
    pub ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueStatusBadge {
    pub is_paused: bool,
    pub pending_count: usize,
    pub label: String,
    pub ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleBarModel {
    pub filter_tabs: [LifecycleFilterTab; 2],
    pub fallback_notice: Option<String>,
    pub is_previewing_voice: bool,
    pub playback_status: Option<PlaybackStatusBadge>,
    pub queue_status: Option<QueueStatusBadge>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeakerScopePrefix {
    Platform,
    Project,
    Session,
}

impl SpeakerScopePrefix {
    pub fn resolve(identity: &SpeakerIdentity) -> Self {
        if identity.is_platform_speaker() {
            Self::Platform
        } else if identity.is_project_speaker() {
            Self::Project
        } else {
            Self::Session
        }
    }

    pub fn format_title(self, display_name: &str) -> String {
        match self {
            Self::Platform => format!("平台 · {display_name}"),
            Self::Project => format!("项目 · {display_name}"),
            Self::Session => display_name.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnnouncementRuleIcon {
    Bell,
    Star,
    TextBubble,
}

impl AnnouncementRuleIcon {
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Bell => "bell",
            Self::Star => "star",
            Self::TextBubble => "text.bubble",
        }
    }

    pub const fn ax_label(self) -> &'static str {
        match self {
            Self::Bell => "开场与完场均播报",
            Self::Star => "仅完场播报",
            Self::TextBubble => "配有自定义播报提示词",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupRowMetadata {
    pub subtitle: Option<String>,
    pub relative_time_label: Option<String>,
    pub is_new: bool,
    pub rule_icon: Option<AnnouncementRuleIcon>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupRowModel {
    pub card: LineupCard,
    pub token: String,
    pub scope_prefix: SpeakerScopePrefix,
    pub formatted_title: String,
    pub subtitle: String,
    pub is_new: bool,
    pub rule_icon: Option<AnnouncementRuleIcon>,
    pub relative_time_label: String,
    pub is_muted: bool,
    pub is_speaking: bool,
    pub is_previewing_this_row: bool,
    pub is_selected_in_inspector: bool,
    pub row_ax_id: String,
    pub subtitle_ax_id: String,
    pub new_badge_ax_id: String,
    pub standing_ax_id: String,
    pub time_ax_id: String,
    pub preview_ax_id: String,
    pub mute_switch_ax_id: String,
}

impl LineupRowModel {
    pub const fn row_opacity(&self) -> f32 {
        if self.is_muted && !self.is_speaking {
            Opacity::MUTED_ROW
        } else {
            Opacity::VISIBLE
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupSectionModel {
    pub platform_id: String,
    pub platform_name: String,
    pub header_ax_id: String,
    pub summary_text: String,
    pub rows: Vec<LineupRowModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LineupEmptyStateSnapshot {
    None,
    PlatformDisabled {
        platform_id: String,
        platform_name: String,
    },
    NoSpeakers {
        show_ended: bool,
        can_reset_filters: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupInspectorModel {
    pub selected_speaker: SpeakerIdentity,
    pub speaker_display_name: String,
    pub drawer_state: LineupVoiceDrawerState,
    pub drawer_context: VoiceDrawerContext,
    pub projection: LineupVoiceDrawerProjection,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupWallExtras {
    pub sidebar_scope: LineupSidebarScope,
    pub custom_groups: Vec<CustomSpeakerGroup>,
    pub new_group_dialog: NewGroupDialogState,
    pub row_metadata: BTreeMap<SpeakerIdentity, LineupRowMetadata>,
    pub previewing_speaker: Option<SpeakerIdentity>,
    pub fallback_notice: Option<String>,
    pub toast_notice: Option<String>,
}

impl LineupWallExtras {
    pub fn from_preview_or_default(shell: &UiShellProjection) -> Self {
        shell.lineup_extras.clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupWallSnapshot {
    pub core: LineupWall,
    pub sidebar_scope: LineupSidebarScope,
    pub setup_progress: Option<SetupProgressCard>,
    pub sidebar_all: SidebarAllRow,
    pub sidebar_platforms: Vec<SidebarPlatformRow>,
    pub sidebar_custom_groups: Vec<SidebarCustomGroupRow>,
    pub toolbar: LineupToolbarModel,
    pub lifecycle_bar: LifecycleBarModel,
    pub sections: Vec<LineupSectionModel>,
    pub empty_state: LineupEmptyStateSnapshot,
    pub inspector: Option<LineupInspectorModel>,
    pub toast_notice: Option<String>,
    pub ax_root: AccessibilityNode,
}

impl LineupWallSnapshot {
    pub const WINDOW_WIDTH_PT: f32 = Size::LINEUP_WIDTH;
    pub const WINDOW_HEIGHT_PT: f32 = Size::LINEUP_HEIGHT;
    pub const SIDEBAR_MIN_PT: f32 = Size::LINEUP_SIDEBAR_MIN;
    pub const SIDEBAR_IDEAL_PT: f32 = Size::LINEUP_SIDEBAR_IDEAL;
    pub const SIDEBAR_MAX_PT: f32 = Size::LINEUP_SIDEBAR_MAX;
    pub const CONTENT_MIN_PT: f32 = Size::LINEUP_CONTENT_MIN;
    pub const INSPECTOR_MIN_PT: f32 = Size::INSPECTOR_MIN;
    pub const INSPECTOR_IDEAL_PT: f32 = Size::INSPECTOR_IDEAL;
    pub const INSPECTOR_MAX_PT: f32 = Size::INSPECTOR_MAX;

    pub fn project_from_shell(
        shell: &UiShellProjection,
        status_input: &PanelStatusInput,
    ) -> Self {
        Self::from_shell(shell, status_input, &shell.lineup_extras)
    }

    pub fn from_shell(
        shell: &UiShellProjection,
        status_input: &PanelStatusInput,
        extras: &LineupWallExtras,
    ) -> Self {
        let (enabled_platforms, candidates) = match &shell.lineup_preview {
            Some(fixture) => (fixture.enabled_platforms.clone(), fixture.candidates.clone()),
            None => {
                let enabled: BTreeSet<String> = shell
                    .settings_state
                    .sources
                    .platform_links
                    .iter()
                    .filter(|(_, link)| !matches!(link, PlatformLink::TurnedOff))
                    .map(|(id, _)| id.clone())
                    .collect();
                (enabled, Vec::new())
            }
        };

        let core = LineupWall::project(
            &enabled_platforms,
            &candidates,
            shell.show_ended_speakers,
            &shell.search_query,
        );

        let unmerged_candidates: Vec<&LineupSpeakerCandidate> = candidates
            .iter()
            .filter(|c| {
                let is_individual =
                    !c.identity.is_platform_speaker() && !c.identity.is_project_speaker();
                !(is_individual && c.is_merged_into_project_or_platform)
            })
            .collect();

        let is_active_candidate = |c: &LineupSpeakerCandidate| -> bool {
            c.identity.is_platform_speaker()
                || c.identity.is_project_speaker()
                || c.is_pinned
                || c.is_active_session
        };

        let setup_progress = SetupProgressCard::resolve(
            &enabled_platforms,
            &shell.settings_state.sources.platform_links,
        );

        let all_active_count = unmerged_candidates
            .iter()
            .filter(|c| enabled_platforms.contains(&c.identity.source) && is_active_candidate(c))
            .count();

        let sidebar_all = SidebarAllRow {
            ax_id: ax_id::SIDEBAR_ALL.to_string(),
            title: "全部".to_string(),
            subtitle: "所有平台".to_string(),
            speaker_count: all_active_count,
            is_selected: matches!(extras.sidebar_scope, LineupSidebarScope::All),
        };

        let sidebar_platforms: Vec<SidebarPlatformRow> = canonical_platforms()
            .into_iter()
            .map(|p| {
                let link = shell
                    .settings_state
                    .sources
                    .platform_links
                    .get(&p.id)
                    .copied()
                    .unwrap_or(PlatformLink::AwaitingOptIn);
                let speaker_count = unmerged_candidates
                    .iter()
                    .filter(|c| c.identity.source == p.id && is_active_candidate(c))
                    .count();
                let is_selected = matches!(
                    &extras.sidebar_scope,
                    LineupSidebarScope::Platform(sel) if sel == &p.id
                );
                SidebarPlatformRow {
                    ax_id: ax_id::sidebar_platform(&p.id),
                    settings_ax_id: ax_id::sidebar_platform_settings(&p.id),
                    platform_id: p.id,
                    platform_name: p.name,
                    link,
                    is_connected: link.is_connected(),
                    status_copy: link.label(),
                    speaker_count,
                    is_selected,
                }
            })
            .collect();

        let sidebar_custom_groups: Vec<SidebarCustomGroupRow> = extras
            .custom_groups
            .iter()
            .map(|g| {
                let is_selected = matches!(
                    &extras.sidebar_scope,
                    LineupSidebarScope::CustomGroup(sel) if sel == &g.name
                );
                SidebarCustomGroupRow {
                    ax_id: ax_id::sidebar_group(&g.name),
                    presets_ax_id: ax_id::sidebar_group_presets(&g.name),
                    name: g.name.clone(),
                    speaker_count: g.members.len(),
                    is_selected,
                }
            })
            .collect();

        let scope_matches = |c: &LineupSpeakerCandidate| -> bool {
            match &extras.sidebar_scope {
                LineupSidebarScope::All => enabled_platforms.contains(&c.identity.source),
                LineupSidebarScope::Platform(pid) => {
                    &c.identity.source == pid && enabled_platforms.contains(pid)
                }
                LineupSidebarScope::CustomGroup(gname) => extras
                    .custom_groups
                    .iter()
                    .find(|g| &g.name == gname)
                    .is_some_and(|g| g.members.contains(&c.identity)),
            }
        };

        let active_tab_count = unmerged_candidates
            .iter()
            .filter(|c| scope_matches(c) && is_active_candidate(c))
            .count();
        let ended_tab_count = unmerged_candidates
            .iter()
            .filter(|c| scope_matches(c) && !is_active_candidate(c))
            .count();

        let filter_tabs = [
            LifecycleFilterTab {
                show_ended: false,
                ax_id: ax_id::LIFECYCLE_FILTER_ACTIVE.to_string(),
                label: format!("使用中 ({active_tab_count})"),
                count: active_tab_count,
                is_selected: !shell.show_ended_speakers,
            },
            LifecycleFilterTab {
                show_ended: true,
                ax_id: ax_id::LIFECYCLE_FILTER_ENDED.to_string(),
                label: format!("不活跃 ({ended_tab_count})"),
                count: ended_tab_count,
                is_selected: shell.show_ended_speakers,
            },
        ];

        let is_reading =
            status_input.reading || matches!(status_input.phase, PlaybackPhase::Speaking { .. });
        let is_paused =
            status_input.is_paused || matches!(status_input.phase, PlaybackPhase::Paused { .. });

        let playback_status = if is_reading || is_paused {
            let indicator = PlaybackIndicator::from_phase(
                &status_input.phase,
                &status_input.quiet,
                status_input.pending,
            );
            let label = if is_reading {
                match status_input
                    .playing_voice_label
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(v) => format!("正在朗读 · {v}"),
                    None => "正在朗读".to_string(),
                }
            } else {
                "已暂停".to_string()
            };
            Some(PlaybackStatusBadge {
                indicator,
                label,
                ax_id: ax_id::PLAYBACK_STATUS.to_string(),
            })
        } else {
            None
        };

        let queue_status = if status_input.pending > 0 {
            let label = if is_paused {
                format!("队列已暂停 · {}", status_input.pending)
            } else {
                format!("队列 {}", status_input.pending)
            };
            Some(QueueStatusBadge {
                is_paused,
                pending_count: status_input.pending,
                label,
                ax_id: ax_id::QUEUE_STATUS.to_string(),
            })
        } else {
            None
        };

        let lifecycle_bar = LifecycleBarModel {
            filter_tabs,
            fallback_notice: extras.fallback_notice.clone(),
            is_previewing_voice: extras.previewing_speaker.is_some(),
            playback_status,
            queue_status,
        };

        let inspector_speaker = shell.voice_drawer.as_ref().map(|(st, _)| &st.speaker);
        let candidate_lookup: BTreeMap<&SpeakerIdentity, &LineupSpeakerCandidate> =
            candidates.iter().map(|c| (&c.identity, c)).collect();

        let mut sections = Vec::new();
        for group in &core.groups {
            let group_in_scope = match &extras.sidebar_scope {
                LineupSidebarScope::All => true,
                LineupSidebarScope::Platform(pid) => &group.platform_id == pid,
                LineupSidebarScope::CustomGroup(_) => true,
            };
            if !group_in_scope {
                continue;
            }

            let mut rows = Vec::new();
            for card in &group.cards {
                if let LineupSidebarScope::CustomGroup(gname) = &extras.sidebar_scope {
                    let in_group = extras
                        .custom_groups
                        .iter()
                        .find(|g| &g.name == gname)
                        .is_some_and(|g| g.members.contains(&card.identity));
                    if !in_group {
                        continue;
                    }
                }

                let cand = candidate_lookup.get(&card.identity).copied();
                let is_muted = cand
                    .map(|c| c.is_muted)
                    .unwrap_or(matches!(card.standing, SpeakerStanding::Muted));
                let is_speaking = cand
                    .map(|c| c.is_speaking)
                    .unwrap_or(matches!(card.standing, SpeakerStanding::Reading));

                let meta = extras.row_metadata.get(&card.identity);
                let scope_prefix = SpeakerScopePrefix::resolve(&card.identity);
                let formatted_title = scope_prefix.format_title(&card.display_name);
                let default_subtitle = if let Some(prefix) = &card.opening_prefix {
                    format!("开场白：{prefix}")
                } else if card.identity.is_platform_speaker() {
                    format!("{} 平台默认播报配置", card.platform_name)
                } else {
                    format!("{} · {}", card.platform_name, card.inheritance.chip)
                };
                let subtitle = meta
                    .and_then(|m| m.subtitle.clone())
                    .unwrap_or(default_subtitle);
                let relative_time_label = meta
                    .and_then(|m| m.relative_time_label.clone())
                    .unwrap_or_else(|| {
                        if is_speaking {
                            "刚刚".to_string()
                        } else {
                            "—".to_string()
                        }
                    });
                let is_new = meta.is_some_and(|m| m.is_new);
                let rule_icon = meta.and_then(|m| m.rule_icon).or_else(|| {
                    if card.opening_prefix.is_some() {
                        Some(AnnouncementRuleIcon::TextBubble)
                    } else if shell.settings_state.general.announces_turn_start
                        && shell.settings_state.general.announces_turn_finish
                    {
                        Some(AnnouncementRuleIcon::Bell)
                    } else if shell.settings_state.general.announces_turn_finish {
                        Some(AnnouncementRuleIcon::Star)
                    } else {
                        None
                    }
                });

                let token = card.identity.drag_token();
                rows.push(LineupRowModel {
                    row_ax_id: ax_id::speaker_row(&token),
                    subtitle_ax_id: ax_id::speaker_row_subtitle(&token),
                    new_badge_ax_id: ax_id::speaker_row_new(&token),
                    standing_ax_id: ax_id::speaker_row_standing(&token),
                    time_ax_id: ax_id::speaker_row_time(&token),
                    preview_ax_id: ax_id::speaker_row_preview(&token),
                    mute_switch_ax_id: ax_id::speaker_row_mute_switch(&token),
                    card: card.clone(),
                    token,
                    scope_prefix,
                    formatted_title,
                    subtitle,
                    is_new,
                    rule_icon,
                    relative_time_label,
                    is_muted,
                    is_speaking,
                    is_previewing_this_row: extras.previewing_speaker.as_ref()
                        == Some(&card.identity),
                    is_selected_in_inspector: inspector_speaker == Some(&card.identity),
                });
            }

            if !rows.is_empty() {
                let total_in_section = rows.len();
                let muted_in_section = rows.iter().filter(|r| r.is_muted).count();
                let summary_text = if muted_in_section > 0 {
                    format!("{total_in_section} 个声音配置 · {muted_in_section} 个已静音")
                } else {
                    format!("{total_in_section} 个声音配置")
                };
                sections.push(LineupSectionModel {
                    header_ax_id: ax_id::section_header(&group.platform_id),
                    platform_id: group.platform_id.clone(),
                    platform_name: group.platform_name.clone(),
                    summary_text,
                    rows,
                });
            }
        }

        let total_voice_configs = unmerged_candidates
            .iter()
            .filter(|c| enabled_platforms.contains(&c.identity.source))
            .count();
        let muted_projects_count = unmerged_candidates
            .iter()
            .filter(|c| enabled_platforms.contains(&c.identity.source) && c.is_muted)
            .count()
            .max(shell.settings_state.general.muted_projects.len());

        let mut subtitle =
            format!("{total_voice_configs} 个声音配置 · {muted_projects_count} 个项目已静音");
        if is_reading {
            subtitle.push_str(" · 正在朗读");
        }

        let selected_group_presets_ax_id = match &extras.sidebar_scope {
            LineupSidebarScope::CustomGroup(name) => Some(ax_id::sidebar_group_presets(name)),
            _ => None,
        };

        let toolbar = LineupToolbarModel {
            title: "阵容".to_string(),
            subtitle,
            search_query: shell.search_query.clone(),
            search_placeholder: "搜索说话者或音色".to_string(),
            new_group_dialog: extras.new_group_dialog.clone(),
            selected_group_presets_ax_id,
        };

        let empty_state = if !sections.is_empty() {
            LineupEmptyStateSnapshot::None
        } else if let LineupSidebarScope::Platform(pid) = &extras.sidebar_scope {
            let link = shell
                .settings_state
                .sources
                .platform_links
                .get(pid)
                .copied()
                .unwrap_or(PlatformLink::AwaitingOptIn);
            if matches!(link, PlatformLink::TurnedOff) || !enabled_platforms.contains(pid) {
                let pname = canonical_platforms()
                    .into_iter()
                    .find(|p| &p.id == pid)
                    .map(|p| p.name)
                    .unwrap_or_else(|| pid.clone());
                LineupEmptyStateSnapshot::PlatformDisabled {
                    platform_id: pid.clone(),
                    platform_name: pname,
                }
            } else {
                LineupEmptyStateSnapshot::NoSpeakers {
                    show_ended: shell.show_ended_speakers,
                    can_reset_filters: !shell.search_query.trim().is_empty()
                        || shell.show_ended_speakers,
                }
            }
        } else {
            LineupEmptyStateSnapshot::NoSpeakers {
                show_ended: shell.show_ended_speakers,
                can_reset_filters: !shell.search_query.trim().is_empty()
                    || shell.show_ended_speakers
                    || !matches!(extras.sidebar_scope, LineupSidebarScope::All),
            }
        };

        let inspector = shell
            .voice_drawer
            .as_ref()
            .map(|(drawer_state, drawer_ctx)| {
                let projection = LineupVoiceDrawer::project(drawer_state, drawer_ctx);
                let speaker_display_name = candidate_lookup
                    .get(&drawer_state.speaker)
                    .map(|c| c.display_name.clone())
                    .unwrap_or_else(|| drawer_ctx.platform_name.clone());
                LineupInspectorModel {
                    selected_speaker: drawer_state.speaker.clone(),
                    speaker_display_name,
                    drawer_state: drawer_state.clone(),
                    drawer_context: drawer_ctx.clone(),
                    projection,
                }
            });

        let ax_root = Self::build_ax_tree(
            &setup_progress,
            &sidebar_all,
            &sidebar_platforms,
            &sidebar_custom_groups,
            &toolbar,
            &lifecycle_bar,
            &sections,
            &empty_state,
            &inspector,
            extras.toast_notice.as_deref(),
        );

        Self {
            core,
            sidebar_scope: extras.sidebar_scope.clone(),
            setup_progress,
            sidebar_all,
            sidebar_platforms,
            sidebar_custom_groups,
            toolbar,
            lifecycle_bar,
            sections,
            empty_state,
            inspector,
            toast_notice: extras.toast_notice.clone(),
            ax_root,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_ax_tree(
        setup_progress: &Option<SetupProgressCard>,
        sidebar_all: &SidebarAllRow,
        sidebar_platforms: &[SidebarPlatformRow],
        sidebar_custom_groups: &[SidebarCustomGroupRow],
        toolbar: &LineupToolbarModel,
        lifecycle_bar: &LifecycleBarModel,
        sections: &[LineupSectionModel],
        empty_state: &LineupEmptyStateSnapshot,
        inspector: &Option<LineupInspectorModel>,
        toast_notice: Option<&str>,
    ) -> AccessibilityNode {
        let mut children = Vec::new();

        if let Some(setup) = setup_progress {
            let next_btn = AccessibilityNode {
                identifier: Some(setup.next_step_ax_id.clone()),
                role: "AXButton".to_string(),
                label: setup.next_step_title.clone(),
                value: setup.target_platform_id.clone(),
                enabled: true,
                focusable: setup.next_step_focusable,
                focus_effect_disabled: true,
                component_binding: None,
                children: Vec::new(),
            };
            children.push(AccessibilityNode {
                identifier: Some(ax_id::SETUP_CARD.to_string()),
                role: "AXGroup".to_string(),
                label: setup.progress_ax_label.clone(),
                value: Some(setup.progress_ax_value.clone()),
                enabled: true,
                focusable: false,
                focus_effect_disabled: false,
                component_binding: None,
                children: vec![next_btn],
            });
        }

        children.push(AccessibilityNode {
            identifier: Some(sidebar_all.ax_id.clone()),
            role: "AXButton".to_string(),
            label: sidebar_all.title.clone(),
            value: Some(format!("{} 个说话者", sidebar_all.speaker_count)),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: None,
            children: Vec::new(),
        });

        for p in sidebar_platforms {
            let settings_btn = AccessibilityNode::simple(
                Some(p.settings_ax_id.clone()),
                "AXButton",
                format!("{} 平台设置", p.platform_name),
                true,
                Vec::new(),
            );
            children.push(AccessibilityNode {
                identifier: Some(p.ax_id.clone()),
                role: "AXButton".to_string(),
                label: p.platform_name.clone(),
                value: Some(format!("{} · {}", p.status_copy, p.speaker_count)),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: None,
                children: vec![settings_btn],
            });
        }

        for g in sidebar_custom_groups {
            let presets_btn = AccessibilityNode::simple(
                Some(g.presets_ax_id.clone()),
                "AXButton",
                format!("套用预设包到 {}", g.name),
                true,
                Vec::new(),
            );
            children.push(AccessibilityNode {
                identifier: Some(g.ax_id.clone()),
                role: "AXButton".to_string(),
                label: g.name.clone(),
                value: Some(format!("{} 个说话者", g.speaker_count)),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: None,
                children: vec![presets_btn],
            });
        }

        children.push(AccessibilityNode {
            identifier: Some(ax_id::SEARCH_FIELD.to_string()),
            role: "AXTextField".to_string(),
            label: toolbar.search_placeholder.clone(),
            value: Some(toolbar.search_query.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: Some(GpuiComponentBinding::SearchInput {
                query: toolbar.search_query.clone(),
            }),
            children: Vec::new(),
        });

        children.push(AccessibilityNode::simple(
            Some(ax_id::NEW_GROUP_BUTTON),
            "AXButton",
            "新建分组…",
            true,
            Vec::new(),
        ));
        children.push(AccessibilityNode::simple(
            Some(AxIdentifier::LINEUP_NEW_GROUP),
            "AXButton",
            "新建分组",
            true,
            Vec::new(),
        ));

        if toolbar.new_group_dialog.is_open {
            children.push(AccessibilityNode {
                identifier: Some(ax_id::GROUP_NAME_INPUT.to_string()),
                role: "AXTextField".to_string(),
                label: "分组名称".to_string(),
                value: Some(toolbar.new_group_dialog.draft_name.clone()),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: None,
                children: Vec::new(),
            });
            children.push(AccessibilityNode::simple(
                Some(ax_id::CANCEL_GROUP_BUTTON),
                "AXButton",
                "取消",
                true,
                Vec::new(),
            ));
            children.push(AccessibilityNode::simple(
                Some(ax_id::CREATE_GROUP_BUTTON),
                "AXButton",
                "创建",
                toolbar.new_group_dialog.can_submit(),
                Vec::new(),
            ));
        }

        let active_tab_label = lifecycle_bar
            .filter_tabs
            .iter()
            .find(|t| t.is_selected)
            .map(|t| t.label.clone())
            .unwrap_or_default();
        let tab_labels: Vec<String> = lifecycle_bar
            .filter_tabs
            .iter()
            .map(|t| t.label.clone())
            .collect();

        children.push(AccessibilityNode {
            identifier: Some(ax_id::LIFECYCLE_FILTER.to_string()),
            role: "AXTabGroup".to_string(),
            label: "说话者生命周期筛选".to_string(),
            value: Some(active_tab_label.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: Some(GpuiComponentBinding::SegmentedTabs {
                active_tab: active_tab_label,
                tabs: tab_labels,
            }),
            children: lifecycle_bar
                .filter_tabs
                .iter()
                .map(|t| {
                    AccessibilityNode::simple(
                        Some(t.ax_id.clone()),
                        "AXRadioButton",
                        t.label.clone(),
                        true,
                        Vec::new(),
                    )
                })
                .collect(),
        });

        if let Some(notice) = &lifecycle_bar.fallback_notice {
            children.push(AccessibilityNode::simple(
                Some(ax_id::FALLBACK_NOTICE),
                "AXStaticText",
                notice.clone(),
                true,
                Vec::new(),
            ));
        }

        if lifecycle_bar.is_previewing_voice {
            children.push(AccessibilityNode::simple(
                Some(ax_id::STOP_PREVIEW_BUTTON),
                "AXButton",
                "停止试听",
                true,
                Vec::new(),
            ));
        }

        if let Some(pb) = &lifecycle_bar.playback_status {
            children.push(AccessibilityNode::simple(
                Some(pb.ax_id.clone()),
                "AXStaticText",
                pb.label.clone(),
                true,
                Vec::new(),
            ));
        }

        if let Some(qs) = &lifecycle_bar.queue_status {
            children.push(AccessibilityNode::simple(
                Some(qs.ax_id.clone()),
                "AXStaticText",
                qs.label.clone(),
                true,
                Vec::new(),
            ));
        }

        for sec in sections {
            let row_nodes: Vec<AccessibilityNode> = sec
                .rows
                .iter()
                .map(|row| {
                    let mut row_children = vec![
                        AccessibilityNode::simple(
                            Some(row.subtitle_ax_id.clone()),
                            "AXStaticText",
                            row.subtitle.clone(),
                            true,
                            Vec::new(),
                        ),
                        AccessibilityNode::simple(
                            Some(row.time_ax_id.clone()),
                            "AXStaticText",
                            row.relative_time_label.clone(),
                            true,
                            Vec::new(),
                        ),
                        AccessibilityNode::simple(
                            Some(row.preview_ax_id.clone()),
                            "AXButton",
                            if row.is_previewing_this_row {
                                "停止试听"
                            } else {
                                "试听"
                            },
                            true,
                            Vec::new(),
                        ),
                        AccessibilityNode {
                            identifier: Some(row.mute_switch_ax_id.clone()),
                            role: "AXCheckBox".to_string(),
                            label: format!("静音 {}", row.card.display_name),
                            value: Some(if row.is_muted { "1" } else { "0" }.to_string()),
                            enabled: true,
                            focusable: true,
                            focus_effect_disabled: false,
                            component_binding: None,
                            children: Vec::new(),
                        },
                    ];
                    if row.is_new {
                        row_children.push(AccessibilityNode::simple(
                            Some(row.new_badge_ax_id.clone()),
                            "AXStaticText",
                            "新",
                            true,
                            Vec::new(),
                        ));
                    }
                    if let Some(st_label) = &row.card.standing_label {
                        row_children.push(AccessibilityNode::simple(
                            Some(row.standing_ax_id.clone()),
                            "AXStaticText",
                            st_label.clone(),
                            true,
                            Vec::new(),
                        ));
                    }
                    AccessibilityNode {
                        identifier: Some(row.row_ax_id.clone()),
                        role: "AXRow".to_string(),
                        label: row.formatted_title.clone(),
                        value: Some(format!(
                            "{} · {}",
                            row.card.inheritance.ax_value, row.card.standing_spoken
                        )),
                        enabled: true,
                        focusable: true,
                        focus_effect_disabled: false,
                        component_binding: None,
                        children: row_children,
                    }
                })
                .collect();

            children.push(AccessibilityNode {
                identifier: Some(sec.header_ax_id.clone()),
                role: "AXGroup".to_string(),
                label: sec.platform_name.clone(),
                value: Some(sec.summary_text.clone()),
                enabled: true,
                focusable: false,
                focus_effect_disabled: false,
                component_binding: None,
                children: row_nodes,
            });
        }

        match empty_state {
            LineupEmptyStateSnapshot::None => {}
            LineupEmptyStateSnapshot::PlatformDisabled { platform_name, .. } => {
                children.push(AccessibilityNode::simple(
                    Some(ax_id::PLATFORM_DISABLED),
                    "AXGroup",
                    format!("{platform_name} 已停用"),
                    true,
                    vec![AccessibilityNode::simple(
                        Some(ax_id::ENABLE_PLATFORM_BUTTON),
                        "AXButton",
                        "开启平台接收",
                        true,
                        Vec::new(),
                    )],
                ));
            }
            LineupEmptyStateSnapshot::NoSpeakers {
                can_reset_filters, ..
            } => {
                let mut empty_children = vec![AccessibilityNode::simple(
                    Some(ax_id::CONNECT_BUTTON),
                    "AXButton",
                    "去设置平台…",
                    true,
                    Vec::new(),
                )];
                if *can_reset_filters {
                    empty_children.push(AccessibilityNode::simple(
                        Some(ax_id::RESET_FILTERS_BUTTON),
                        "AXButton",
                        "显示全部说话者",
                        true,
                        Vec::new(),
                    ));
                }
                children.push(AccessibilityNode::simple(
                    Some(ax_id::EMPTY_STATE),
                    "AXGroup",
                    "暂无匹配的说话者",
                    true,
                    empty_children,
                ));
            }
        }

        if let Some(msg) = toast_notice {
            children.push(AccessibilityNode::simple(
                Some(ax_id::NOTICE_TOAST),
                "AXStaticText",
                msg.to_string(),
                true,
                Vec::new(),
            ));
        }

        if let Some(insp) = inspector {
            children.push(AccessibilityNode::simple(
                Some(ax_id::INSPECTOR_DRAWER),
                "AXGroup",
                format!("声音抽屉 · {}", insp.speaker_display_name),
                true,
                vec![insp.projection.ax_root.clone()],
            ));
        }

        AccessibilityNode::simple(Some(ax_id::WINDOW), "AXWindow", "阵容", true, children)
    }

    pub fn visible_speakers_in_order(&self) -> Vec<SpeakerIdentity> {
        self.sections
            .iter()
            .flat_map(|s| s.rows.iter().map(|r| r.card.identity.clone()))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", content = "payload", rename_all = "camelCase")]
pub enum LineupWallAction {
    SelectSidebarScope(LineupSidebarScope),
    ClickSetupNextStep,
    OpenPlatformSettings {
        platform_id: String,
    },
    SetSearchQuery {
        query: String,
    },
    ClearSearchQuery,
    SetLifecycleFilter {
        show_ended: bool,
    },
    ResetAllFilters,
    EnablePlatformFromEmptyState {
        platform_id: String,
    },
    OpenNewGroupDialog,
    UpdateNewGroupDraft {
        draft_name: String,
    },
    CancelNewGroupDialog,
    ConfirmCreateGroup,
    ApplyPresetToCustomGroup {
        group_name: String,
        preset: QuickPresetId,
    },
    SelectSpeakerRow {
        speaker: SpeakerIdentity,
    },
    MoveSpeakerSelectionUp,
    MoveSpeakerSelectionDown,
    ActivateSelectedSpeaker,
    CloseInspector,
    StepInspector(DrawerInteraction),
    ToggleSpeakerMute {
        speaker: SpeakerIdentity,
        muted: bool,
    },
    ToggleSelectedSpeakerMute,
    ToggleSpeakerPin {
        speaker: SpeakerIdentity,
        pinned: bool,
    },
    ToggleSelectedSpeakerPin,
    PreviewSpeakerVoice {
        speaker: SpeakerIdentity,
    },
    StopPreviewVoice,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineupWallActionOutcome {
    pub intents: Vec<UserIntent>,
    pub host_transitions: Vec<HostTransition>,
}

impl UiShellProjection {
    pub fn apply_lineup_wall_action(
        &mut self,
        action: LineupWallAction,
    ) -> LineupWallActionOutcome {
        let mut extras = std::mem::take(&mut self.lineup_extras);
        let outcome = self.apply_lineup_wall_action_with_extras(&mut extras, action);
        self.lineup_extras = extras;
        outcome
    }

    pub fn apply_lineup_wall_action_with_extras(
        &mut self,
        extras: &mut LineupWallExtras,
        action: LineupWallAction,
    ) -> LineupWallActionOutcome {
        let mut outcome = LineupWallActionOutcome::default();

        match action {
            LineupWallAction::SelectSidebarScope(scope) => {
                extras.sidebar_scope = scope;
            }
            LineupWallAction::ClickSetupNextStep => {
                let enabled = self
                    .lineup_preview
                    .as_ref()
                    .map(|f| f.enabled_platforms.clone())
                    .unwrap_or_default();
                let target_pid = SetupProgressCard::resolve(
                    &enabled,
                    &self.settings_state.sources.platform_links,
                )
                .and_then(|c| c.target_platform_id);

                self.active_settings_panel = SettingsPanelId::Sources;
                self.settings_state.sources.selected_detail =
                    target_pid.map(PlatformDetailState::new);
                outcome.intents.extend([
                    UserIntent::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
            }
            LineupWallAction::OpenPlatformSettings { platform_id } => {
                self.active_settings_panel = SettingsPanelId::Sources;
                self.settings_state.sources.selected_detail =
                    Some(PlatformDetailState::new(platform_id));
                outcome.intents.extend([
                    UserIntent::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
            }
            LineupWallAction::SetSearchQuery { query } => {
                self.search_query = query;
            }
            LineupWallAction::ClearSearchQuery => {
                self.search_query.clear();
            }
            LineupWallAction::SetLifecycleFilter { show_ended } => {
                self.show_ended_speakers = show_ended;
            }
            LineupWallAction::ResetAllFilters => {
                self.search_query.clear();
                self.show_ended_speakers = false;
                extras.sidebar_scope = LineupSidebarScope::All;
            }
            LineupWallAction::EnablePlatformFromEmptyState { platform_id } => {
                self.settings_state
                    .sources
                    .platform_links
                    .insert(platform_id.clone(), PlatformLink::HookInstalled);
                if let Some(fixture) = &mut self.lineup_preview {
                    fixture.enabled_platforms.insert(platform_id.clone());
                }
                outcome.intents.push(UserIntent::SetPlatformEnabled {
                    platform_id,
                    enabled: true,
                });
            }
            LineupWallAction::OpenNewGroupDialog => {
                extras.new_group_dialog.is_open = true;
                extras.new_group_dialog.draft_name.clear();
            }
            LineupWallAction::UpdateNewGroupDraft { draft_name } => {
                extras.new_group_dialog.draft_name = draft_name;
            }
            LineupWallAction::CancelNewGroupDialog => {
                extras.new_group_dialog.is_open = false;
                extras.new_group_dialog.draft_name.clear();
            }
            LineupWallAction::ConfirmCreateGroup => {
                let trimmed = extras.new_group_dialog.draft_name.trim().to_string();
                if !trimmed.is_empty() {
                    if !extras.custom_groups.iter().any(|g| g.name == trimmed) {
                        let initial_members = self
                            .voice_drawer
                            .as_ref()
                            .map(|(st, _)| vec![st.speaker.clone()])
                            .unwrap_or_default();
                        extras.custom_groups.push(CustomSpeakerGroup {
                            name: trimmed.clone(),
                            members: initial_members,
                        });
                    }
                    extras.sidebar_scope = LineupSidebarScope::CustomGroup(trimmed);
                    extras.new_group_dialog.is_open = false;
                    extras.new_group_dialog.draft_name.clear();
                }
            }
            LineupWallAction::ApplyPresetToCustomGroup { group_name, preset } => {
                if let Some(group) = extras
                    .custom_groups
                    .iter()
                    .find(|g| g.name == group_name)
                    .cloned()
                {
                    for member in &group.members {
                        outcome.intents.push(UserIntent::ApplyQuickPreset {
                            speaker: member.clone(),
                            preset,
                        });
                    }
                    extras.toast_notice = Some(format!(
                        "已为分组「{}」套用预设「{}」",
                        group_name,
                        preset.title()
                    ));
                }
            }
            LineupWallAction::SelectSpeakerRow { speaker } => {
                self.open_inspector_for_speaker(speaker);
            }
            LineupWallAction::MoveSpeakerSelectionUp => {
                self.move_speaker_selection(extras, -1);
            }
            LineupWallAction::MoveSpeakerSelectionDown => {
                self.move_speaker_selection(extras, 1);
            }
            LineupWallAction::ActivateSelectedSpeaker => {
                if self.voice_drawer.is_none() {
                    let status = PanelStatusInput {
                        reading: false,
                        phase: PlaybackPhase::Idle,
                        playing_voice_label: None,
                        failure_message: None,
                        failure_report_id: None,
                        is_paused: false,
                        pending: 0,
                        quiet: Default::default(),
                        quiet_until_hour: None,
                        now_secs: 0,
                    };
                    let snap = LineupWallSnapshot::from_shell(self, &status, extras);
                    if let Some(first) = snap.visible_speakers_in_order().into_iter().next() {
                        self.open_inspector_for_speaker(first);
                    }
                }
            }
            LineupWallAction::CloseInspector => {
                self.voice_drawer = None;
            }
            LineupWallAction::StepInspector(drawer_action) => {
                if let Some((drawer_state, drawer_ctx)) = &mut self.voice_drawer {
                    let speaker_id = drawer_state.speaker.clone();
                    match &drawer_action {
                        DrawerInteraction::PickCustomVoice { voice_id } => {
                            drawer_ctx.voice_source = VoiceSource::Own;
                            drawer_ctx.voice_display_name = voice_id.clone();
                            drawer_ctx.overridden_fields.insert(OverriddenField::Voice);
                            if let Some(fixture) = &mut self.lineup_preview {
                                if let Some(cand) = fixture
                                    .candidates
                                    .iter_mut()
                                    .find(|c| c.identity == speaker_id)
                                {
                                    cand.voice_source = VoiceSource::Own;
                                    cand.voice_display_name = voice_id.clone();
                                }
                            }
                        }
                        DrawerInteraction::RestoreDefaultVoice => {
                            let plat_spk =
                                SpeakerIdentity::platform_speaker(speaker_id.source.clone());
                            drawer_ctx.voice_source = VoiceSource::Speaker(plat_spk.clone());
                            drawer_ctx.overridden_fields.remove(&OverriddenField::Voice);
                            if let Some(fixture) = &mut self.lineup_preview {
                                if let Some(cand) = fixture
                                    .candidates
                                    .iter_mut()
                                    .find(|c| c.identity == speaker_id)
                                {
                                    cand.voice_source = VoiceSource::Speaker(plat_spk);
                                }
                            }
                        }
                        DrawerInteraction::SelectQuickPreset(_) => {
                            drawer_ctx.voice_source = VoiceSource::Own;
                            drawer_ctx.overridden_fields.insert(OverriddenField::Voice);
                        }
                        DrawerInteraction::SetRateMilli(_)
                        | DrawerInteraction::SetVolumeMilli(_) => {
                            drawer_ctx
                                .overridden_fields
                                .insert(OverriddenField::Delivery);
                        }
                        _ => {}
                    }
                    let intents = LineupVoiceDrawer::step(drawer_state, drawer_action);
                    outcome.intents.extend(intents);
                }
            }
            LineupWallAction::ToggleSpeakerMute { speaker, muted } => {
                // Invariant: toggling row mute must never select the row or open/close `voice_drawer`.
                self.apply_speaker_mute_mutation(&speaker, muted);
                outcome
                    .intents
                    .push(UserIntent::SetSpeakerMuted { speaker, muted });
            }
            LineupWallAction::ToggleSelectedSpeakerMute => {
                if let Some((drawer_state, _)) = &self.voice_drawer {
                    let speaker = drawer_state.speaker.clone();
                    let currently_muted = self
                        .lineup_preview
                        .as_ref()
                        .and_then(|f| f.candidates.iter().find(|c| c.identity == speaker))
                        .map(|c| c.is_muted)
                        .unwrap_or(false);
                    let muted = !currently_muted;
                    self.apply_speaker_mute_mutation(&speaker, muted);
                    outcome
                        .intents
                        .push(UserIntent::SetSpeakerMuted { speaker, muted });
                }
            }
            LineupWallAction::ToggleSpeakerPin { speaker, pinned } => {
                if let Some(fixture) = &mut self.lineup_preview {
                    if let Some(cand) = fixture
                        .candidates
                        .iter_mut()
                        .find(|c| c.identity == speaker)
                    {
                        cand.is_pinned = pinned;
                    }
                }
                outcome
                    .intents
                    .push(UserIntent::PinSpeaker { speaker, pinned });
            }
            LineupWallAction::ToggleSelectedSpeakerPin => {
                if let Some((drawer_state, _)) = &self.voice_drawer {
                    let speaker = drawer_state.speaker.clone();
                    let currently_pinned = self
                        .lineup_preview
                        .as_ref()
                        .and_then(|f| f.candidates.iter().find(|c| c.identity == speaker))
                        .map(|c| c.is_pinned)
                        .unwrap_or(false);
                    let pinned = !currently_pinned;
                    if let Some(fixture) = &mut self.lineup_preview {
                        if let Some(cand) = fixture
                            .candidates
                            .iter_mut()
                            .find(|c| c.identity == speaker)
                        {
                            cand.is_pinned = pinned;
                        }
                    }
                    outcome
                        .intents
                        .push(UserIntent::PinSpeaker { speaker, pinned });
                }
            }
            LineupWallAction::PreviewSpeakerVoice { speaker } => {
                if extras.previewing_speaker.as_ref() == Some(&speaker) {
                    extras.previewing_speaker = None;
                    outcome.intents.push(UserIntent::SkipPlayback);
                    outcome.host_transitions.push(HostTransition::TriggerShortcut {
                        shortcut: ShellShortcut::PlaybackSkip,
                    });
                } else {
                    extras.previewing_speaker = Some(speaker);
                    outcome.intents.push(UserIntent::PreviewAnnouncementSample);
                }
            }
            LineupWallAction::StopPreviewVoice => {
                extras.previewing_speaker = None;
                outcome.intents.push(UserIntent::SkipPlayback);
                outcome.host_transitions.push(HostTransition::TriggerShortcut {
                    shortcut: ShellShortcut::PlaybackSkip,
                });
            }
        }

        self.pending_intents.extend(outcome.intents.clone());
        outcome
    }

    fn open_inspector_for_speaker(&mut self, speaker: SpeakerIdentity) {
        let platform_name = canonical_platforms()
            .into_iter()
            .find(|p| p.id == speaker.source)
            .map(|p| p.name)
            .unwrap_or_else(|| speaker.source.clone());

        let candidate = self
            .lineup_preview
            .as_ref()
            .and_then(|f| f.candidates.iter().find(|c| c.identity == speaker));

        let ctx = VoiceDrawerContext {
            platform_name,
            voice_display_name: candidate
                .map(|c| c.voice_display_name.clone())
                .unwrap_or_else(|| "晓晓".to_string()),
            voice_source: candidate
                .map(|c| c.voice_source.clone())
                .unwrap_or_else(|| {
                    VoiceSource::Speaker(SpeakerIdentity::platform_speaker(speaker.source.clone()))
                }),
            followed_speaker_display_name: candidate
                .and_then(|c| c.followed_speaker_display_name.clone()),
            overridden_fields: Default::default(),
            language_incompatible: false,
        };
        self.voice_drawer = Some((LineupVoiceDrawerState::new(speaker), ctx));
    }

    fn move_speaker_selection(&mut self, extras: &LineupWallExtras, delta: isize) {
        let status = PanelStatusInput {
            reading: false,
            phase: PlaybackPhase::Idle,
            playing_voice_label: None,
            failure_message: None,
            failure_report_id: None,
            is_paused: false,
            pending: 0,
            quiet: Default::default(),
            quiet_until_hour: None,
            now_secs: 0,
        };
        let snap = LineupWallSnapshot::from_shell(self, &status, extras);
        let speakers = snap.visible_speakers_in_order();
        if speakers.is_empty() {
            return;
        }
        let current_idx = self
            .voice_drawer
            .as_ref()
            .and_then(|(st, _)| speakers.iter().position(|s| s == &st.speaker));
        let next_idx = match current_idx {
            Some(idx) => {
                if delta < 0 {
                    idx.saturating_sub(delta.unsigned_abs())
                } else {
                    (idx + delta as usize).min(speakers.len() - 1)
                }
            }
            None => 0,
        };
        self.open_inspector_for_speaker(speakers[next_idx].clone());
    }

    fn apply_speaker_mute_mutation(&mut self, speaker: &SpeakerIdentity, muted: bool) {
        let mut display_name = speaker.session_id.clone();
        if let Some(fixture) = &mut self.lineup_preview {
            if let Some(cand) = fixture
                .candidates
                .iter_mut()
                .find(|c| &c.identity == speaker)
            {
                cand.is_muted = muted;
                display_name = cand.display_name.clone();
            }
        }
        if muted {
            if !self
                .settings_state
                .general
                .muted_projects
                .iter()
                .any(|e| &e.identity == speaker)
            {
                self.settings_state
                    .general
                    .muted_projects
                    .push(MutedSpeakerEntry {
                        identity: speaker.clone(),
                        display_name,
                    });
            }
        } else {
            self.settings_state
                .general
                .muted_projects
                .retain(|e| &e.identity != speaker);
        }
    }
}

#[cfg(test)]
mod unit1_tests {
    use super::*;
    use crate::LineupPreviewFixture;
    use sonori_contract::{GenerationId, QuietMode};

    fn idle_status_input() -> PanelStatusInput {
        PanelStatusInput {
            reading: false,
            phase: PlaybackPhase::Idle,
            playing_voice_label: None,
            failure_message: None,
            failure_report_id: None,
            is_paused: false,
            pending: 0,
            quiet: QuietMode::Off,
            quiet_until_hour: None,
            now_secs: 1_700_000_000,
        }
    }

    fn seeded_shell() -> UiShellProjection {
        let mut shell = UiShellProjection::default();
        let mut fixture = LineupPreviewFixture::seed();
        fixture.candidates.push(LineupSpeakerCandidate {
            identity: SpeakerIdentity {
                source: "claude-code".to_string(),
                session_id: "sess-ended-1".to_string(),
            },
            display_name: "旧重构会话".to_string(),
            voice_display_name: "云希".to_string(),
            voice_source: VoiceSource::Own,
            followed_speaker_display_name: None,
            is_pinned: false,
            is_active_session: false,
            is_merged_into_project_or_platform: false,
            is_muted: false,
            is_manual: false,
            is_speaking: false,
            is_paused: false,
            opening_prefix: None,
        });
        shell.lineup_preview = Some(fixture);
        shell
    }

    #[test]
    fn three_pane_geometry_and_setup_progress_card_match_original_spec() {
        assert_eq!(
            (
                LineupWallSnapshot::WINDOW_WIDTH_PT,
                LineupWallSnapshot::WINDOW_HEIGHT_PT
            ),
            (1180.0, 740.0)
        );
        assert_eq!(
            (
                LineupWallSnapshot::SIDEBAR_MIN_PT,
                LineupWallSnapshot::SIDEBAR_IDEAL_PT,
                LineupWallSnapshot::SIDEBAR_MAX_PT
            ),
            (260.0, 280.0, 300.0)
        );
        assert_eq!(LineupWallSnapshot::CONTENT_MIN_PT, 360.0);
        assert_eq!(
            (
                LineupWallSnapshot::INSPECTOR_MIN_PT,
                LineupWallSnapshot::INSPECTOR_IDEAL_PT,
                LineupWallSnapshot::INSPECTOR_MAX_PT
            ),
            (320.0, 380.0, 440.0)
        );

        let mut shell = seeded_shell();
        let status = idle_status_input();
        let snap = LineupWallSnapshot::project_from_shell(&shell, &status);

        let setup = snap
            .setup_progress
            .as_ref()
            .expect("setup progress visible when 1/9 connected");
        assert_eq!(setup.linked_count, 1);
        assert_eq!(setup.total_count, 9);
        assert_eq!(setup.headline, "已接入 1/9 个平台");
        assert_eq!(setup.percent_mono, "11%");
        assert_eq!(setup.progress_ax_label, "平台接入进度");
        assert_eq!(setup.progress_ax_value, "已接入 1 个，共 9 个");
        assert!(!setup.next_step_focusable);
        assert_eq!(setup.target_platform_id.as_deref(), Some("cindy"));

        for p in canonical_platforms() {
            shell
                .settings_state
                .sources
                .platform_links
                .insert(p.id, PlatformLink::HookReceived { count: 2 });
        }
        let all_linked_snap = LineupWallSnapshot::project_from_shell(&shell, &status);
        assert!(all_linked_snap.setup_progress.is_none());
    }

    #[test]
    fn independent_row_mute_switch_does_not_open_or_alter_inspector() {
        let mut shell = seeded_shell();
        let status = idle_status_input();
        assert!(shell.voice_drawer.is_none());

        let target = SpeakerIdentity {
            source: "claude-code".to_string(),
            session_id: "project:/fixture/sonori".to_string(),
        };
        let outcome = shell.apply_lineup_wall_action(LineupWallAction::ToggleSpeakerMute {
            speaker: target.clone(),
            muted: true,
        });
        assert_eq!(
            outcome.intents,
            vec![UserIntent::SetSpeakerMuted {
                speaker: target.clone(),
                muted: true,
            }]
        );
        assert!(
            shell.voice_drawer.is_none(),
            "toggling mute switch must never open the inspector"
        );

        let snap = LineupWallSnapshot::project_from_shell(&shell, &status);
        assert!(snap.inspector.is_none());
        let muted_row = snap
            .sections
            .iter()
            .flat_map(|s| s.rows.iter())
            .find(|r| r.card.identity == target)
            .expect("target row present");
        assert!(muted_row.is_muted);
        assert_eq!(muted_row.row_opacity(), 0.60);

        let other_speaker = SpeakerIdentity::platform_speaker("codex");
        shell.apply_lineup_wall_action(LineupWallAction::SelectSpeakerRow {
            speaker: other_speaker.clone(),
        });
        assert_eq!(
            shell.voice_drawer.as_ref().map(|(st, _)| &st.speaker),
            Some(&other_speaker)
        );

        let outcome_unmute = shell.apply_lineup_wall_action(LineupWallAction::ToggleSpeakerMute {
            speaker: target.clone(),
            muted: false,
        });
        assert_eq!(
            outcome_unmute.intents,
            vec![UserIntent::SetSpeakerMuted {
                speaker: target,
                muted: false,
            }]
        );
        assert_eq!(
            shell.voice_drawer.as_ref().map(|(st, _)| &st.speaker),
            Some(&other_speaker),
            "toggling mute on another row must keep the inspector on the previously selected speaker"
        );
    }

    #[test]
    fn lifecycle_bar_counts_and_queue_status_reflect_active_and_ended_candidates() {
        let shell = seeded_shell();
        let mut status = idle_status_input();
        status.reading = true;
        status.phase = PlaybackPhase::Speaking {
            report_id: "rep-1".to_string(),
            generation: GenerationId(1),
        };
        status.playing_voice_label = Some("云希".to_string());
        status.pending = 3;

        let snap = LineupWallSnapshot::project_from_shell(&shell, &status);
        assert_eq!(snap.lifecycle_bar.filter_tabs[0].label, "使用中 (12)");
        assert_eq!(snap.lifecycle_bar.filter_tabs[1].label, "不活跃 (1)");
        assert_eq!(
            snap.lifecycle_bar
                .playback_status
                .as_ref()
                .map(|p| p.label.as_str()),
            Some("正在朗读 · 云希")
        );
        assert_eq!(
            snap.lifecycle_bar
                .queue_status
                .as_ref()
                .map(|q| q.label.as_str()),
            Some("队列 3")
        );
    }
}
