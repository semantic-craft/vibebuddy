use crate::brand::{BrandMark, BrandTile};
use crate::menu_panel::{IndicatorMotion, IndicatorTint, PhaseDot, PlaybackIndicator};
use crate::theme::{AppearanceMode, Font, Opacity, Radius, Size, Space, Surface, Theme};
use crate::{
    AccessibilityNode, ComboField, DrawerInteraction, GpuiComponentBinding, LineupCard,
    LineupSpeakerCandidate, LineupVoiceDrawer, LineupVoiceDrawerProjection,
    LineupVoiceDrawerState, LineupWall, MutedSpeakerEntry, PanelStatusInput, PlatformDetailState,
    SpeakerStanding, UiShellProjection, VoiceDrawerContext,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::list::{List, ListDelegate, ListEvent, ListItem, ListState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::separator::Separator;
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenu, SidebarMenuItem,
};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Disableable as _, Icon as KitIcon, IndexPath, Sizable as _,
};
use gpui_kit::{
    actions, div, prelude::FluentBuilder as _, px, rgb, AnyWindowHandle, App, AppContext as _,
    Bounds, Context, Entity, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement,
    KeyBinding, MouseButton, ParentElement, Pixels, Point, Render, RenderOnce, SharedString,
    Styled, Subscription, TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions,
};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, AxIdentifier, HostTransition, OverriddenField, PlatformLink,
    PlaybackPhase, QuickPresetId, SettingsPanelId, ShellShortcut, ShellWindowId, SpeakerIdentity,
    UserIntent, VoiceSource,
};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

actions!(
    sonori_lineup_wall,
    [
        MoveSpeakerUp,
        MoveSpeakerDown,
        ActivateSelectedSpeakerKey,
        ToggleSelectedSpeakerMuteKey,
        ToggleSelectedSpeakerPinKey,
        DismissLineupInspector,
        FocusLineupSearch,
        OpenSettingsFromLineup,
        CloseLineupWindow,
    ]
);

pub fn bind_lineup_wall_keys(cx: &mut App) {
    let ctx = Some(LineupWallView::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", MoveSpeakerUp, ctx),
        KeyBinding::new("down", MoveSpeakerDown, ctx),
        KeyBinding::new("enter", ActivateSelectedSpeakerKey, ctx),
        KeyBinding::new("space", ToggleSelectedSpeakerMuteKey, ctx),
        KeyBinding::new("p", ToggleSelectedSpeakerPinKey, ctx),
        KeyBinding::new("escape", DismissLineupInspector, ctx),
        KeyBinding::new("cmd-f", FocusLineupSearch, ctx),
        KeyBinding::new("cmd-,", OpenSettingsFromLineup, ctx),
        KeyBinding::new("cmd-w", CloseLineupWindow, ctx),
    ]);
}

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

    pub const fn svg_markup(self) -> &'static str {
        match self {
            Self::Bell => {
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2a4 4 0 0 0-4 4v2.5L2.5 11h11L12 8.5V6a4 4 0 0 0-4-4Z"/><path d="M6.5 13a1.5 1.5 0 0 0 3 0"/></svg>"#
            }
            Self::Star => {
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><polygon points="8 2 9.8 5.7 14 6.3 11 9.2 11.7 13.4 8 11.4 4.3 13.4 5 9.2 2 6.3 6.2 5.7 8 2"/></svg>"#
            }
            Self::TextBubble => {
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3h10a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H6l-3 3V4a1 1 0 0 1 1-1Z"/></svg>"#
            }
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

pub type LineupActionCallback = Rc<dyn Fn(LineupWallAction, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, IntoElement)]
pub struct StatusDot {
    pub is_connected: bool,
    pub is_warning: bool,
    pub size_pt: f32,
}

impl StatusDot {
    pub const fn connected() -> Self {
        Self {
            is_connected: true,
            is_warning: false,
            size_pt: Size::STATUS_DOT,
        }
    }

    pub const fn disconnected() -> Self {
        Self {
            is_connected: false,
            is_warning: false,
            size_pt: Size::STATUS_DOT,
        }
    }

    pub const fn warning() -> Self {
        Self {
            is_connected: false,
            is_warning: true,
            size_pt: Size::STATUS_DOT,
        }
    }

    pub const fn from_bool(is_connected: bool) -> Self {
        if is_connected {
            Self::connected()
        } else {
            Self::disconnected()
        }
    }

    pub const fn size(mut self, size_pt: f32) -> Self {
        self.size_pt = size_pt;
        self
    }

    pub fn resolve_color(&self, mode: AppearanceMode) -> Hsla {
        if self.is_warning {
            Surface::caution(mode)
        } else if self.is_connected {
            rgb(if mode.is_dark() { 0x4E9E68 } else { 0x2F7D4A }).into()
        } else {
            rgb(if mode.is_dark() { 0x6D6860 } else { 0x9C958B }).into()
        }
    }
}

impl RenderOnce for StatusDot {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        let color = self.resolve_color(mode);
        div()
            .flex_shrink_0()
            .size(px(self.size_pt))
            .rounded(px(999.0))
            .bg(color)
    }
}

fn isolated_row_control(child: impl IntoElement) -> impl IntoElement {
    div()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(child)
}

pub fn render_speaker_list_item(
    row: &LineupRowModel,
    ix: IndexPath,
    reduce_motion: bool,
    elapsed_secs: f32,
    on_action: Option<LineupActionCallback>,
    cx: &App,
) -> ListItem {
    let mark = BrandMark::platform(&row.card.identity.source);
    let speaker_for_row = row.card.identity.clone();
    let speaker_for_preview = row.card.identity.clone();
    let speaker_for_mute = row.card.identity.clone();
    let is_previewing = row.is_previewing_this_row;
    let is_muted = row.is_muted;
    let cb_row = on_action.clone();
    let cb_preview = on_action.clone();
    let cb_mute = on_action;

    let item_id = ix.section * 10_000 + ix.row;

    ListItem::new(("sonori.lineup.item", item_id))
        .selected(row.is_selected_in_inspector)
        .py(px(0.0))
        .px(Space::sm())
        .on_click(move |_, window, cx| {
            if let Some(cb) = &cb_row {
                cb(
                    LineupWallAction::SelectSpeakerRow {
                        speaker: speaker_for_row.clone(),
                    },
                    window,
                    cx,
                );
            }
        })
        .child(
            h_flex()
                .id(SharedString::from(row.row_ax_id.clone()))
                .w_full()
                .min_h(px(Size::ROW))
                .py(px(4.0))
                .items_center()
                .justify_between()
                .gap(Space::sm())
                .opacity(row.row_opacity())
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(Space::sm())
                        .child(BrandTile::inline(mark))
                        .when(row.is_speaking, |d| {
                            d.child(
                                PhaseDot::new(PlaybackIndicator {
                                    motion: IndicatorMotion::Dots,
                                    tint: IndicatorTint::Active,
                                })
                                .reduce_motion(reduce_motion)
                                .at_time(elapsed_secs),
                            )
                        })
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(1.0))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(Space::xs())
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(Font::BODY.size())
                                                .font_weight(Font::ROW_TITLE.weight)
                                                .text_color(cx.theme().foreground)
                                                .child(row.formatted_title.clone()),
                                        )
                                        .when(row.is_new, |hdr| {
                                            hdr.child(
                                                div()
                                                    .id(SharedString::from(
                                                        row.new_badge_ax_id.clone(),
                                                    ))
                                                    .px(px(5.0))
                                                    .py(px(1.0))
                                                    .rounded(px(999.0))
                                                    .bg(cx.theme().accent.opacity(0.16))
                                                    .text_size(Font::META.size())
                                                    .font_weight(Font::ROW_TITLE.weight)
                                                    .text_color(cx.theme().accent)
                                                    .child("新"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(row.subtitle_ax_id.clone()))
                                        .truncate()
                                        .text_size(Font::META.size())
                                        .text_color(cx.theme().muted_foreground)
                                        .child(row.subtitle.clone()),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(Space::sm())
                        .child(
                            div()
                                .id(SharedString::from(row.standing_ax_id.clone()))
                                .child(
                                    Tag::secondary()
                                        .outline()
                                        .small()
                                        .child(row.card.inheritance.chip.clone()),
                                ),
                        )
                        .when_some(row.rule_icon, |d, icon| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(16.0))
                                    .child(
                                        KitIcon::default()
                                            .data(icon.svg_markup().as_bytes())
                                            .size(px(12.0))
                                            .text_color(cx.theme().muted_foreground),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .id(SharedString::from(row.time_ax_id.clone()))
                                .w(px(Size::LINEUP_TIME_COLUMN))
                                .text_right()
                                .text_size(Font::META.size())
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_color(cx.theme().muted_foreground)
                                .child(row.relative_time_label.clone()),
                        )
                        .child(isolated_row_control(
                            Button::new(SharedString::from(row.preview_ax_id.clone()))
                                .ghost()
                                .xsmall()
                                .label(if is_previewing { "停止" } else { "试听" })
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_preview {
                                        let action = if is_previewing {
                                            LineupWallAction::StopPreviewVoice
                                        } else {
                                            LineupWallAction::PreviewSpeakerVoice {
                                                speaker: speaker_for_preview.clone(),
                                            }
                                        };
                                        cb(action, window, cx);
                                    }
                                }),
                        ))
                        .child(isolated_row_control(
                            Switch::new(SharedString::from(row.mute_switch_ax_id.clone()))
                                .small()
                                .checked(is_muted)
                                .accessibility_label(format!(
                                    "静音 {}",
                                    row.card.display_name
                                ))
                                .on_click(move |&checked, window, cx| {
                                    if let Some(cb) = &cb_mute {
                                        cb(
                                            LineupWallAction::ToggleSpeakerMute {
                                                speaker: speaker_for_mute.clone(),
                                                muted: checked,
                                            },
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                        )),
                ),
        )
}

pub struct LineupListDelegate {
    sections: Vec<LineupSectionModel>,
    selected_index: Option<IndexPath>,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
    on_action: Option<LineupActionCallback>,
}

impl LineupListDelegate {
    pub fn new(
        sections: Vec<LineupSectionModel>,
        on_action: Option<LineupActionCallback>,
    ) -> Self {
        let selected_index = Self::find_selected_index(&sections);
        Self {
            sections,
            selected_index,
            reduce_motion: false,
            elapsed_secs: 0.0,
            on_action,
        }
    }

    fn find_selected_index(sections: &[LineupSectionModel]) -> Option<IndexPath> {
        for (s_idx, sec) in sections.iter().enumerate() {
            for (r_idx, row) in sec.rows.iter().enumerate() {
                if row.is_selected_in_inspector {
                    return Some(IndexPath::new(r_idx).section(s_idx));
                }
            }
        }
        None
    }

    pub fn update_sections(&mut self, sections: Vec<LineupSectionModel>) {
        self.selected_index = Self::find_selected_index(&sections);
        self.sections = sections;
    }

    pub fn set_action_callback(&mut self, on_action: Option<LineupActionCallback>) {
        self.on_action = on_action;
    }

    pub fn sections(&self) -> &[LineupSectionModel] {
        &self.sections
    }

    pub fn selected_index(&self) -> Option<IndexPath> {
        self.selected_index
    }

    pub fn row_at(&self, ix: IndexPath) -> Option<&LineupRowModel> {
        self.sections
            .get(ix.section)
            .and_then(|s| s.rows.get(ix.row))
    }
}

impl ListDelegate for LineupListDelegate {
    type Item = ListItem;

    fn sections_count(&self, _cx: &App) -> usize {
        self.sections.len()
    }

    fn items_count(&self, section: usize, _cx: &App) -> usize {
        self.sections.get(section).map_or(0, |s| s.rows.len())
    }

    fn render_section_header(
        &mut self,
        section: usize,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        let sec = self.sections.get(section)?;
        let mark = BrandMark::platform(&sec.platform_id);
        Some(
            h_flex()
                .id(SharedString::from(sec.header_ax_id.clone()))
                .w_full()
                .px(Space::md())
                .py(Space::xs())
                .items_center()
                .justify_between()
                .bg(cx.theme().background)
                .child(
                    h_flex()
                        .items_center()
                        .gap(Space::xs())
                        .child(BrandTile::inline(mark))
                        .child(
                            div()
                                .text_size(Font::HEADLINE.size())
                                .font_weight(Font::HEADLINE.weight)
                                .text_color(cx.theme().foreground)
                                .child(sec.platform_name.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(Font::META.size())
                        .text_color(cx.theme().muted_foreground)
                        .child(sec.summary_text.clone()),
                ),
        )
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let row = self.sections.get(ix.section)?.rows.get(ix.row)?;
        Some(render_speaker_list_item(
            row,
            ix,
            self.reduce_motion,
            self.elapsed_secs,
            self.on_action.clone(),
            cx,
        ))
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        self.selected_index = ix;
        if let Some(path) = ix {
            if let Some(row) = self.row_at(path) {
                let speaker = row.card.identity.clone();
                if let Some(cb) = &self.on_action {
                    let cb = cb.clone();
                    cb(LineupWallAction::SelectSpeakerRow { speaker }, window, cx);
                }
            }
        }
        cx.notify();
    }
}

#[derive(IntoElement)]
pub struct LineupWallElement {
    pub snapshot: LineupWallSnapshot,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
    search_input: Option<Entity<InputState>>,
    new_group_input: Option<Entity<InputState>>,
    list_state: Option<Entity<ListState<LineupListDelegate>>>,
    on_action: Option<LineupActionCallback>,
}

impl LineupWallElement {
    pub fn new(snapshot: LineupWallSnapshot) -> Self {
        Self {
            snapshot,
            reduce_motion: false,
            elapsed_secs: 0.0,
            search_input: None,
            new_group_input: None,
            list_state: None,
            on_action: None,
        }
    }

    pub const fn reduce_motion(mut self, reduce: bool) -> Self {
        self.reduce_motion = reduce;
        self
    }

    pub const fn at_time(mut self, elapsed_secs: f32) -> Self {
        self.elapsed_secs = elapsed_secs;
        self
    }

    pub fn with_search_input(mut self, input: Option<Entity<InputState>>) -> Self {
        self.search_input = input;
        self
    }

    pub fn with_new_group_input(mut self, input: Option<Entity<InputState>>) -> Self {
        self.new_group_input = input;
        self
    }

    pub fn with_list_state(
        mut self,
        list_state: Option<Entity<ListState<LineupListDelegate>>>,
    ) -> Self {
        self.list_state = list_state;
        self
    }

    pub fn with_action_callback(mut self, callback: Option<LineupActionCallback>) -> Self {
        self.on_action = callback;
        self
    }

    fn render_sidebar_header(
        setup_progress: Option<&SetupProgressCard>,
        sidebar_all: &SidebarAllRow,
        on_action: Option<LineupActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let cb_setup = on_action.clone();
        let cb_all = on_action;
        let all_selected = sidebar_all.is_selected;
        let all_title = sidebar_all.title.clone();
        let all_subtitle = sidebar_all.subtitle.clone();
        let all_count = sidebar_all.speaker_count;

        v_flex()
            .w_full()
            .gap(Space::sm())
            .p(Space::sm())
            .when_some(setup_progress.cloned(), |col, card| {
                let fill_ratio = (card.progress_permille as f32 / 1000.0).clamp(0.0, 1.0);
                col.child(
                    v_flex()
                        .id(ax_id::SETUP_CARD)
                        .w_full()
                        .p(Space::sm())
                        .gap(Space::xs())
                        .rounded(Radius::base())
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(Font::META.size())
                                        .font_weight(Font::HEADLINE.weight)
                                        .text_color(cx.theme().foreground)
                                        .child(card.headline),
                                )
                                .child(
                                    div()
                                        .text_size(Font::META.size())
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_color(cx.theme().muted_foreground)
                                        .child(card.percent_mono),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.0))
                                .rounded(px(999.0))
                                .bg(cx.theme().border)
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui_kit::relative(fill_ratio))
                                        .rounded(px(999.0))
                                        .bg(cx.theme().accent),
                                ),
                        )
                        .child(
                            div()
                                .id(ax_id::SETUP_NEXT)
                                .cursor_pointer()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().accent)
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    if let Some(cb) = &cb_setup {
                                        cb(LineupWallAction::ClickSetupNextStep, window, cx);
                                    }
                                })
                                .child(card.next_step_title),
                        ),
                )
            })
            .child(
                h_flex()
                    .id(ax_id::SIDEBAR_ALL)
                    .w_full()
                    .px(Space::sm())
                    .py(Space::xs())
                    .rounded(Radius::sm())
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .when(all_selected, |d| {
                        d.bg(cx.theme().accent.opacity(Opacity::SELECTED))
                    })
                    .hover(|s| s.bg(rgb(0x888888).opacity(Opacity::HOVER)))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(cb) = &cb_all {
                            cb(
                                LineupWallAction::SelectSidebarScope(LineupSidebarScope::All),
                                window,
                                cx,
                            );
                        }
                    })
                    .child(
                        v_flex()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(Font::HEADLINE.size())
                                    .font_weight(Font::HEADLINE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(all_title),
                            )
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(all_subtitle),
                            ),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(999.0))
                            .bg(cx.theme().secondary)
                            .text_size(Font::META.size())
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child(all_count.to_string()),
                    ),
            )
    }

    fn render_sidebar(
        snapshot: &LineupWallSnapshot,
        on_action: Option<LineupActionCallback>,
        cx: &App,
    ) -> Sidebar<SidebarGroup<SidebarMenu>> {
        let header = Self::render_sidebar_header(
            snapshot.setup_progress.as_ref(),
            &snapshot.sidebar_all,
            on_action.clone(),
            cx,
        );

        let mut platform_menu = SidebarMenu::new();
        for p in &snapshot.sidebar_platforms {
            let mark = BrandMark::platform(&p.platform_id);
            let pid_select = p.platform_id.clone();
            let pid_settings = p.platform_id.clone();
            let settings_ax_id = p.settings_ax_id.clone();
            let status_copy = p.status_copy.clone();
            let is_connected = p.is_connected;
            let speaker_count = p.speaker_count;
            let cb_select = on_action.clone();
            let cb_settings = on_action.clone();

            let item = SidebarMenuItem::new(p.platform_name.clone())
                .active(p.is_selected)
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &cb_select {
                        cb(
                            LineupWallAction::SelectSidebarScope(LineupSidebarScope::Platform(
                                pid_select.clone(),
                            )),
                            window,
                            cx,
                        );
                    }
                })
                .suffix(move |_, cx| {
                    let cb_settings_inner = cb_settings.clone();
                    let pid_for_btn = pid_settings.clone();
                    h_flex()
                        .items_center()
                        .gap(Space::xs())
                        .child(BrandTile::sidebar(mark))
                        .child(StatusDot::from_bool(is_connected))
                        .child(
                            div()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().muted_foreground)
                                .child(status_copy.clone()),
                        )
                        .child(
                            div()
                                .text_size(Font::META.size())
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_color(cx.theme().muted_foreground)
                                .child(speaker_count.to_string()),
                        )
                        .child(
                            div()
                                .id(SharedString::from(settings_ax_id.clone()))
                                .px(px(4.0))
                                .py(px(2.0))
                                .rounded(Radius::sm())
                                .text_size(Font::META.size())
                                .text_color(cx.theme().muted_foreground)
                                .hover(|s| s.bg(rgb(0x888888).opacity(Opacity::HOVER)))
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    if let Some(cb) = &cb_settings_inner {
                                        cb(
                                            LineupWallAction::OpenPlatformSettings {
                                                platform_id: pid_for_btn.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }
                                })
                                .child("ⓘ"),
                        )
                });
            platform_menu = platform_menu.child(item);
        }

        let sidebar = Sidebar::new("sonori.lineup.sidebar")
            .collapsible(SidebarCollapsible::None)
            .w(px(Size::LINEUP_SIDEBAR_IDEAL))
            .header(header)
            .child(SidebarGroup::new("平台").child(platform_menu));

        if snapshot.sidebar_custom_groups.is_empty() {
            sidebar
        } else {
            let mut group_menu = SidebarMenu::new();
            for grp in &snapshot.sidebar_custom_groups {
                let gname_select = grp.name.clone();
                let gname_preset = grp.name.clone();
                let presets_ax_id = grp.presets_ax_id.clone();
                let count = grp.speaker_count;
                let cb_select = on_action.clone();
                let cb_preset = on_action.clone();

                let item = SidebarMenuItem::new(grp.name.clone())
                    .active(grp.is_selected)
                    .on_click(move |_, window, cx| {
                        if let Some(cb) = &cb_select {
                            cb(
                                LineupWallAction::SelectSidebarScope(
                                    LineupSidebarScope::CustomGroup(gname_select.clone()),
                                ),
                                window,
                                cx,
                            );
                        }
                    })
                    .suffix(move |_, cx| {
                        let cb_preset_inner = cb_preset.clone();
                        let gname_for_btn = gname_preset.clone();
                        h_flex()
                            .items_center()
                            .gap(Space::xs())
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(count.to_string()),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(presets_ax_id.clone()))
                                    .px(px(4.0))
                                    .py(px(1.0))
                                    .rounded(Radius::sm())
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().accent)
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        cx.stop_propagation();
                                        if let Some(cb) = &cb_preset_inner {
                                            cb(
                                                LineupWallAction::ApplyPresetToCustomGroup {
                                                    group_name: gname_for_btn.clone(),
                                                    preset: QuickPresetId::Serious,
                                                },
                                                window,
                                                cx,
                                            );
                                        }
                                    })
                                    .child("预设"),
                            )
                    });
                group_menu = group_menu.child(item);
            }
            sidebar.child(SidebarGroup::new("我的分组").child(group_menu))
        }
    }

    fn render_toolbar(
        snapshot: &LineupWallSnapshot,
        search_input: Option<Entity<InputState>>,
        new_group_input: Option<Entity<InputState>>,
        on_action: Option<LineupActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let cb_new_group = on_action.clone();
        let cb_presets = on_action.clone();
        let cb_cancel_grp = on_action.clone();
        let cb_confirm_grp = on_action;

        let selected_custom_group = match &snapshot.sidebar_scope {
            LineupSidebarScope::CustomGroup(name) => Some(name.clone()),
            _ => None,
        };

        v_flex()
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .w_full()
                    .min_h(px(44.0))
                    .px(Space::lg())
                    .py(Space::xs())
                    .items_center()
                    .justify_between()
                    .gap(Space::md())
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .text_size(Font::TITLE.size())
                                    .font_weight(Font::TITLE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(snapshot.toolbar.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(snapshot.toolbar.subtitle.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::sm())
                            .child(
                                div()
                                    .id(ax_id::SEARCH_FIELD)
                                    .w(px(Size::TOOLBAR_SEARCH_WIDTH))
                                    .map(|d| match search_input {
                                        Some(input_entity) => d.child(
                                            Input::new(&input_entity)
                                                .small()
                                                .cleanable(true)
                                                .accessibility_id(ax_id::SEARCH_FIELD)
                                                .aria_label(
                                                    snapshot.toolbar.search_placeholder.clone(),
                                                ),
                                        ),
                                        None => d.child(
                                            h_flex()
                                                .w_full()
                                                .h(px(28.0))
                                                .px(Space::sm())
                                                .rounded(Radius::sm())
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(cx.theme().secondary)
                                                .items_center()
                                                .text_size(Font::META.size())
                                                .text_color(
                                                    if snapshot.toolbar.search_query.is_empty() {
                                                        cx.theme().muted_foreground
                                                    } else {
                                                        cx.theme().foreground
                                                    },
                                                )
                                                .child(
                                                    if snapshot.toolbar.search_query.is_empty() {
                                                        snapshot.toolbar.search_placeholder.clone()
                                                    } else {
                                                        snapshot.toolbar.search_query.clone()
                                                    },
                                                ),
                                        ),
                                    }),
                            )
                            .when_some(
                                snapshot
                                    .toolbar
                                    .selected_group_presets_ax_id
                                    .clone()
                                    .zip(selected_custom_group),
                                |bar, (presets_ax_id, gname)| {
                                    bar.child(
                                        Button::new(SharedString::from(presets_ax_id))
                                            .outline()
                                            .small()
                                            .label("套用预设包…")
                                            .on_click(move |_, window, cx| {
                                                if let Some(cb) = &cb_presets {
                                                    cb(
                                                        LineupWallAction::ApplyPresetToCustomGroup {
                                                            group_name: gname.clone(),
                                                            preset: QuickPresetId::Serious,
                                                        },
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }),
                                    )
                                },
                            )
                            .child(
                                Button::new(ax_id::NEW_GROUP_BUTTON)
                                    .outline()
                                    .small()
                                    .label("新建分组…")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_new_group {
                                            cb(LineupWallAction::OpenNewGroupDialog, window, cx);
                                        }
                                    }),
                            ),
                    ),
            )
            .when(snapshot.toolbar.new_group_dialog.is_open, |col| {
                let can_submit = snapshot.toolbar.new_group_dialog.can_submit();
                let draft = snapshot.toolbar.new_group_dialog.draft_name.clone();
                col.child(
                    h_flex()
                        .w_full()
                        .px(Space::lg())
                        .py(Space::xs())
                        .items_center()
                        .justify_between()
                        .gap(Space::sm())
                        .bg(cx.theme().secondary)
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .id(ax_id::GROUP_NAME_INPUT)
                                .flex_1()
                                .map(|d| match new_group_input {
                                    Some(entity) => d.child(
                                        Input::new(&entity)
                                            .small()
                                            .accessibility_id(ax_id::GROUP_NAME_INPUT)
                                            .aria_label("新分组名称"),
                                    ),
                                    None => d.child(
                                        div()
                                            .px(Space::sm())
                                            .py(px(4.0))
                                            .rounded(Radius::sm())
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .text_size(Font::META.size())
                                            .child(if draft.is_empty() {
                                                "输入分组名称…".to_string()
                                            } else {
                                                draft
                                            }),
                                    ),
                                }),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap(Space::xs())
                                .child(
                                    Button::new(ax_id::CANCEL_GROUP_BUTTON)
                                        .ghost()
                                        .small()
                                        .label("取消")
                                        .on_click(move |_, window, cx| {
                                            if let Some(cb) = &cb_cancel_grp {
                                                cb(
                                                    LineupWallAction::CancelNewGroupDialog,
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }),
                                )
                                .child(
                                    Button::new(ax_id::CREATE_GROUP_BUTTON)
                                        .primary()
                                        .small()
                                        .disabled(!can_submit)
                                        .label("创建")
                                        .on_click(move |_, window, cx| {
                                            if let Some(cb) = &cb_confirm_grp {
                                                cb(
                                                    LineupWallAction::ConfirmCreateGroup,
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }),
                                ),
                        ),
                )
            })
    }

    fn render_lifecycle_bar(
        snapshot: &LineupWallSnapshot,
        reduce_motion: bool,
        elapsed_secs: f32,
        on_action: Option<LineupActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let selected_tab_idx = if snapshot.core.show_ended { 1 } else { 0 };
        let active_label = snapshot.lifecycle_bar.filter_tabs[0].label.clone();
        let ended_label = snapshot.lifecycle_bar.filter_tabs[1].label.clone();
        let cb_tabs = on_action.clone();
        let cb_stop_preview = on_action;

        h_flex()
            .w_full()
            .px(Space::lg())
            .py(Space::xs())
            .items_center()
            .justify_between()
            .gap(Space::md())
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .items_center()
                    .gap(Space::sm())
                    .child(
                        TabBar::new(ax_id::LIFECYCLE_FILTER)
                            .segmented()
                            .small()
                            .w(px(Size::LINEUP_FILTER_WIDTH))
                            .selected_index(selected_tab_idx)
                            .child(Tab::new().label(active_label))
                            .child(Tab::new().label(ended_label))
                            .on_click(move |&idx, window, cx| {
                                if let Some(cb) = &cb_tabs {
                                    cb(
                                        LineupWallAction::SetLifecycleFilter {
                                            show_ended: idx == 1,
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    )
                    .when_some(
                        snapshot.lifecycle_bar.fallback_notice.clone(),
                        |row, notice| {
                            row.child(
                                div()
                                    .id(ax_id::FALLBACK_NOTICE)
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(notice),
                            )
                        },
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(Space::sm())
                    .when(snapshot.lifecycle_bar.is_previewing_voice, |row| {
                        row.child(
                            Button::new(ax_id::STOP_PREVIEW_BUTTON)
                                .ghost()
                                .xsmall()
                                .label("停止试听")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_stop_preview {
                                        cb(LineupWallAction::StopPreviewVoice, window, cx);
                                    }
                                }),
                        )
                    })
                    .when_some(
                        snapshot.lifecycle_bar.playback_status.clone(),
                        |row, pb_status| {
                            row.child(
                                h_flex()
                                    .id(ax_id::PLAYBACK_STATUS)
                                    .items_center()
                                    .gap(Space::xs())
                                    .child(
                                        PhaseDot::new(pb_status.indicator)
                                            .reduce_motion(reduce_motion)
                                            .at_time(elapsed_secs),
                                    )
                                    .child(
                                        div()
                                            .text_size(Font::META.size())
                                            .text_color(cx.theme().foreground)
                                            .child(pb_status.label),
                                    ),
                            )
                        },
                    )
                    .when_some(
                        snapshot.lifecycle_bar.queue_status.clone(),
                        |row, q_status| {
                            let dot = if q_status.is_paused {
                                StatusDot::warning()
                            } else {
                                StatusDot::connected()
                            };
                            row.child(
                                h_flex()
                                    .id(ax_id::QUEUE_STATUS)
                                    .items_center()
                                    .gap(Space::xs())
                                    .child(dot)
                                    .child(
                                        div()
                                            .text_size(Font::META.size())
                                            .font_family(cx.theme().mono_font_family.clone())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(q_status.label),
                                    ),
                            )
                        },
                    ),
            )
    }

    fn render_empty_state(
        empty_state: &LineupEmptyStateSnapshot,
        on_action: Option<LineupActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        match empty_state {
            LineupEmptyStateSnapshot::None => div().into_any_element(),
            LineupEmptyStateSnapshot::PlatformDisabled {
                platform_id,
                platform_name,
            } => {
                let pid = platform_id.clone();
                let pname = platform_name.clone();
                let cb_enable = on_action;
                v_flex()
                    .id(ax_id::PLATFORM_DISABLED)
                    .size_full()
                    .p(Space::xl())
                    .items_center()
                    .justify_center()
                    .gap(Space::md())
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child(format!("{pname} 已停用")),
                    )
                    .child(
                        div()
                            .text_size(Font::BODY.size())
                            .text_color(cx.theme().muted_foreground)
                            .child("启用该平台后即可在此管理它的说话者与声音配置。"),
                    )
                    .child(
                        Button::new(ax_id::ENABLE_PLATFORM_BUTTON)
                            .primary()
                            .small()
                            .label("启用此平台")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_enable {
                                    cb(
                                        LineupWallAction::EnablePlatformFromEmptyState {
                                            platform_id: pid.clone(),
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    )
                    .into_any_element()
            }
            LineupEmptyStateSnapshot::NoSpeakers {
                show_ended,
                can_reset_filters,
            } => {
                let cb_reset = on_action.clone();
                let cb_connect = on_action;
                let headline = if *show_ended {
                    "暂无不活跃说话者"
                } else {
                    "暂无匹配的说话者"
                };
                v_flex()
                    .id(ax_id::EMPTY_STATE)
                    .size_full()
                    .p(Space::xl())
                    .items_center()
                    .justify_center()
                    .gap(Space::md())
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child(headline),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::sm())
                            .when(*can_reset_filters, |row| {
                                row.child(
                                    Button::new(ax_id::RESET_FILTERS_BUTTON)
                                        .outline()
                                        .small()
                                        .label("重置筛选")
                                        .on_click(move |_, window, cx| {
                                            if let Some(cb) = &cb_reset {
                                                cb(LineupWallAction::ResetAllFilters, window, cx);
                                            }
                                        }),
                                )
                            })
                            .child(
                                Button::new(ax_id::CONNECT_BUTTON)
                                    .primary()
                                    .small()
                                    .label("前往平台设置")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_connect {
                                            cb(
                                                LineupWallAction::OpenPlatformSettings {
                                                    platform_id: "cindy".to_string(),
                                                },
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_inspector(
        inspector: &LineupInspectorModel,
        on_action: Option<LineupActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let proj = &inspector.projection;
        let selected_tab_idx = proj
            .visible_tabs
            .iter()
            .position(|t| *t == proj.selected_tab)
            .unwrap_or(0);
        let tabs_for_click = proj.visible_tabs.clone();
        let cb_close = on_action.clone();
        let cb_tabs = on_action.clone();
        let cb_combos = on_action.clone();
        let cb_presets = on_action;

        let mut tab_bar = TabBar::new("sonori.lineup.inspector.tabs")
            .segmented()
            .small()
            .selected_index(selected_tab_idx);
        for tab in &proj.visible_tabs {
            tab_bar = tab_bar.child(Tab::new().label(tab.title()));
        }
        tab_bar = tab_bar.on_click(move |&idx, window, cx| {
            if let Some(&tab) = tabs_for_click.get(idx) {
                if let Some(cb) = &cb_tabs {
                    cb(
                        LineupWallAction::StepInspector(DrawerInteraction::SelectTab(tab)),
                        window,
                        cx,
                    );
                }
            }
        });

        let mut combo_list = v_flex().w_full().gap(Space::xs());
        for field in ComboField::ALL {
            let is_expanded = proj.expanded_field == Some(field);
            let badge = proj.field_badges.get(&field).and_then(|b| b.clone());
            let summary = match field {
                ComboField::Voice => proj.current_voice_summary.clone(),
                ComboField::Persona => proj.combo_section_title.clone(),
                ComboField::Delivery => {
                    format!("语速 {} · 音量 {}", proj.formatted_rate, proj.formatted_volume)
                }
                ComboField::Shape => proj.setting_summary.clone(),
            };
            let cb_card_toggle = cb_combos.clone();

            combo_list = combo_list.child(
                v_flex()
                    .id(field.container_ax_id())
                    .w_full()
                    .p(Space::sm())
                    .gap(Space::xs())
                    .rounded(Radius::base())
                    .border_1()
                    .border_color(if is_expanded {
                        cx.theme().accent
                    } else {
                        cx.theme().border
                    })
                    .bg(cx.theme().secondary)
                    .child(
                        h_flex()
                            .id(field.toggle_ax_id())
                            .w_full()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                if let Some(cb) = &cb_card_toggle {
                                    cb(
                                        LineupWallAction::StepInspector(
                                            DrawerInteraction::ToggleComboField(field),
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            })
                            .child(
                                v_flex()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(Font::HEADLINE.size())
                                            .font_weight(Font::HEADLINE.weight)
                                            .text_color(cx.theme().foreground)
                                            .child(field.title()),
                                    )
                                    .child(
                                        div()
                                            .text_size(Font::META.size())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(summary),
                                    ),
                            )
                            .when_some(badge, |row, b| {
                                row.child(Tag::secondary().outline().small().child(b))
                            }),
                    ),
            );
        }

        let mut preset_row = h_flex().w_full().flex_wrap().gap(Space::xs());
        for preset in QuickPresetId::ALL {
            let cb_p = cb_presets.clone();
            preset_row = preset_row.child(
                Button::new(SharedString::from(format!(
                    "sonori.lineup.inspector.preset.{}",
                    preset.slug()
                )))
                .outline()
                .xsmall()
                .label(preset.title())
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &cb_p {
                        cb(
                            LineupWallAction::StepInspector(
                                DrawerInteraction::SelectQuickPreset(preset),
                            ),
                            window,
                            cx,
                        );
                    }
                }),
            );
        }

        v_flex()
            .id(ax_id::INSPECTOR_DRAWER)
            .size_full()
            .p(Space::md())
            .gap(Space::md())
            .bg(cx.theme().background)
            .border_l_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(Font::HEADLINE.size())
                                    .font_weight(Font::HEADLINE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(inspector.speaker_display_name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(proj.setting_summary.clone()),
                            ),
                    )
                    .child(
                        Button::new("sonori.lineup.inspector.close")
                            .ghost()
                            .xsmall()
                            .label("关闭")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_close {
                                    cb(LineupWallAction::CloseInspector, window, cx);
                                }
                            }),
                    ),
            )
            .child(tab_bar)
            .child(combo_list)
            .child(Separator::horizontal())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("语速 {}", proj.formatted_rate))
                    .child(format!("音量 {}", proj.formatted_volume)),
            )
            .child(preset_row)
    }
}

impl RenderOnce for LineupWallElement {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let sidebar = Self::render_sidebar(&self.snapshot, self.on_action.clone(), cx);
        let toolbar = Self::render_toolbar(
            &self.snapshot,
            self.search_input.clone(),
            self.new_group_input.clone(),
            self.on_action.clone(),
            cx,
        );
        let lifecycle_bar = Self::render_lifecycle_bar(
            &self.snapshot,
            self.reduce_motion,
            self.elapsed_secs,
            self.on_action.clone(),
            cx,
        );

        let body_element = if self.snapshot.sections.is_empty() {
            Self::render_empty_state(&self.snapshot.empty_state, self.on_action.clone(), cx)
                .into_any_element()
        } else if let Some(list_state) = &self.list_state {
            List::new(list_state)
                .p(Space::xs())
                .into_any_element()
        } else {
            let mut static_list = v_flex().size_full().p(Space::xs()).gap(Space::xs());
            for (s_idx, sec) in self.snapshot.sections.iter().enumerate() {
                let mark = BrandMark::platform(&sec.platform_id);
                static_list = static_list.child(
                    h_flex()
                        .id(SharedString::from(sec.header_ax_id.clone()))
                        .w_full()
                        .px(Space::md())
                        .py(Space::xs())
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .items_center()
                                .gap(Space::xs())
                                .child(BrandTile::inline(mark))
                                .child(
                                    div()
                                        .text_size(Font::HEADLINE.size())
                                        .font_weight(Font::HEADLINE.weight)
                                        .text_color(cx.theme().foreground)
                                        .child(sec.platform_name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().muted_foreground)
                                .child(sec.summary_text.clone()),
                        ),
                );
                for (r_idx, row) in sec.rows.iter().enumerate() {
                    let ix = IndexPath::new(r_idx).section(s_idx);
                    static_list = static_list.child(render_speaker_list_item(
                        row,
                        ix,
                        self.reduce_motion,
                        self.elapsed_secs,
                        self.on_action.clone(),
                        cx,
                    ));
                }
            }
            static_list.into_any_element()
        };

        let center_pane = v_flex()
            .size_full()
            .bg(cx.theme().background)
            .child(toolbar)
            .child(lifecycle_bar)
            .child(div().flex_1().min_h_0().w_full().child(body_element))
            .when_some(self.snapshot.toast_notice.clone(), |col, notice| {
                col.child(
                    div()
                        .id(ax_id::NOTICE_TOAST)
                        .w_full()
                        .px(Space::lg())
                        .py(Space::xs())
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .text_size(Font::META.size())
                        .text_color(cx.theme().foreground)
                        .child(notice),
                )
            });

        let has_inspector = self.snapshot.inspector.is_some();
        let inspector_pane = match &self.snapshot.inspector {
            Some(insp) => Self::render_inspector(insp, self.on_action.clone(), cx).into_any_element(),
            None => div().into_any_element(),
        };

        div()
            .id(ax_id::WINDOW)
            .w(px(Size::LINEUP_WIDTH))
            .h(px(Size::LINEUP_HEIGHT))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                h_resizable("sonori.lineup.split")
                    .child(
                        resizable_panel()
                            .size(px(Size::LINEUP_SIDEBAR_IDEAL))
                            .size_range(px(Size::LINEUP_SIDEBAR_MIN)..px(Size::LINEUP_SIDEBAR_MAX))
                            .fixed()
                            .child(sidebar),
                    )
                    .child(
                        resizable_panel()
                            .size_range(px(Size::LINEUP_CONTENT_MIN)..Pixels::MAX)
                            .child(center_pane),
                    )
                    .child(
                        resizable_panel()
                            .size(px(Size::INSPECTOR_IDEAL))
                            .size_range(px(Size::INSPECTOR_MIN)..px(Size::INSPECTOR_MAX))
                            .fixed()
                            .visible(has_inspector)
                            .child(inspector_pane),
                    ),
            )
    }
}

pub struct LineupWallView {
    pub snapshot: LineupWallSnapshot,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
    focus_handle: FocusHandle,
    search_input: Entity<InputState>,
    new_group_input: Entity<InputState>,
    list_state: Entity<ListState<LineupListDelegate>>,
    on_action: Option<LineupActionCallback>,
    _subscriptions: Vec<Subscription>,
}

impl LineupWallView {
    pub const KEY_CONTEXT: &'static str = "SonoriLineupWall";

    pub fn new(
        snapshot: LineupWallSnapshot,
        on_action: Option<LineupActionCallback>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let search_placeholder = snapshot.toolbar.search_placeholder.clone();
        let initial_query = snapshot.toolbar.search_query.clone();
        let search_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder(search_placeholder);
            if !initial_query.is_empty() {
                st.set_value(initial_query, window, cx);
            }
            st
        });

        let initial_draft = snapshot.toolbar.new_group_dialog.draft_name.clone();
        let new_group_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("输入分组名称…");
            if !initial_draft.is_empty() {
                st.set_value(initial_draft, window, cx);
            }
            st
        });

        let delegate = LineupListDelegate::new(snapshot.sections.clone(), on_action.clone());
        let list_state = cx.new(|cx| ListState::new(delegate, window, cx));

        let search_sub = cx.subscribe_in(&search_input, window, |this, state, ev, window, cx| {
            if matches!(ev, InputEvent::Change) {
                let query = state.read(cx).value().to_string();
                this.dispatch(LineupWallAction::SetSearchQuery { query }, window, cx);
            }
        });

        let group_sub = cx.subscribe_in(&new_group_input, window, |this, state, ev, window, cx| {
            match ev {
                InputEvent::Change => {
                    let draft_name = state.read(cx).value().to_string();
                    this.dispatch(
                        LineupWallAction::UpdateNewGroupDraft { draft_name },
                        window,
                        cx,
                    );
                }
                InputEvent::PressEnter { .. } => {
                    this.dispatch(LineupWallAction::ConfirmCreateGroup, window, cx);
                }
                _ => {}
            }
        });

        let list_sub = cx.subscribe_in(&list_state, window, |this, state, ev, window, cx| {
            if let ListEvent::Select(ix) | ListEvent::Confirm(ix) = ev {
                if let Some(row) = state.read(cx).delegate().row_at(*ix) {
                    let speaker = row.card.identity.clone();
                    this.dispatch(LineupWallAction::SelectSpeakerRow { speaker }, window, cx);
                }
            }
        });

        Self {
            snapshot,
            reduce_motion: false,
            elapsed_secs: 0.0,
            focus_handle,
            search_input,
            new_group_input,
            list_state,
            on_action,
            _subscriptions: vec![search_sub, group_sub, list_sub],
        }
    }

    pub fn update_snapshot(
        &mut self,
        snapshot: LineupWallSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_input.read(cx).value().as_ref() != snapshot.toolbar.search_query {
            let q = snapshot.toolbar.search_query.clone();
            self.search_input.update(cx, |st, cx| {
                st.set_value(q, window, cx);
            });
        }
        if self.new_group_input.read(cx).value().as_ref()
            != snapshot.toolbar.new_group_dialog.draft_name
        {
            let d = snapshot.toolbar.new_group_dialog.draft_name.clone();
            self.new_group_input.update(cx, |st, cx| {
                st.set_value(d, window, cx);
            });
        }
        let sections = snapshot.sections.clone();
        self.list_state.update(cx, |ls, cx| {
            ls.delegate_mut().update_sections(sections);
            cx.notify();
        });
        self.snapshot = snapshot;
        cx.notify();
    }

    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let fh = self.search_input.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
    }

    fn dispatch(&mut self, action: LineupWallAction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = &self.on_action {
            let cb = cb.clone();
            cb(action, window, cx);
        }
        cx.notify();
    }
}

impl Focusable for LineupWallView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for LineupWallView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let view_entity = cx.entity().clone();
        let callback: LineupActionCallback = Rc::new(move |action, window, cx| {
            view_entity.update(cx, |this, cx| {
                this.dispatch(action, window, cx);
            });
        });

        let reduce_motion = self.reduce_motion;
        let elapsed_secs = self.elapsed_secs;
        let cb_for_delegate = callback.clone();
        self.list_state.update(cx, |ls, _| {
            ls.delegate_mut().reduce_motion = reduce_motion;
            ls.delegate_mut().elapsed_secs = elapsed_secs;
            ls.delegate_mut().set_action_callback(Some(cb_for_delegate));
        });

        div()
            .key_context(Self::KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &MoveSpeakerUp, window, cx| {
                this.dispatch(LineupWallAction::MoveSpeakerSelectionUp, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveSpeakerDown, window, cx| {
                this.dispatch(LineupWallAction::MoveSpeakerSelectionDown, window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &ActivateSelectedSpeakerKey, window, cx| {
                    this.dispatch(LineupWallAction::ActivateSelectedSpeaker, window, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &ToggleSelectedSpeakerMuteKey, window, cx| {
                    this.dispatch(LineupWallAction::ToggleSelectedSpeakerMute, window, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &ToggleSelectedSpeakerPinKey, window, cx| {
                    this.dispatch(LineupWallAction::ToggleSelectedSpeakerPin, window, cx);
                }),
            )
            .on_action(cx.listener(|this, _: &DismissLineupInspector, window, cx| {
                if this.snapshot.toolbar.new_group_dialog.is_open {
                    this.dispatch(LineupWallAction::CancelNewGroupDialog, window, cx);
                } else {
                    this.dispatch(LineupWallAction::CloseInspector, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusLineupSearch, window, cx| {
                this.focus_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettingsFromLineup, window, cx| {
                this.dispatch(
                    LineupWallAction::OpenPlatformSettings {
                        platform_id: "cindy".to_string(),
                    },
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|_, _: &CloseLineupWindow, window, _| {
                window.remove_window();
            }))
            .child(
                LineupWallElement::new(self.snapshot.clone())
                    .reduce_motion(self.reduce_motion)
                    .at_time(self.elapsed_secs)
                    .with_search_input(Some(self.search_input.clone()))
                    .with_new_group_input(Some(self.new_group_input.clone()))
                    .with_list_state(Some(self.list_state.clone()))
                    .with_action_callback(Some(callback)),
            )
    }
}

pub struct LineupWindowController {
    window_handle: Option<AnyWindowHandle>,
    view: Option<Entity<LineupWallView>>,
}

impl Default for LineupWindowController {
    fn default() -> Self {
        Self::new()
    }
}

impl LineupWindowController {
    pub const fn new() -> Self {
        Self {
            window_handle: None,
            view: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.window_handle.is_some()
    }

    pub fn window_options(cx: &App) -> WindowOptions {
        let size = gpui_kit::size(px(Size::LINEUP_WIDTH), px(Size::LINEUP_HEIGHT));
        let bounds = Bounds::centered(None, size, cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("阵容".into()),
                appears_transparent: true,
                traffic_light_position: Some(Point::new(px(14.0), px(14.0))),
            }),
            focus: true,
            show: true,
            kind: WindowKind::Normal,
            is_movable: true,
            is_resizable: true,
            is_minimizable: true,
            window_min_size: Some(gpui_kit::size(
                px(Size::LINEUP_SIDEBAR_MIN + Size::LINEUP_CONTENT_MIN),
                px(520.0),
            )),
            ..Default::default()
        }
    }

    pub fn open_or_focus(
        &mut self,
        snapshot: LineupWallSnapshot,
        on_action: Option<LineupActionCallback>,
        cx: &mut App,
    ) -> gpui_kit::Result<()> {
        if let Some(handle) = &self.window_handle {
            let synced = handle.update(cx, |_, window, cx| {
                window.activate_window();
                if let Some(view) = &self.view {
                    view.update(cx, |this, cx| {
                        this.update_snapshot(snapshot.clone(), window, cx);
                    });
                }
            });
            if synced.is_ok() {
                return Ok(());
            }
            self.window_handle = None;
            self.view = None;
        }

        let options = Self::window_options(cx);
        let (handle, view) = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| LineupWallView::new(snapshot, on_action, window, cx))
        })?;
        self.window_handle = Some(handle);
        self.view = Some(view);
        Ok(())
    }

    pub fn close(&mut self, cx: &mut App) -> bool {
        self.view = None;
        if let Some(handle) = self.window_handle.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
            true
        } else {
            false
        }
    }

    pub fn sync_snapshot(&mut self, snapshot: LineupWallSnapshot, cx: &mut App) {
        if let Some(handle) = &self.window_handle {
            let view = self.view.clone();
            let _ = handle.update(cx, |_, window, cx| {
                if let Some(v) = view {
                    v.update(cx, |this, cx| {
                        this.update_snapshot(snapshot, window, cx);
                    });
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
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

        let outcome = shell.apply_lineup_wall_action(LineupWallAction::ClickSetupNextStep);
        assert!(outcome.intents.contains(&UserIntent::OpenWindow {
            window: ShellWindowId::Settings,
        }));
        assert_eq!(
            shell
                .settings_state
                .sources
                .selected_detail
                .as_ref()
                .map(|d| d.platform_id.as_str()),
            Some("cindy")
        );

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
    fn sidebar_projects_nine_canonical_platforms_and_custom_groups_with_presets() {
        let mut shell = seeded_shell();
        let status = idle_status_input();
        let snap = LineupWallSnapshot::project_from_shell(&shell, &status);

        assert_eq!(snap.sidebar_all.ax_id, "sonori.lineup.all");
        assert_eq!(snap.sidebar_all.title, "全部");
        assert_eq!(snap.sidebar_all.subtitle, "所有平台");
        assert_eq!(snap.sidebar_all.speaker_count, 12);
        assert!(snap.sidebar_all.is_selected);

        assert_eq!(snap.sidebar_platforms.len(), 9);
        assert_eq!(snap.sidebar_platforms[0].platform_id, "cindy");
        assert_eq!(snap.sidebar_platforms[1].platform_id, "claude-code");
        assert!(!snap.sidebar_platforms[1].is_connected);
        let codex_row = snap
            .sidebar_platforms
            .iter()
            .find(|p| p.platform_id == "codex")
            .expect("codex row present");
        assert!(codex_row.is_connected);
        assert_eq!(
            snap.sidebar_platforms[1].settings_ax_id,
            "sonori.lineup.platform.claude-code.settings"
        );
        assert_eq!(snap.sidebar_platforms[8].platform_id, "herdr");

        shell.apply_lineup_wall_action(LineupWallAction::SelectSpeakerRow {
            speaker: SpeakerIdentity::platform_speaker("codex"),
        });
        shell.apply_lineup_wall_action(LineupWallAction::OpenNewGroupDialog);
        assert!(shell.lineup_extras.new_group_dialog.is_open);
        assert!(!shell.lineup_extras.new_group_dialog.can_submit());

        shell.apply_lineup_wall_action(LineupWallAction::UpdateNewGroupDraft {
            draft_name: "主力组".to_string(),
        });
        assert!(shell.lineup_extras.new_group_dialog.can_submit());

        shell.apply_lineup_wall_action(LineupWallAction::ConfirmCreateGroup);
        assert!(!shell.lineup_extras.new_group_dialog.is_open);
        assert_eq!(
            shell.lineup_extras.sidebar_scope,
            LineupSidebarScope::CustomGroup("主力组".to_string())
        );

        let snap_grouped = LineupWallSnapshot::project_from_shell(&shell, &status);
        assert_eq!(snap_grouped.sidebar_custom_groups.len(), 1);
        assert_eq!(
            snap_grouped.sidebar_custom_groups[0].ax_id,
            "sonori.lineup.group.主力组"
        );
        assert_eq!(
            snap_grouped.toolbar.selected_group_presets_ax_id.as_deref(),
            Some("sonori.lineup.group.主力组.presets")
        );

        let outcome = shell.apply_lineup_wall_action(LineupWallAction::ApplyPresetToCustomGroup {
            group_name: "主力组".to_string(),
            preset: QuickPresetId::Serious,
        });
        assert!(!outcome.intents.is_empty());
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

    #[test]
    fn inspector_drawer_and_keyboard_navigation_actions_work_end_to_end() {
        let mut shell = seeded_shell();
        let status = idle_status_input();

        shell.apply_lineup_wall_action(LineupWallAction::MoveSpeakerSelectionDown);
        let first_selected = shell
            .voice_drawer
            .as_ref()
            .map(|(st, _)| st.speaker.clone())
            .expect("first speaker selected");

        shell.apply_lineup_wall_action(LineupWallAction::MoveSpeakerSelectionDown);
        let second_selected = shell
            .voice_drawer
            .as_ref()
            .map(|(st, _)| st.speaker.clone())
            .expect("second speaker selected");
        assert_ne!(first_selected, second_selected);

        shell.apply_lineup_wall_action(LineupWallAction::MoveSpeakerSelectionUp);
        assert_eq!(
            shell.voice_drawer.as_ref().map(|(st, _)| &st.speaker),
            Some(&first_selected)
        );

        let snap = LineupWallSnapshot::project_from_shell(&shell, &status);
        let inspector = snap.inspector.as_ref().expect("inspector open");
        assert_eq!(inspector.projection.visible_tabs.len(), 4);
        assert_eq!(inspector.projection.expanded_field, Some(ComboField::Voice));

        let preset_outcome = shell.apply_lineup_wall_action(LineupWallAction::StepInspector(
            DrawerInteraction::SelectQuickPreset(QuickPresetId::Serious),
        ));
        assert_eq!(preset_outcome.intents.len(), 1);

        let delegate = LineupListDelegate::new(snap.sections.clone(), None);
        assert_eq!(delegate.selected_index(), Some(IndexPath::new(0).section(0)));

        shell.apply_lineup_wall_action(LineupWallAction::CloseInspector);
        assert!(shell.voice_drawer.is_none());
    }

    #[test]
    fn empty_states_and_status_dot_colors_resolve_for_disabled_and_filtered_views() {
        let mut shell = seeded_shell();
        let status = idle_status_input();

        shell
            .settings_state
            .sources
            .platform_links
            .insert("codex".to_string(), PlatformLink::TurnedOff);
        if let Some(fixture) = &mut shell.lineup_preview {
            fixture.enabled_platforms.remove("codex");
        }
        shell.apply_lineup_wall_action(LineupWallAction::SelectSidebarScope(
            LineupSidebarScope::Platform("codex".to_string()),
        ));

        let snap_disabled = LineupWallSnapshot::project_from_shell(&shell, &status);
        assert_eq!(
            snap_disabled.empty_state,
            LineupEmptyStateSnapshot::PlatformDisabled {
                platform_id: "codex".to_string(),
                platform_name: "Codex".to_string(),
            }
        );

        shell.apply_lineup_wall_action(LineupWallAction::EnablePlatformFromEmptyState {
            platform_id: "codex".to_string(),
        });
        shell.apply_lineup_wall_action(LineupWallAction::SetSearchQuery {
            query: "nonexistent-speaker-xyz".to_string(),
        });
        let snap_empty = LineupWallSnapshot::project_from_shell(&shell, &status);
        assert_eq!(
            snap_empty.empty_state,
            LineupEmptyStateSnapshot::NoSpeakers {
                show_ended: false,
                can_reset_filters: true,
            }
        );

        assert_ne!(
            StatusDot::connected().resolve_color(AppearanceMode::Aqua),
            StatusDot::disconnected().resolve_color(AppearanceMode::Aqua)
        );
        assert_ne!(
            StatusDot::warning().resolve_color(AppearanceMode::Aqua),
            StatusDot::connected().resolve_color(AppearanceMode::Aqua)
        );
    }
}
