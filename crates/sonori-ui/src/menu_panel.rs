use crate::brand::{BrandMark, BrandTile, MenuBarState, SuzuGlyph, TileSize};
use crate::theme::{AppearanceMode, Font, Motion, Opacity, Radius, Size, Space, Surface, Theme};
use crate::{
    LineupVoiceDrawerState, MenuBarPanel, MenuEmptyState, PanelStatusInput, PersonaCardSpec,
    PlatformDetailState, UiShellProjection, VoiceDrawerContext,
};
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::empty::{
    Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::separator::Separator;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Disableable as _, Icon as KitIcon, Selectable as _,
    Sizable as _,
};
use gpui_kit::{
    actions, div, prelude::FluentBuilder as _, px, rgb, AnyWindowHandle, App, AppContext as _,
    Bounds, ClickEvent, Context, ElementId, Entity, FocusHandle, Focusable, Hsla,
    InteractiveElement, IntoElement, KeyBinding, MouseDownEvent, ParentElement, Pixels, Point,
    Render, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Task,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, AxIdentifier, GenerationId, HostTransition, PlatformLink, PlaybackPhase,
    QuietMode, SettingsPanelId, ShellShortcut, ShellWindowId, SpeakerIdentity, UserIntent,
    VoiceSource,
};
use std::rc::Rc;
use std::time::Duration;

actions!(
    sonori_menu_panel,
    [
        ToggleMenuPanel,
        DismissMenuPanel,
        OpenLineupFromMenu,
        OpenSettingsFromMenu,
        ToggleMenuQuiet,
        QuitSonori,
        MoveRecentUp,
        MoveRecentDown,
        ReplaySelectedReport,
        CopySelectedReport,
    ]
);

pub fn bind_menu_panel_keys(cx: &mut App) {
    let ctx = Some(MenuBarPanelView::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", MoveRecentUp, ctx),
        KeyBinding::new("down", MoveRecentDown, ctx),
        KeyBinding::new("enter", ReplaySelectedReport, ctx),
        KeyBinding::new("cmd-c", CopySelectedReport, ctx),
        KeyBinding::new("escape", DismissMenuPanel, ctx),
        KeyBinding::new("cmd-l", OpenLineupFromMenu, ctx),
        KeyBinding::new("cmd-,", OpenSettingsFromMenu, ctx),
        KeyBinding::new("shift-cmd-d", ToggleMenuQuiet, ctx),
        KeyBinding::new("cmd-q", QuitSonori, ctx),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndicatorMotion {
    Still,
    Breathe,
    Dots,
    Pulse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndicatorTint {
    Neutral,
    Active,
    Pending,
    Attention,
    Failure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackIndicator {
    pub motion: IndicatorMotion,
    pub tint: IndicatorTint,
}

impl PlaybackIndicator {
    pub const fn from_phase(phase: &PlaybackPhase, quiet: &QuietMode, pending: usize) -> Self {
        if !matches!(quiet, QuietMode::Off) {
            return Self {
                motion: IndicatorMotion::Still,
                tint: IndicatorTint::Attention,
            };
        }
        match phase {
            PlaybackPhase::Speaking { .. } => Self {
                motion: IndicatorMotion::Dots,
                tint: IndicatorTint::Active,
            },
            PlaybackPhase::Preparing { .. } => Self {
                motion: IndicatorMotion::Pulse,
                tint: IndicatorTint::Pending,
            },
            PlaybackPhase::Failed { .. } => Self {
                motion: IndicatorMotion::Still,
                tint: IndicatorTint::Failure,
            },
            PlaybackPhase::Paused { .. } => Self {
                motion: IndicatorMotion::Still,
                tint: IndicatorTint::Attention,
            },
            PlaybackPhase::Idle => {
                if pending > 0 {
                    Self {
                        motion: IndicatorMotion::Pulse,
                        tint: IndicatorTint::Pending,
                    }
                } else {
                    Self {
                        motion: IndicatorMotion::Breathe,
                        tint: IndicatorTint::Neutral,
                    }
                }
            }
        }
    }

    #[inline]
    pub const fn with_reduce_motion(self, reduce_motion: bool) -> Self {
        if reduce_motion {
            Self {
                motion: IndicatorMotion::Still,
                tint: self.tint,
            }
        } else {
            self
        }
    }

    pub fn color(self, mode: AppearanceMode, cx: &App) -> Hsla {
        match self.tint {
            IndicatorTint::Neutral => cx.theme().muted_foreground,
            IndicatorTint::Active => cx.theme().primary,
            IndicatorTint::Pending => cx.theme().info,
            IndicatorTint::Attention => Surface::caution(mode),
            IndicatorTint::Failure => cx.theme().danger,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, IntoElement)]
pub struct PhaseDot {
    pub indicator: PlaybackIndicator,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
}

impl PhaseDot {
    pub const fn new(indicator: PlaybackIndicator) -> Self {
        Self {
            indicator,
            reduce_motion: false,
            elapsed_secs: 0.0,
        }
    }

    pub const fn reduce_motion(mut self, reduce_motion: bool) -> Self {
        self.reduce_motion = reduce_motion;
        self
    }

    pub const fn at_time(mut self, elapsed_secs: f32) -> Self {
        self.elapsed_secs = elapsed_secs;
        self
    }

    pub fn cycle(elapsed_secs: f32, period: Duration) -> f32 {
        let secs = period.as_secs_f32();
        if secs <= 0.0 {
            return 0.0;
        }
        let phase = (elapsed_secs / secs).fract();
        0.5 - 0.5 * (phase * std::f32::consts::TAU).cos()
    }

    pub fn breathe_opacity(self) -> f32 {
        let effective = self.indicator.with_reduce_motion(self.reduce_motion);
        match effective.motion {
            IndicatorMotion::Breathe => {
                let wave = Self::cycle(self.elapsed_secs, Motion::BREATHE_PERIOD);
                Motion::BREATHE_FLOOR + (1.0 - Motion::BREATHE_FLOOR) * wave
            }
            _ => 1.0,
        }
    }

    pub fn bead_lift(self, index: usize) -> f32 {
        let effective = self.indicator.with_reduce_motion(self.reduce_motion);
        if effective.motion != IndicatorMotion::Dots {
            return 0.0;
        }
        let stagger = Motion::DOTS_STAGGER.as_secs_f32() * (index as f32);
        let shifted = (self.elapsed_secs - stagger).max(0.0);
        -Motion::DOTS_LIFT * Self::cycle(shifted, Motion::DOTS_PERIOD)
    }
}

impl RenderOnce for PhaseDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        let effective = self.indicator.with_reduce_motion(self.reduce_motion);
        let color = effective.color(mode, cx).opacity(self.breathe_opacity());

        let frame = h_flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(px(Size::PHASE_DOT_FRAME));

        match effective.motion {
            IndicatorMotion::Dots => frame.gap(px(2.0)).children((0..3).map(|idx| {
                let lift = self.bead_lift(idx);
                div()
                    .size(px(Size::PHASE_DOT_BEAD))
                    .rounded(px(Size::PHASE_DOT_BEAD * 0.5))
                    .mt(px(lift))
                    .bg(color)
            })),
            IndicatorMotion::Pulse => {
                let progress =
                    (self.elapsed_secs / Motion::PULSE_PERIOD.as_secs_f32().max(0.001)).fract();
                let halo_opacity = Motion::PULSE_START_OPACITY * (1.0 - progress);
                frame.relative().child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(Size::PHASE_DOT * Motion::PULSE_REACH))
                        .rounded(px(Size::PHASE_DOT))
                        .bg(color.opacity(halo_opacity))
                        .child(
                            div()
                                .size(px(Size::PHASE_DOT))
                                .rounded(px(Size::PHASE_DOT * 0.5))
                                .bg(color),
                        ),
                )
            }
            IndicatorMotion::Still | IndicatorMotion::Breathe => frame.child(
                div()
                    .size(px(Size::PHASE_DOT))
                    .rounded(px(Size::PHASE_DOT * 0.5))
                    .bg(color),
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlayingDisplay {
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub speaker_display_name: String,
    pub persona_name: Option<String>,
    pub voice_name: String,
    pub text: String,
}

impl NowPlayingDisplay {
    pub fn voice_subtitle(&self) -> String {
        let persona = self
            .persona_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let voice = self.voice_name.trim();
        match (persona, voice.is_empty()) {
            (Some(p), false) => format!("{p} · {voice}"),
            (Some(p), true) => p.to_string(),
            (None, false) => voice.to_string(),
            (None, true) => String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentReportItem {
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub speaker_display_name: String,
    pub platform_display_name: String,
    pub title: String,
    pub full_text: String,
    pub relative_time_label: String,
}

impl RecentReportItem {
    pub fn ax_identifier(&self) -> String {
        format!("sonori.menu.recent.{}", self.report_id)
    }

    pub fn time_ax_identifier(&self) -> String {
        format!("sonori.menu.recentTime.{}", self.report_id)
    }

    pub fn replay_ax_label(&self) -> String {
        format!("重播：{}，{}", self.speaker_display_name, self.title)
    }

    pub fn context_adjust_speaker_title(&self) -> String {
        format!("在阵容里调整 {}…", self.speaker_display_name)
    }

    pub fn context_platform_default_title(&self) -> String {
        format!("{} 的平台默认…", self.platform_display_name)
    }

    pub fn context_menu_titles(&self) -> [String; 3] {
        [
            "复制原文".to_string(),
            self.context_adjust_speaker_title(),
            self.context_platform_default_title(),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuBarPanelSnapshot {
    pub core: MenuBarPanel,
    pub indicator: PlaybackIndicator,
    pub pending_count: usize,
    pub is_paused: bool,
    pub is_manual_dnd: bool,
    pub quiet_menu_value: String,
    pub now_playing: Option<NowPlayingDisplay>,
    pub global_persona_id: Option<String>,
    pub personas: Vec<PersonaCardSpec>,
    pub recent_reports: Vec<RecentReportItem>,
    pub recent_focused: bool,
    pub action_notice: Option<String>,
}

impl MenuBarPanelSnapshot {
    pub fn from_shell(
        shell: &UiShellProjection,
        status_input: &PanelStatusInput,
        now_playing: Option<NowPlayingDisplay>,
        recent_reports: Vec<RecentReportItem>,
        recent_focused: bool,
        action_notice: Option<String>,
    ) -> Self {
        let platforms: Vec<(String, PlatformLink)> = canonical_platforms()
            .into_iter()
            .map(|p| {
                let link = shell
                    .settings_state
                    .sources
                    .platform_links
                    .get(&p.id)
                    .copied()
                    .unwrap_or(PlatformLink::AwaitingOptIn);
                (p.name, link)
            })
            .collect();

        let recent_ids: Vec<String> = recent_reports.iter().map(|r| r.report_id.clone()).collect();
        let core = MenuBarPanel::resolve(status_input, &platforms, &recent_ids, &shell.recent_cursor);
        let indicator = PlaybackIndicator::from_phase(
            &status_input.phase,
            &status_input.quiet,
            status_input.pending,
        );
        let is_paused =
            status_input.is_paused || matches!(status_input.phase, PlaybackPhase::Paused { .. });
        let is_manual_dnd = shell.manual_dnd || matches!(status_input.quiet, QuietMode::Manual);
        let quiet_menu_value = if is_manual_dnd {
            "已开启".to_string()
        } else {
            "已关闭".to_string()
        };

        Self {
            core,
            indicator,
            pending_count: status_input.pending,
            is_paused,
            is_manual_dnd,
            quiet_menu_value,
            now_playing,
            global_persona_id: shell.settings_state.personas.global_persona_id.clone(),
            personas: shell.settings_state.personas.personas.clone(),
            recent_reports: recent_reports.into_iter().take(3).collect(),
            recent_focused,
            action_notice,
        }
    }

    pub fn pending_badge_text(&self) -> String {
        if self.pending_count > 0 {
            format!("待播 {} 条", self.pending_count)
        } else {
            "没有待播".to_string()
        }
    }

    pub fn shows_clear_pending_bar(&self) -> bool {
        self.now_playing.is_some() && self.pending_count > 0
    }

    pub fn can_skip(&self) -> bool {
        self.now_playing.is_some() || self.pending_count > 0
    }

    pub fn pause_button_title(&self) -> &'static str {
        if self.is_paused {
            "继续"
        } else {
            "暂停"
        }
    }

    pub fn tray_bell_state(&self) -> MenuBarState {
        let is_quiet = self.is_manual_dnd || !self.core.mute_control.enabled || self.core.status.headline == "静音中";
        MenuBarState::resolve(
            is_quiet,
            self.now_playing.is_some(),
            self.pending_count > 0,
            self.is_paused,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", content = "payload", rename_all = "camelCase")]
pub enum MenuPanelAction {
    TogglePopup,
    DismissPopup,
    TogglePause,
    SkipCurrent,
    ToggleMute15m { now_secs: i64 },
    RetryFailedReport { report_id: String },
    ClearPendingQueue,
    SelectGlobalPersona { persona_id: Option<String> },
    ManagePersonas,
    OpenSourcesSettings,
    ReplayReport { report_id: String },
    CopyReportText { report_id: String },
    AdjustSpeakerInLineup { speaker: SpeakerIdentity },
    OpenPlatformDefaultInSettings { platform_id: String },
    MoveRecentCursor { delta: i8 },
    ReplayCursorSelection,
    CopyCursorSelection,
    OpenLineupWindow,
    OpenSettingsWindow,
    ToggleManualDoNotDisturb,
    QuitApplication,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuPanelActionOutcome {
    pub intents: Vec<UserIntent>,
    pub host_transitions: Vec<HostTransition>,
    pub clipboard_text: Option<String>,
    pub request_app_quit: bool,
    pub popup_open: Option<bool>,
}

pub type MenuActionCallback = Rc<dyn Fn(MenuPanelAction, &mut Window, &mut App)>;

impl UiShellProjection {
    pub fn apply_menu_panel_action(
        &mut self,
        action: MenuPanelAction,
        recent_reports: &[RecentReportItem],
    ) -> MenuPanelActionOutcome {
        let recent_ids: Vec<String> = recent_reports
            .iter()
            .take(3)
            .map(|r| r.report_id.clone())
            .collect();
        self.recent_cursor.sync(&recent_ids);

        let mut outcome = MenuPanelActionOutcome::default();

        match action {
            MenuPanelAction::TogglePopup => {
                outcome.popup_open = None;
            }
            MenuPanelAction::DismissPopup => {
                outcome.intents.push(UserIntent::CloseWindow {
                    window: ShellWindowId::MenuPanelPreview,
                });
                outcome.host_transitions.push(HostTransition::CloseWindow {
                    window: ShellWindowId::MenuPanelPreview,
                });
                outcome.popup_open = Some(false);
            }
            MenuPanelAction::TogglePause => {
                outcome.intents.push(UserIntent::TogglePause);
                outcome.host_transitions.push(HostTransition::TriggerShortcut {
                    shortcut: ShellShortcut::PlaybackTogglePause,
                });
            }
            MenuPanelAction::SkipCurrent => {
                outcome.intents.push(UserIntent::SkipPlayback);
                outcome.host_transitions.push(HostTransition::TriggerShortcut {
                    shortcut: ShellShortcut::PlaybackSkip,
                });
            }
            MenuPanelAction::ToggleMute15m { now_secs: _ } => {
                if !self.manual_dnd {
                    let enable_timed = !self.is_timed_mute_active_hint();
                    outcome
                        .intents
                        .push(UserIntent::ToggleQuiet { enabled: enable_timed });
                }
            }
            MenuPanelAction::RetryFailedReport { report_id }
            | MenuPanelAction::ReplayReport { report_id } => {
                outcome.intents.push(UserIntent::RetryReport { report_id });
            }
            MenuPanelAction::ClearPendingQueue => {
                outcome.intents.push(UserIntent::SkipPlayback);
            }
            MenuPanelAction::SelectGlobalPersona { persona_id } => {
                self.settings_state.personas.global_persona_id = persona_id.clone();
                outcome
                    .intents
                    .push(UserIntent::SetGlobalPersona { persona_id });
            }
            MenuPanelAction::ManagePersonas => {
                self.active_settings_panel = SettingsPanelId::Personas;
                self.voice_drawer = None;
                outcome.intents.extend([
                    UserIntent::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    UserIntent::SelectSettingsPanel {
                        panel: SettingsPanelId::Personas,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    HostTransition::SelectSettingsPanel {
                        panel: SettingsPanelId::Personas,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.popup_open = Some(false);
            }
            MenuPanelAction::OpenSourcesSettings => {
                self.active_settings_panel = SettingsPanelId::Sources;
                self.voice_drawer = None;
                self.settings_state.sources.selected_detail = None;
                outcome.intents.extend([
                    UserIntent::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    UserIntent::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    HostTransition::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.popup_open = Some(false);
            }
            MenuPanelAction::CopyReportText { report_id } => {
                if let Some(item) = recent_reports.iter().find(|r| r.report_id == report_id) {
                    let text = if item.full_text.trim().is_empty() {
                        item.title.clone()
                    } else {
                        item.full_text.clone()
                    };
                    outcome.clipboard_text = Some(text);
                }
            }
            MenuPanelAction::AdjustSpeakerInLineup { speaker } => {
                let platform_name = canonical_platforms()
                    .into_iter()
                    .find(|p| p.id == speaker.source)
                    .map(|p| p.name)
                    .unwrap_or_else(|| speaker.source.clone());
                let ctx = VoiceDrawerContext {
                    platform_name,
                    voice_display_name: "晓晓".to_string(),
                    voice_source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker(
                        speaker.source.clone(),
                    )),
                    followed_speaker_display_name: None,
                    overridden_fields: Default::default(),
                    language_incompatible: false,
                };
                self.voice_drawer = Some((LineupVoiceDrawerState::new(speaker), ctx));
                outcome.intents.extend([
                    UserIntent::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Lineup,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Lineup,
                    },
                ]);
                outcome.popup_open = Some(false);
            }
            MenuPanelAction::OpenPlatformDefaultInSettings { platform_id } => {
                self.active_settings_panel = SettingsPanelId::Sources;
                let detail = PlatformDetailState::new(platform_id.clone());
                let platform_name = canonical_platforms()
                    .into_iter()
                    .find(|p| p.id == platform_id)
                    .map(|p| p.name)
                    .unwrap_or_else(|| platform_id.clone());
                let platform_speaker = SpeakerIdentity::platform_speaker(platform_id);
                let ctx = VoiceDrawerContext {
                    platform_name,
                    voice_display_name: detail.default_voice_display_name.clone(),
                    voice_source: VoiceSource::PlatformDefault,
                    followed_speaker_display_name: None,
                    overridden_fields: Default::default(),
                    language_incompatible: detail.language_incompatible,
                };
                self.settings_state.sources.selected_detail = Some(detail);
                self.voice_drawer = Some((LineupVoiceDrawerState::new(platform_speaker), ctx));
                outcome.intents.extend([
                    UserIntent::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    UserIntent::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    HostTransition::SelectSettingsPanel {
                        panel: SettingsPanelId::Sources,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.popup_open = Some(false);
            }
            MenuPanelAction::MoveRecentCursor { delta } => {
                self.recent_cursor.sync_and_move(&recent_ids, delta);
            }
            MenuPanelAction::ReplayCursorSelection => {
                if let Some(sel_id) = self.recent_cursor.selected_report_id.clone() {
                    if recent_ids.iter().any(|id| id == &sel_id) {
                        outcome
                            .intents
                            .push(UserIntent::RetryReport { report_id: sel_id });
                    }
                }
            }
            MenuPanelAction::CopyCursorSelection => {
                if let Some(sel_id) = self.recent_cursor.selected_report_id.as_deref() {
                    if let Some(item) = recent_reports
                        .iter()
                        .take(3)
                        .find(|r| r.report_id == sel_id)
                    {
                        let text = if item.full_text.trim().is_empty() {
                            item.title.clone()
                        } else {
                            item.full_text.clone()
                        };
                        outcome.clipboard_text = Some(text);
                    }
                }
            }
            MenuPanelAction::OpenLineupWindow => {
                outcome.intents.extend([
                    UserIntent::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Lineup,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Lineup,
                    },
                ]);
                outcome.popup_open = Some(false);
            }
            MenuPanelAction::OpenSettingsWindow => {
                outcome.intents.extend([
                    UserIntent::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    UserIntent::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.host_transitions.extend([
                    HostTransition::CloseWindow {
                        window: ShellWindowId::MenuPanelPreview,
                    },
                    HostTransition::OpenWindow {
                        window: ShellWindowId::Settings,
                    },
                ]);
                outcome.popup_open = Some(false);
            }
            MenuPanelAction::ToggleManualDoNotDisturb => {
                self.manual_dnd = !self.manual_dnd;
                outcome.intents.push(UserIntent::ToggleQuiet {
                    enabled: self.manual_dnd,
                });
                outcome
                    .host_transitions
                    .push(HostTransition::SetManualDoNotDisturb {
                        enabled: self.manual_dnd,
                    });
            }
            MenuPanelAction::QuitApplication => {
                outcome.request_app_quit = true;
                outcome.popup_open = Some(false);
            }
        }

        self.pending_intents.extend(outcome.intents.clone());
        outcome
    }

    fn is_timed_mute_active_hint(&self) -> bool {
        self.pending_intents
            .iter()
            .rev()
            .find_map(|intent| match intent {
                UserIntent::ToggleQuiet { enabled } => Some(*enabled),
                _ => None,
            })
            .unwrap_or(false)
    }
}

#[derive(IntoElement)]
pub struct NowPlayingStack {
    snapshot: MenuBarPanelSnapshot,
    on_action: Option<MenuActionCallback>,
}

impl NowPlayingStack {
    pub fn new(snapshot: MenuBarPanelSnapshot) -> Self {
        Self {
            snapshot,
            on_action: None,
        }
    }

    pub fn on_action(
        mut self,
        handler: impl Fn(MenuPanelAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_action = Some(Rc::new(handler));
        self
    }

    pub fn with_action_callback(mut self, callback: Option<MenuActionCallback>) -> Self {
        self.on_action = callback;
        self
    }
}

impl RenderOnce for NowPlayingStack {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        let border_color = cx.theme().foreground.opacity(Opacity::BORDER);
        let on_action = self.on_action.clone();

        let body = if let Some(playing) = &self.snapshot.now_playing {
            let subtitle = playing.voice_subtitle();
            v_flex()
                .w_full()
                .gap(Space::xs())
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(Space::xs())
                        .child(BrandTile::inline(BrandMark::platform(
                            &playing.speaker.source,
                        )))
                        .child(
                            div()
                                .text_size(Font::EMPHASIS.size())
                                .font_weight(Font::EMPHASIS.weight)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(playing.speaker_display_name.clone()),
                        )
                        .child(div().flex_1())
                        .when(!subtitle.is_empty(), |this| {
                            this.child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(subtitle),
                            )
                        }),
                )
                .child(
                    div()
                        .id("sonori-now-playing-text")
                        .w_full()
                        .text_size(Font::BODY.size())
                        .text_color(cx.theme().foreground)
                        .line_clamp(3)
                        .child(playing.text.clone()),
                )
                .into_any_element()
        } else {
            let line_text = self
                .snapshot
                .core
                .status
                .line
                .clone()
                .unwrap_or_else(|| self.snapshot.core.status.headline.clone());
            let retry_id = self.snapshot.core.status.retry_report_id.clone();
            let cb_retry = on_action.clone();

            h_flex()
                .w_full()
                .items_center()
                .gap(Space::sm())
                .child(
                    div()
                        .id("sonori-resting-status-line")
                        .flex_1()
                        .text_size(Font::BODY.size())
                        .text_color(cx.theme().muted_foreground)
                        .line_clamp(2)
                        .child(line_text),
                )
                .when_some(retry_id, |this, report_id| {
                    this.child(
                        Button::new("sonori-panel-retry")
                            .accessibility_id("panelRetryReport")
                            .xsmall()
                            .secondary()
                            .compact()
                            .label("重试")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_retry {
                                    cb(
                                        MenuPanelAction::RetryFailedReport {
                                            report_id: report_id.clone(),
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    )
                })
                .into_any_element()
        };

        let cb_pause = on_action.clone();
        let cb_skip = on_action.clone();
        let cb_mute = on_action.clone();
        let cb_clear = on_action.clone();

        let pause_title = self.snapshot.pause_button_title();
        let can_skip = self.snapshot.can_skip();
        let mute_control = self.snapshot.core.mute_control.clone();
        let shows_clear_bar = self.snapshot.shows_clear_pending_bar();
        let pending_count = self.snapshot.pending_count;

        v_flex()
            .id("sonori-now-playing-stack")
            .w_full()
            .p(Space::sm())
            .gap(Space::sm())
            .rounded(Radius::lg())
            .bg(Surface::card(mode))
            .border_1()
            .border_color(border_color)
            .child(body)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(Space::xs())
                    .child(
                        div().flex_1().child(
                            Button::new("sonori-panel-pause")
                                .accessibility_id(AxIdentifier::PANEL_PAUSE)
                                .accessibility_label(pause_title)
                                .small()
                                .secondary()
                                .w_full()
                                .label(pause_title)
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_pause {
                                        cb(MenuPanelAction::TogglePause, window, cx);
                                    }
                                }),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            Button::new("sonori-panel-skip")
                                .accessibility_id(AxIdentifier::PANEL_SKIP)
                                .accessibility_label("跳过")
                                .small()
                                .secondary()
                                .w_full()
                                .disabled(!can_skip)
                                .label("跳过")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_skip {
                                        cb(MenuPanelAction::SkipCurrent, window, cx);
                                    }
                                }),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            Button::new("sonori-panel-mute")
                                .accessibility_id("panelMute15m")
                                .accessibility_label(mute_control.label.clone())
                                .small()
                                .secondary()
                                .w_full()
                                .disabled(!mute_control.enabled)
                                .label(mute_control.title.clone())
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_mute {
                                        cb(
                                            MenuPanelAction::ToggleMute15m { now_secs: 0 },
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                        ),
                    ),
            )
            .when(shows_clear_bar, |this| {
                this.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .pt(Space::xxs())
                        .child(
                            div()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("还有 {pending_count} 条待播")),
                        )
                        .child(
                            Button::new("sonori-panel-clear-pending")
                                .accessibility_id("sonori.panel.clearPending")
                                .xsmall()
                                .link()
                                .label("清空")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_clear {
                                        cb(MenuPanelAction::ClearPendingQueue, window, cx);
                                    }
                                }),
                        ),
                )
            })
    }
}

#[derive(IntoElement)]
pub struct PersonaChips {
    global_persona_id: Option<String>,
    personas: Vec<PersonaCardSpec>,
    on_action: Option<MenuActionCallback>,
}

impl PersonaChips {
    pub fn new(global_persona_id: Option<String>, personas: Vec<PersonaCardSpec>) -> Self {
        Self {
            global_persona_id,
            personas,
            on_action: None,
        }
    }

    pub fn with_action_callback(mut self, callback: Option<MenuActionCallback>) -> Self {
        self.on_action = callback;
        self
    }
}

impl RenderOnce for PersonaChips {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        let border_color = cx.theme().foreground.opacity(Opacity::BORDER);
        let none_selected = self.global_persona_id.is_none();
        let cb_none = self.on_action.clone();

        let mut chips: Vec<(Option<String>, String, String, bool)> = vec![(
            None,
            "标准".to_string(),
            "sonori.menu.persona.none".to_string(),
            none_selected,
        )];
        for persona in &self.personas {
            let selected = self.global_persona_id.as_deref() == Some(persona.id.as_str());
            chips.push((
                Some(persona.id.clone()),
                persona.name.clone(),
                format!("sonori.menu.persona.{}", persona.id),
                selected,
            ));
        }

        h_flex()
            .id("sonori-menu-persona-chips")
            .w_full()
            .flex_wrap()
            .gap(Space::xs())
            .children(chips.into_iter().map(
                move |(persona_id, title, ax_id, is_selected)| {
                    let cb = cb_none.clone();
                    let button = Button::new(ElementId::Name(ax_id.clone().into()))
                        .accessibility_id(ax_id)
                        .accessibility_label(title.clone())
                        .xsmall()
                        .compact()
                        .rounded(ButtonRounded::Size(px(999.0)))
                        .selected(is_selected)
                        .toggled(is_selected)
                        .label(title);

                    let styled = if is_selected {
                        button.primary()
                    } else {
                        button
                            .ghost()
                            .bg(Surface::card(mode))
                            .border_1()
                            .border_color(border_color)
                    };

                    styled.on_click(move |_, window, cx| {
                        if let Some(cb) = &cb {
                            cb(
                                MenuPanelAction::SelectGlobalPersona {
                                    persona_id: persona_id.clone(),
                                },
                                window,
                                cx,
                            );
                        }
                    })
                },
            ))
    }
}

#[derive(IntoElement)]
pub struct RecentReportRow {
    item: RecentReportItem,
    keyboard_selected: bool,
    on_action: Option<MenuActionCallback>,
}

impl RecentReportRow {
    pub fn new(item: RecentReportItem, keyboard_selected: bool) -> Self {
        Self {
            item,
            keyboard_selected,
            on_action: None,
        }
    }

    pub fn with_action_callback(mut self, callback: Option<MenuActionCallback>) -> Self {
        self.on_action = callback;
        self
    }
}

impl RenderOnce for RecentReportRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let item = self.item;
        let report_id_click = item.report_id.clone();
        let report_id_copy = item.report_id.clone();
        let speaker_for_lineup = item.speaker.clone();
        let platform_id_for_settings = item.speaker.source.clone();
        let adjust_label = item.context_adjust_speaker_title();
        let platform_default_label = item.context_platform_default_title();

        let cb_click = self.on_action.clone();
        let cb_menu = self.on_action.clone();

        let row_bg = if self.keyboard_selected {
            cx.theme().foreground.opacity(Opacity::SELECTED)
        } else {
            cx.theme().transparent
        };
        let hover_bg = cx.theme().foreground.opacity(Opacity::HOVER);
        let active_bg = cx.theme().foreground.opacity(Opacity::PRESSED);

        let row_element = h_flex()
            .id(ElementId::Name(item.ax_identifier().into()))
            .w_full()
            .min_h(px(Size::HIT_MIN))
            .px(Space::xs())
            .py(Space::xxs())
            .gap(Space::xs())
            .items_center()
            .rounded(Radius::base())
            .bg(row_bg)
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, window, cx| {
                if let Some(cb) = &cb_click {
                    cb(
                        MenuPanelAction::ReplayReport {
                            report_id: report_id_click.clone(),
                        },
                        window,
                        cx,
                    );
                }
            })
            .child(BrandTile::platform(
                &item.speaker.source,
                TileSize::Inline20,
            ))
            .child(
                div()
                    .text_size(Font::EMPHASIS.size())
                    .font_weight(Font::EMPHASIS.weight)
                    .text_color(cx.theme().foreground)
                    .flex_shrink_0()
                    .child(item.speaker_display_name.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(Font::BODY.size())
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(item.title.clone()),
            )
            .child(
                div()
                    .id(ElementId::Name(item.time_ax_identifier().into()))
                    .flex_shrink_0()
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .child(item.relative_time_label.clone()),
            );

        row_element.context_menu(move |menu, _window, _cx| {
            let cb_copy = cb_menu.clone();
            let cb_adjust = cb_menu.clone();
            let cb_platform = cb_menu.clone();
            let rid = report_id_copy.clone();
            let spk = speaker_for_lineup.clone();
            let pid = platform_id_for_settings.clone();

            menu.item(
                PopupMenuItem::new("复制原文").on_click(move |_, window, cx| {
                    if let Some(cb) = &cb_copy {
                        cb(
                            MenuPanelAction::CopyReportText {
                                report_id: rid.clone(),
                            },
                            window,
                            cx,
                        );
                    }
                }),
            )
            .item(PopupMenuItem::separator())
            .item(
                PopupMenuItem::new(adjust_label.clone()).on_click(move |_, window, cx| {
                    if let Some(cb) = &cb_adjust {
                        cb(
                            MenuPanelAction::AdjustSpeakerInLineup {
                                speaker: spk.clone(),
                            },
                            window,
                            cx,
                        );
                    }
                }),
            )
            .item(
                PopupMenuItem::new(platform_default_label.clone()).on_click(
                    move |_, window, cx| {
                        if let Some(cb) = &cb_platform {
                            cb(
                                MenuPanelAction::OpenPlatformDefaultInSettings {
                                    platform_id: pid.clone(),
                                },
                                window,
                                cx,
                            );
                        }
                    },
                ),
            )
        })
    }
}

#[derive(IntoElement)]
pub struct EmptyStateCard {
    state: MenuEmptyState,
    on_action: Option<MenuActionCallback>,
}

impl EmptyStateCard {
    pub fn new(state: MenuEmptyState) -> Self {
        Self {
            state,
            on_action: None,
        }
    }

    pub fn with_action_callback(mut self, callback: Option<MenuActionCallback>) -> Self {
        self.on_action = callback;
        self
    }
}

impl RenderOnce for EmptyStateCard {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        let cb = self.on_action.clone();
        let action_title = self.state.action.clone();
        let svg_doc = empty_state_symbol_svg(&self.state.symbol);

        Empty::new()
            .p(Space::md())
            .gap(Space::sm())
            .rounded(Radius::lg())
            .bg(Surface::card(mode))
            .header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new()
                            .with_variant(EmptyMediaVariant::Icon)
                            .child(KitIcon::default().data(svg_doc.as_bytes()).size(px(16.0))),
                    )
                    .title(EmptyTitle::new().child(self.state.title.clone()))
                    .description(EmptyDescription::new().child(self.state.detail.clone())),
            )
            .content(
                EmptyContent::new().child(
                    Button::new("sonori-menu-empty-action")
                        .accessibility_id("sonori.menu.emptyAction")
                        .small()
                        .secondary()
                        .label(action_title)
                        .on_click(move |_, window, cx| {
                            if let Some(cb) = &cb {
                                cb(MenuPanelAction::OpenSourcesSettings, window, cx);
                            }
                        }),
                ),
            )
    }
}

fn empty_state_symbol_svg(symbol: &str) -> &'static str {
    match symbol {
        "dot.radiowaves.left.and.right" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="2" fill="currentColor"/><path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.5 5.5a9 9 0 0 0 0 13M18.5 5.5a9 9 0 0 1 0 13"/></svg>"#
        }
        _ => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M3 13h5l2 3h4l2-3h5v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-6z"/><path d="M3 13l2.5-7.5A2 2 0 0 1 7.4 4h9.2a2 2 0 0 1 1.9 1.5L21 13"/></svg>"#
        }
    }
}

#[derive(IntoElement)]
pub struct ShellMenuItemRow {
    id: SharedString,
    ax_id: SharedString,
    title: SharedString,
    shortcut_hint: SharedString,
    checked: Option<bool>,
    action: MenuPanelAction,
    on_action: Option<MenuActionCallback>,
}

impl ShellMenuItemRow {
    pub fn new(
        id: impl Into<SharedString>,
        ax_id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        shortcut_hint: impl Into<SharedString>,
        checked: Option<bool>,
        action: MenuPanelAction,
    ) -> Self {
        Self {
            id: id.into(),
            ax_id: ax_id.into(),
            title: title.into(),
            shortcut_hint: shortcut_hint.into(),
            checked,
            action,
            on_action: None,
        }
    }

    pub fn with_action_callback(mut self, callback: Option<MenuActionCallback>) -> Self {
        self.on_action = callback;
        self
    }
}

impl RenderOnce for ShellMenuItemRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hover_bg = cx.theme().foreground.opacity(Opacity::HOVER);
        let active_bg = cx.theme().foreground.opacity(Opacity::PRESSED);
        let cb = self.on_action.clone();
        let action = self.action;
        let is_checked = self.checked.unwrap_or(false);

        h_flex()
            .id(ElementId::Name(self.id))
            .w_full()
            .h(px(Size::ROW_COMPACT))
            .px(Space::xs())
            .items_center()
            .justify_between()
            .rounded(Radius::base())
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                if let Some(cb) = &cb {
                    cb(action.clone(), window, cx);
                }
            })
            .child(
                h_flex()
                    .items_center()
                    .gap(Space::xs())
                    .child(
                        div()
                            .id(ElementId::Name(self.ax_id))
                            .text_size(Font::BODY.size())
                            .text_color(cx.theme().foreground)
                            .child(self.title),
                    )
                    .when(is_checked, |this| {
                        this.child(
                            div()
                                .text_size(Font::META.size())
                                .text_color(cx.theme().primary)
                                .child("✓"),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .child(self.shortcut_hint),
            )
    }
}

#[derive(IntoElement)]
pub struct MenuBarPanelElement {
    pub snapshot: MenuBarPanelSnapshot,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
    top_focus_handle: Option<FocusHandle>,
    on_action: Option<MenuActionCallback>,
}

impl MenuBarPanelElement {
    pub fn new(snapshot: MenuBarPanelSnapshot) -> Self {
        Self {
            snapshot,
            reduce_motion: false,
            elapsed_secs: 0.0,
            top_focus_handle: None,
            on_action: None,
        }
    }

    pub const fn reduce_motion(mut self, reduce_motion: bool) -> Self {
        self.reduce_motion = reduce_motion;
        self
    }

    pub const fn at_time(mut self, elapsed_secs: f32) -> Self {
        self.elapsed_secs = elapsed_secs;
        self
    }

    pub fn track_top_focus(mut self, focus_handle: &FocusHandle) -> Self {
        self.top_focus_handle = Some(focus_handle.clone());
        self
    }

    pub fn on_action(
        mut self,
        handler: impl Fn(MenuPanelAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_action = Some(Rc::new(handler));
        self
    }

    pub fn with_action_callback(mut self, callback: Option<MenuActionCallback>) -> Self {
        self.on_action = callback;
        self
    }
}

impl RenderOnce for MenuBarPanelElement {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        let border_color = cx.theme().foreground.opacity(Opacity::BORDER);
        let on_action = self.on_action.clone();

        let pending_badge = self.snapshot.pending_badge_text();
        let headline = self.snapshot.core.status.headline.clone();
        let phase_dot = PhaseDot::new(self.snapshot.indicator)
            .reduce_motion(self.reduce_motion)
            .at_time(self.elapsed_secs);

        let top_status_bar = h_flex()
            .id("sonori-menu-top-status")
            .w_full()
            .items_center()
            .gap(Space::xs())
            .when_some(self.top_focus_handle.as_ref(), |this, fh| {
                this.track_focus(fh)
            })
            .child(phase_dot)
            .child(
                div()
                    .id(AxIdentifier::MENU_PHASE)
                    .text_size(Font::HEADLINE.size())
                    .font_weight(Font::HEADLINE.weight)
                    .text_color(cx.theme().foreground)
                    .child(headline),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("sonori.menu.pending")
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .child(pending_badge),
            );

        let cb_manage_personas = on_action.clone();
        let persona_section = v_flex()
            .w_full()
            .gap(Space::xs())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .font_weight(Font::EMPHASIS.weight)
                            .text_color(cx.theme().muted_foreground)
                            .child("全局人设"),
                    )
                    .child(
                        Button::new("sonori-menu-manage-personas")
                            .accessibility_id(AxIdentifier::PERSONA_SETTINGS)
                            .xsmall()
                            .link()
                            .label("管理…")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_manage_personas {
                                    cb(MenuPanelAction::ManagePersonas, window, cx);
                                }
                            }),
                    ),
            )
            .child(
                PersonaChips::new(
                    self.snapshot.global_persona_id.clone(),
                    self.snapshot.personas.clone(),
                )
                .with_action_callback(on_action.clone()),
            );

        let selected_report_id = self.snapshot.core.selected_report_id.clone();
        let recent_focused = self.snapshot.recent_focused;
        let recent_section = if let Some(empty) = self.snapshot.core.empty_state.clone() {
            EmptyStateCard::new(empty)
                .with_action_callback(on_action.clone())
                .into_any_element()
        } else {
            v_flex()
                .id("sonori-menu-recent-list")
                .w_full()
                .gap(Space::xxs())
                .child(
                    div()
                        .text_size(Font::META.size())
                        .font_weight(Font::EMPHASIS.weight)
                        .text_color(cx.theme().muted_foreground)
                        .pb(Space::xxs())
                        .child("最近播报"),
                )
                .children(self.snapshot.recent_reports.iter().take(3).cloned().map(
                    |item| {
                        let is_selected = recent_focused
                            && selected_report_id.as_deref() == Some(item.report_id.as_str());
                        RecentReportRow::new(item, is_selected)
                            .with_action_callback(on_action.clone())
                    },
                ))
                .into_any_element()
        };

        let cb_lineup = on_action.clone();
        let cb_settings = on_action.clone();

        let shortcut_buttons_row = h_flex()
            .w_full()
            .items_center()
            .gap(Space::xs())
            .child(
                div().flex_1().child(
                    Button::new("sonori-menu-open-lineup")
                        .accessibility_id("sonori.menu.lineup")
                        .accessibility_label("阵容")
                        .small()
                        .secondary()
                        .w_full()
                        .label("阵容 ⌘L")
                        .on_click(move |_, window, cx| {
                            if let Some(cb) = &cb_lineup {
                                cb(MenuPanelAction::OpenLineupWindow, window, cx);
                            }
                        }),
                ),
            )
            .child(
                div().flex_1().child(
                    Button::new("sonori-menu-open-settings")
                        .accessibility_id("sonori.menu.settings")
                        .accessibility_label("设置")
                        .small()
                        .secondary()
                        .w_full()
                        .label("设置 ⌘,")
                        .on_click(move |_, window, cx| {
                            if let Some(cb) = &cb_settings {
                                cb(MenuPanelAction::OpenSettingsWindow, window, cx);
                            }
                        }),
                ),
            );

        let is_manual_dnd = self.snapshot.is_manual_dnd;
        let notice = self.snapshot.action_notice.clone();

        v_flex()
            .id(ShellWindowId::MenuPanelPreview.ax_identifier())
            .w(px(Size::MENU_WIDTH))
            .p(Space::md())
            .gap(Space::md())
            .rounded(Radius::xl())
            .bg(Surface::canvas(mode))
            .border_1()
            .border_color(border_color)
            .text_color(cx.theme().foreground)
            .child(top_status_bar)
            .child(
                NowPlayingStack::new(self.snapshot.clone())
                    .with_action_callback(on_action.clone()),
            )
            .child(persona_section)
            .child(Separator::horizontal().color(border_color))
            .child(recent_section)
            .when_some(notice, |this, msg| {
                this.child(
                    div()
                        .id("sonori-menu-action-notice")
                        .w_full()
                        .px(Space::xs())
                        .py(Space::xxs())
                        .rounded(Radius::sm())
                        .bg(Surface::caution(mode).opacity(0.16))
                        .text_size(Font::META.size())
                        .text_color(Surface::caution(mode))
                        .child(msg),
                )
            })
            .child(Separator::horizontal().color(border_color))
            .child(shortcut_buttons_row)
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xxs())
                    .child(
                        ShellMenuItemRow::new(
                            "sonori-menu-row-quiet",
                            AxIdentifier::PANEL_QUIET,
                            "勿扰",
                            "⇧⌘D",
                            Some(is_manual_dnd),
                            MenuPanelAction::ToggleManualDoNotDisturb,
                        )
                        .with_action_callback(on_action.clone()),
                    )
                    .child(
                        ShellMenuItemRow::new(
                            "sonori-menu-row-quit",
                            AxIdentifier::PANEL_QUIT,
                            "退出",
                            "⌘Q",
                            None,
                            MenuPanelAction::QuitApplication,
                        )
                        .with_action_callback(on_action),
                    ),
            )
    }
}

pub struct MenuBarPanelView {
    pub snapshot: MenuBarPanelSnapshot,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
    has_become_active: bool,
    top_status_focus: FocusHandle,
    recent_focus: FocusHandle,
    on_action: Option<MenuActionCallback>,
    _activation_sub: Subscription,
}

impl MenuBarPanelView {
    pub const KEY_CONTEXT: &'static str = "SonoriMenuBarPanel";

    pub fn new(
        snapshot: MenuBarPanelSnapshot,
        on_action: Option<MenuActionCallback>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let top_status_focus = cx.focus_handle();
        let recent_focus = cx.focus_handle();
        window.focus(&top_status_focus, cx);
        let has_become_active = window.is_window_active();
        let activation_sub = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.has_become_active = true;
            } else if this.has_become_active {
                this.dispatch(MenuPanelAction::DismissPopup, window, cx);
                window.remove_window();
            }
        });
        Self {
            snapshot,
            reduce_motion: false,
            elapsed_secs: 0.0,
            has_become_active,
            top_status_focus,
            recent_focus,
            on_action,
            _activation_sub: activation_sub,
        }
    }

    pub fn update_snapshot(&mut self, snapshot: MenuBarPanelSnapshot, cx: &mut Context<Self>) {
        self.snapshot = snapshot;
        cx.notify();
    }

    pub fn focus_top_status(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.top_status_focus, cx);
    }

    fn dispatch(&mut self, action: MenuPanelAction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = &self.on_action {
            let cb = cb.clone();
            cb(action, window, cx);
        }
        cx.notify();
    }
}

impl Focusable for MenuBarPanelView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.top_status_focus.clone()
    }
}

impl Render for MenuBarPanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let mut snapshot = self.snapshot.clone();
        snapshot.recent_focused =
            self.recent_focus.is_focused(window) || self.snapshot.recent_focused;

        let callback = self.on_action.clone();

        div()
            .key_context(Self::KEY_CONTEXT)
            .track_focus(&self.recent_focus)
            .on_action(cx.listener(|this, _: &MoveRecentUp, window, cx| {
                this.snapshot.recent_focused = true;
                this.dispatch(MenuPanelAction::MoveRecentCursor { delta: -1 }, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveRecentDown, window, cx| {
                this.snapshot.recent_focused = true;
                this.dispatch(MenuPanelAction::MoveRecentCursor { delta: 1 }, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ReplaySelectedReport, window, cx| {
                this.dispatch(MenuPanelAction::ReplayCursorSelection, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CopySelectedReport, window, cx| {
                this.dispatch(MenuPanelAction::CopyCursorSelection, window, cx);
            }))
            .on_action(cx.listener(|this, _: &DismissMenuPanel, window, cx| {
                this.dispatch(MenuPanelAction::DismissPopup, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenLineupFromMenu, window, cx| {
                this.dispatch(MenuPanelAction::OpenLineupWindow, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettingsFromMenu, window, cx| {
                this.dispatch(MenuPanelAction::OpenSettingsWindow, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMenuQuiet, window, cx| {
                this.dispatch(MenuPanelAction::ToggleManualDoNotDisturb, window, cx);
            }))
            .on_action(cx.listener(|this, _: &QuitSonori, window, cx| {
                this.dispatch(MenuPanelAction::QuitApplication, window, cx);
            }))
            .child(
                MenuBarPanelElement::new(snapshot)
                    .reduce_motion(self.reduce_motion)
                    .at_time(self.elapsed_secs)
                    .track_top_focus(&self.top_status_focus)
                    .with_action_callback(callback),
            )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsulePanelModel {
    pub is_visible: bool,
    pub indicator: PlaybackIndicator,
    pub source_platform: String,
    pub speaker_name: String,
    pub text: String,
    pub trailing_note: Option<String>,
    pub generation: GenerationId,
}

impl CapsulePanelModel {
    pub fn from_state(
        is_visible: bool,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        source_platform: impl Into<String>,
        trailing_note: Option<String>,
        generation: GenerationId,
    ) -> Self {
        Self {
            is_visible,
            indicator: PlaybackIndicator {
                motion: IndicatorMotion::Dots,
                tint: IndicatorTint::Active,
            },
            source_platform: source_platform.into(),
            speaker_name: speaker_title.into(),
            text: text.into(),
            trailing_note,
            generation,
        }
    }

    pub fn inline_summary_line(&self) -> String {
        let spk = self.speaker_name.trim();
        let body = self.text.trim();
        if spk.is_empty() {
            body.to_string()
        } else if body.is_empty() {
            spk.to_string()
        } else {
            format!("{spk}  {body}")
        }
    }
}

#[derive(IntoElement)]
pub struct CapsulePanelElement {
    pub model: CapsulePanelModel,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
    on_close: Option<Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>>,
}

impl CapsulePanelElement {
    pub fn new(model: CapsulePanelModel) -> Self {
        Self {
            model,
            reduce_motion: false,
            elapsed_secs: 0.0,
            on_close: None,
        }
    }

    pub const fn reduce_motion(mut self, reduce_motion: bool) -> Self {
        self.reduce_motion = reduce_motion;
        self
    }

    pub const fn at_time(mut self, elapsed_secs: f32) -> Self {
        self.elapsed_secs = elapsed_secs;
        self
    }

    pub fn on_close(
        mut self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CapsulePanelElement {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        let border_color = cx.theme().foreground.opacity(Opacity::BORDER);
        let inline_line = self.model.inline_summary_line();
        let trailing_note = self.model.trailing_note.clone();
        let on_close = self.on_close.clone();

        h_flex()
            .id("sonori.capsule")
            .w(px(Size::CAPSULE_WIDTH))
            .h(px(Size::CAPSULE_HEIGHT))
            .px(Space::md())
            .gap(Space::sm())
            .items_center()
            .rounded(Radius::xl())
            .bg(Surface::card(mode))
            .border_1()
            .border_color(border_color)
            .child(
                PhaseDot::new(self.model.indicator)
                    .reduce_motion(self.reduce_motion)
                    .at_time(self.elapsed_secs),
            )
            .child(BrandTile::platform(
                &self.model.source_platform,
                TileSize::Inline20,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(Font::BODY.size())
                    .text_color(cx.theme().foreground)
                    .truncate()
                    .child(inline_line),
            )
            .when_some(trailing_note, |this, note| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .text_size(Font::META.size())
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .child(note),
                )
            })
            .child(
                div()
                    .id("sonori.capsule.close")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(20.0))
                    .rounded(Radius::sm())
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .hover(|s| s.bg( rgb(0x888888).opacity(Opacity::HOVER) ))
                    .cursor_pointer()
                    .on_mouse_down(gpui_kit::MouseButton::Left, move |ev, window, cx| {
                        if let Some(cb) = &on_close {
                            cb(ev, window, cx);
                        }
                    })
                    .child("✕"),
            )
    }
}

pub struct CapsulePanelView {
    pub model: CapsulePanelModel,
    pub reduce_motion: bool,
    pub elapsed_secs: f32,
    on_dismiss: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl CapsulePanelView {
    pub fn new(
        model: CapsulePanelModel,
        on_dismiss: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    ) -> Self {
        Self {
            model,
            reduce_motion: false,
            elapsed_secs: 0.0,
            on_dismiss,
        }
    }

    pub fn update_model(&mut self, model: CapsulePanelModel, cx: &mut Context<Self>) {
        self.model = model;
        cx.notify();
    }
}

impl Render for CapsulePanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);
        let on_dismiss = self.on_dismiss.clone();

        CapsulePanelElement::new(self.model.clone())
            .reduce_motion(self.reduce_motion)
            .at_time(self.elapsed_secs)
            .on_close(move |_, window, cx| {
                if let Some(cb) = &on_dismiss {
                    cb(window, cx);
                }
            })
    }
}

pub struct TrayMount {
    tray: gpui_tray::Tray,
    last_state: MenuBarState,
    last_pending: usize,
    visible: bool,
}

impl TrayMount {
    pub fn format_tray_title(pending_count: usize) -> Option<String> {
        if pending_count > 0 {
            Some(pending_count.to_string())
        } else {
            None
        }
    }

    pub fn install(
        initial_state: MenuBarState,
        pending_count: usize,
        visible: bool,
        on_toggle_popup: impl Fn(&mut App) + 'static,
        cx: &mut App,
    ) -> gpui_tray::Result<Self> {
        let icon = SuzuGlyph::tray_icon(initial_state)?;
        let tooltip = initial_state.accessibility_value(pending_count);
        let mut builder = gpui_tray::Tray::builder()
            .icon(icon)
            .tooltip(tooltip)
            .visible(visible)
            .on_activate_with(move |_, cx| {
                on_toggle_popup(cx);
            });
        if let Some(title) = Self::format_tray_title(pending_count) {
            builder = builder.title(title);
        }
        let tray = builder.build(cx)?;
        Ok(Self {
            tray,
            last_state: initial_state,
            last_pending: pending_count,
            visible,
        })
    }

    pub fn sync(
        &mut self,
        state: MenuBarState,
        pending_count: usize,
        visible: bool,
        cx: &mut App,
    ) -> gpui_tray::Result<()> {
        if self.last_state != state {
            let icon = SuzuGlyph::tray_icon(state)?;
            self.tray.set_icon(icon, cx)?;
            self.last_state = state;
        }
        if self.last_pending != pending_count || self.last_state == state {
            self.tray
                .set_title(Self::format_tray_title(pending_count), cx)?;
            self.tray
                .set_tooltip(Some(state.accessibility_value(pending_count)), cx)?;
            self.last_pending = pending_count;
        }
        if self.visible != visible {
            self.tray.set_visible(visible, cx)?;
            self.visible = visible;
        }
        Ok(())
    }
}

pub struct MenuBarPopupController {
    window_handle: Option<AnyWindowHandle>,
    view: Option<Entity<MenuBarPanelView>>,
}

impl Default for MenuBarPopupController {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuBarPopupController {
    pub const DEFAULT_HEIGHT_PT: f32 = 460.0;
    pub const TOP_BAR_OFFSET_PT: f32 = 28.0;
    pub const RIGHT_MARGIN_PT: f32 = 16.0;

    pub const fn new() -> Self {
        Self {
            window_handle: None,
            view: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.window_handle.is_some()
    }

    pub fn popup_window_options(anchor: Option<Point<Pixels>>, cx: &App) -> WindowOptions {
        let size = gpui_kit::size(px(Size::MENU_WIDTH), px(Self::DEFAULT_HEIGHT_PT));
        let bounds = match anchor {
            Some(origin) => Bounds::new(origin, size),
            None => {
                if let Some(display) = cx.primary_display() {
                    let db = display.bounds();
                    let origin = Point::new(
                        db.origin.x + db.size.width
                            - px(Size::MENU_WIDTH)
                            - px(Self::RIGHT_MARGIN_PT),
                        db.origin.y + px(Self::TOP_BAR_OFFSET_PT),
                    );
                    Bounds::new(origin, size)
                } else {
                    Bounds::new(Point::new(px(0.0), px(Self::TOP_BAR_OFFSET_PT)), size)
                }
            }
        };

        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: true,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            tabbing_identifier: None,
            ..Default::default()
        }
    }

    pub fn dismiss(&mut self, cx: &mut App) -> bool {
        self.view = None;
        if let Some(handle) = self.window_handle.take() {
            if handle
                .update(cx, |_, window, _| {
                    window.remove_window();
                })
                .is_err()
            {
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                });
            }
            true
        } else {
            false
        }
    }

    pub fn toggle(
        &mut self,
        snapshot: MenuBarPanelSnapshot,
        anchor: Option<Point<Pixels>>,
        on_action: Option<MenuActionCallback>,
        cx: &mut App,
    ) -> gpui_kit::Result<bool> {
        if self.is_open() {
            self.dismiss(cx);
            return Ok(false);
        }
        let options = Self::popup_window_options(anchor, cx);
        let (handle, view) = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| MenuBarPanelView::new(snapshot, on_action, window, cx))
        })?;
        self.window_handle = Some(handle);
        self.view = Some(view);
        Ok(true)
    }

    pub fn sync_snapshot(&mut self, snapshot: MenuBarPanelSnapshot, cx: &mut App) {
        if let Some(handle) = self.window_handle {
            let view = self.view.clone();
            let snap_now = snapshot.clone();
            let res = handle.update(cx, |_, _, cx| {
                if let Some(v) = &view {
                    v.update(cx, |this, cx| {
                        this.update_snapshot(snap_now, cx);
                    });
                }
            });
            if res.is_err() {
                let view = self.view.clone();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, _, cx| {
                        if let Some(v) = &view {
                            v.update(cx, |this, cx| {
                                this.update_snapshot(snapshot, cx);
                            });
                        }
                    });
                });
            }
        }
    }
}

pub struct CapsuleWindowController {
    window_handle: Option<AnyWindowHandle>,
    view: Option<Entity<CapsulePanelView>>,
    active_generation: GenerationId,
    _dismiss_task: Option<Task<()>>,
}

impl Default for CapsuleWindowController {
    fn default() -> Self {
        Self::new()
    }
}

impl CapsuleWindowController {
    pub const AUTO_DISMISS_DURATION: Duration = Duration::from_secs(4);

    pub const fn new() -> Self {
        Self {
            window_handle: None,
            view: None,
            active_generation: GenerationId(0),
            _dismiss_task: None,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.window_handle.is_some()
    }

    pub fn active_generation(&self) -> GenerationId {
        self.active_generation
    }

    pub fn capsule_window_options(cx: &App) -> WindowOptions {
        let size = gpui_kit::size(px(Size::CAPSULE_WIDTH), px(Size::CAPSULE_HEIGHT));
        let bounds = if let Some(display) = cx.primary_display() {
            let db = display.bounds();
            let x = db.origin.x + (db.size.width - px(Size::CAPSULE_WIDTH)) * 0.5;
            let y = db.origin.y + px(Size::CAPSULE_TOP);
            Bounds::new(Point::new(x, y), size)
        } else {
            Bounds::new(Point::new(px(200.0), px(Size::CAPSULE_TOP)), size)
        };

        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            tabbing_identifier: None,
            ..Default::default()
        }
    }

    pub fn hide(&mut self, cx: &mut App) -> bool {
        self._dismiss_task = None;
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

    pub fn show_for_4_seconds(
        &mut self,
        mut model: CapsulePanelModel,
        manual_dnd: bool,
        cx: &mut App,
    ) -> gpui_kit::Result<GenerationId> {
        let next_gen = GenerationId(self.active_generation.0.saturating_add(1));
        self.active_generation = next_gen;
        model.generation = next_gen;

        if manual_dnd || !model.is_visible {
            self.hide(cx);
            return Ok(next_gen);
        }

        if let Some(existing_view) = &self.view {
            existing_view.update(cx, |this, cx| {
                this.update_model(model, cx);
            });
        } else {
            let options = Self::capsule_window_options(cx);
            let (handle, view) = gpui_kit::open_window(options, cx, move |_window, cx| {
                let on_dismiss: Rc<dyn Fn(&mut Window, &mut App)> =
                    Rc::new(|window, _cx| window.remove_window());
                cx.new(|_| CapsulePanelView::new(model, Some(on_dismiss)))
            })?;
            self.window_handle = Some(handle);
            self.view = Some(view);
        }

        let handle_for_timer = self.window_handle;
        self._dismiss_task = Some(cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Self::AUTO_DISMISS_DURATION)
                .await;
            if let Some(h) = handle_for_timer {
                let _ = cx.update(|cx| {
                    let _ = h.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                });
            }
        }));

        Ok(next_gen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_recent_items() -> Vec<RecentReportItem> {
        vec![
            RecentReportItem {
                report_id: "rep-1".to_string(),
                speaker: SpeakerIdentity {
                    source: "codex".to_string(),
                    session_id: "project:sonori".to_string(),
                },
                speaker_display_name: "Codex · sonori".to_string(),
                platform_display_name: "Codex".to_string(),
                title: "完成菜单栏面板重构".to_string(),
                full_text: "完成菜单栏面板重构并通过全部测试。".to_string(),
                relative_time_label: "刚刚".to_string(),
            },
            RecentReportItem {
                report_id: "rep-2".to_string(),
                speaker: SpeakerIdentity {
                    source: "claude-code".to_string(),
                    session_id: "project:agent-fleet".to_string(),
                },
                speaker_display_name: "Claude Code · agent-fleet".to_string(),
                platform_display_name: "Claude Code".to_string(),
                title: "修复钥匙串读取超时".to_string(),
                full_text: "修复钥匙串读取超时，增加熔断保护。".to_string(),
                relative_time_label: "2 分钟前".to_string(),
            },
            RecentReportItem {
                report_id: "rep-3".to_string(),
                speaker: SpeakerIdentity {
                    source: "antigravity".to_string(),
                    session_id: "project:sonori".to_string(),
                },
                speaker_display_name: "Antigravity · sonori".to_string(),
                platform_display_name: "Antigravity".to_string(),
                title: "对齐黄金向量".to_string(),
                full_text: "对齐 265 条跨模块黄金向量。".to_string(),
                relative_time_label: "8 分钟前".to_string(),
            },
        ]
    }

    #[test]
    fn phase_dot_and_playback_indicator_cover_all_phases_and_reduce_motion() {
        let idle = PlaybackIndicator::from_phase(&PlaybackPhase::Idle, &QuietMode::Off, 0);
        assert_eq!(idle.motion, IndicatorMotion::Breathe);
        assert_eq!(idle.tint, IndicatorTint::Neutral);
        assert_eq!(idle.with_reduce_motion(true).motion, IndicatorMotion::Still);

        let pending = PlaybackIndicator::from_phase(&PlaybackPhase::Idle, &QuietMode::Off, 2);
        assert_eq!(pending.motion, IndicatorMotion::Pulse);
        assert_eq!(pending.tint, IndicatorTint::Pending);

        let preparing = PlaybackIndicator::from_phase(
            &PlaybackPhase::Preparing {
                report_id: "r1".to_string(),
                generation: GenerationId(1),
            },
            &QuietMode::Off,
            0,
        );
        assert_eq!(preparing.motion, IndicatorMotion::Pulse);
        assert_eq!(preparing.tint, IndicatorTint::Pending);

        let speaking = PlaybackIndicator::from_phase(
            &PlaybackPhase::Speaking {
                report_id: "r1".to_string(),
                generation: GenerationId(1),
            },
            &QuietMode::Off,
            0,
        );
        assert_eq!(speaking.motion, IndicatorMotion::Dots);
        assert_eq!(speaking.tint, IndicatorTint::Active);

        let paused = PlaybackIndicator::from_phase(
            &PlaybackPhase::Paused { pending_count: 1 },
            &QuietMode::Off,
            1,
        );
        assert_eq!(paused.motion, IndicatorMotion::Still);
        assert_eq!(paused.tint, IndicatorTint::Attention);

        let failed = PlaybackIndicator::from_phase(
            &PlaybackPhase::Failed {
                report_id: "r1".to_string(),
                reason_code: "transport".to_string(),
            },
            &QuietMode::Off,
            0,
        );
        assert_eq!(failed.motion, IndicatorMotion::Still);
        assert_eq!(failed.tint, IndicatorTint::Failure);

        let quiet_override =
            PlaybackIndicator::from_phase(&PlaybackPhase::Idle, &QuietMode::Manual, 0);
        assert_eq!(quiet_override.motion, IndicatorMotion::Still);
        assert_eq!(quiet_override.tint, IndicatorTint::Attention);

        let dot_breathe = PhaseDot::new(idle).at_time(1.2);
        assert!(dot_breathe.breathe_opacity() > Motion::BREATHE_FLOOR);
        assert_eq!(
            PhaseDot::new(idle)
                .reduce_motion(true)
                .at_time(1.2)
                .breathe_opacity(),
            1.0
        );

        let dot_speaking = PhaseDot::new(speaking).at_time(0.95);
        assert!(dot_speaking.bead_lift(0) < 0.0);
        assert_eq!(
            PhaseDot::new(speaking)
                .reduce_motion(true)
                .at_time(0.95)
                .bead_lift(0),
            0.0
        );
    }

    #[test]
    fn menu_bar_panel_snapshot_projects_speaking_paused_failed_quiet_and_empty_states() {
        let shell = UiShellProjection::default();
        let recent = sample_recent_items();

        let speaking_input = PanelStatusInput {
            reading: true,
            phase: PlaybackPhase::Speaking {
                report_id: "rep-1".to_string(),
                generation: GenerationId(3),
            },
            playing_voice_label: Some("撒娇少女 · 晓晓".to_string()),
            failure_message: None,
            failure_report_id: None,
            is_paused: false,
            pending: 2,
            quiet: QuietMode::Off,
            quiet_until_hour: None,
            now_secs: 1_700_000_000,
        };
        let np = NowPlayingDisplay {
            report_id: "rep-1".to_string(),
            speaker: recent[0].speaker.clone(),
            speaker_display_name: "Codex · sonori".to_string(),
            persona_name: Some("撒娇少女".to_string()),
            voice_name: "晓晓".to_string(),
            text: "完成菜单栏面板重构并通过全部测试。".to_string(),
        };
        assert_eq!(np.voice_subtitle(), "撒娇少女 · 晓晓");

        let snap_speaking = MenuBarPanelSnapshot::from_shell(
            &shell,
            &speaking_input,
            Some(np),
            recent.clone(),
            false,
            None,
        );
        assert_eq!(snap_speaking.core.status.headline, "正在播报");
        assert_eq!(snap_speaking.pending_badge_text(), "待播 2 条");
        assert!(snap_speaking.shows_clear_pending_bar());
        assert!(snap_speaking.can_skip());
        assert_eq!(snap_speaking.pause_button_title(), "暂停");
        assert_eq!(snap_speaking.tray_bell_state(), MenuBarState::Speaking);
        assert_eq!(snap_speaking.recent_reports.len(), 3);
        assert!(snap_speaking.core.empty_state.is_none());

        let failed_input = PanelStatusInput {
            reading: false,
            phase: PlaybackPhase::Failed {
                report_id: "rep-fail-9".to_string(),
                reason_code: "timedOut".to_string(),
            },
            playing_voice_label: None,
            failure_message: Some("语音连接超时".to_string()),
            failure_report_id: Some("rep-fail-9".to_string()),
            is_paused: false,
            pending: 0,
            quiet: QuietMode::Off,
            quiet_until_hour: None,
            now_secs: 1_700_000_000,
        };
        let snap_failed =
            MenuBarPanelSnapshot::from_shell(&shell, &failed_input, None, Vec::new(), false, None);
        assert_eq!(snap_failed.core.status.headline, "播放失败");
        assert_eq!(
            snap_failed.core.status.retry_report_id.as_deref(),
            Some("rep-fail-9")
        );
        assert_eq!(snap_failed.pending_badge_text(), "没有待播");
        assert!(!snap_failed.can_skip());
        assert!(snap_failed.core.empty_state.is_some());
    }

    #[test]
    fn apply_menu_panel_action_reduces_playback_persona_cursor_context_and_window_transitions() {
        let mut shell = UiShellProjection::default();
        let recent = sample_recent_items();

        let pause_out = shell.apply_menu_panel_action(MenuPanelAction::TogglePause, &recent);
        assert_eq!(pause_out.intents, vec![UserIntent::TogglePause]);
        assert_eq!(
            pause_out.host_transitions,
            vec![HostTransition::TriggerShortcut {
                shortcut: ShellShortcut::PlaybackTogglePause
            }]
        );

        let skip_out = shell.apply_menu_panel_action(MenuPanelAction::SkipCurrent, &recent);
        assert_eq!(skip_out.intents, vec![UserIntent::SkipPlayback]);

        let mute_on =
            shell.apply_menu_panel_action(MenuPanelAction::ToggleMute15m { now_secs: 100 }, &recent);
        assert_eq!(
            mute_on.intents,
            vec![UserIntent::ToggleQuiet { enabled: true }]
        );
        let mute_off =
            shell.apply_menu_panel_action(MenuPanelAction::ToggleMute15m { now_secs: 120 }, &recent);
        assert_eq!(
            mute_off.intents,
            vec![UserIntent::ToggleQuiet { enabled: false }]
        );

        let persona_out = shell.apply_menu_panel_action(
            MenuPanelAction::SelectGlobalPersona {
                persona_id: Some("sajiao".to_string()),
            },
            &recent,
        );
        assert_eq!(
            shell.settings_state.personas.global_persona_id.as_deref(),
            Some("sajiao")
        );
        assert_eq!(
            persona_out.intents,
            vec![UserIntent::SetGlobalPersona {
                persona_id: Some("sajiao".to_string())
            }]
        );

        let persona_std = shell.apply_menu_panel_action(
            MenuPanelAction::SelectGlobalPersona { persona_id: None },
            &recent,
        );
        assert_eq!(shell.settings_state.personas.global_persona_id, None);
        assert_eq!(
            persona_std.intents,
            vec![UserIntent::SetGlobalPersona { persona_id: None }]
        );

        let manage_personas =
            shell.apply_menu_panel_action(MenuPanelAction::ManagePersonas, &recent);
        assert_eq!(shell.active_settings_panel, SettingsPanelId::Personas);
        assert_eq!(manage_personas.popup_open, Some(false));
        assert!(manage_personas
            .host_transitions
            .contains(&HostTransition::CloseWindow {
                window: ShellWindowId::MenuPanelPreview
            }));
        assert!(manage_personas
            .host_transitions
            .contains(&HostTransition::OpenWindow {
                window: ShellWindowId::Settings
            }));

        shell.apply_menu_panel_action(MenuPanelAction::MoveRecentCursor { delta: 1 }, &recent);
        assert_eq!(
            shell.recent_cursor.selected_report_id.as_deref(),
            Some("rep-1")
        );
        shell.apply_menu_panel_action(MenuPanelAction::MoveRecentCursor { delta: 1 }, &recent);
        assert_eq!(
            shell.recent_cursor.selected_report_id.as_deref(),
            Some("rep-2")
        );
        let replay_sel =
            shell.apply_menu_panel_action(MenuPanelAction::ReplayCursorSelection, &recent);
        assert_eq!(
            replay_sel.intents,
            vec![UserIntent::RetryReport {
                report_id: "rep-2".to_string()
            }]
        );
        let copy_sel =
            shell.apply_menu_panel_action(MenuPanelAction::CopyCursorSelection, &recent);
        assert_eq!(
            copy_sel.clipboard_text.as_deref(),
            Some("修复钥匙串读取超时，增加熔断保护。")
        );

        let adjust_spk = shell.apply_menu_panel_action(
            MenuPanelAction::AdjustSpeakerInLineup {
                speaker: recent[0].speaker.clone(),
            },
            &recent,
        );
        assert_eq!(adjust_spk.popup_open, Some(false));
        assert_eq!(
            shell
                .voice_drawer
                .as_ref()
                .map(|(st, _)| st.speaker.clone()),
            Some(recent[0].speaker.clone())
        );
        assert!(adjust_spk
            .host_transitions
            .contains(&HostTransition::OpenWindow {
                window: ShellWindowId::Lineup
            }));

        let plat_def = shell.apply_menu_panel_action(
            MenuPanelAction::OpenPlatformDefaultInSettings {
                platform_id: "codex".to_string(),
            },
            &recent,
        );
        assert_eq!(plat_def.popup_open, Some(false));
        assert_eq!(shell.active_settings_panel, SettingsPanelId::Sources);
        assert_eq!(
            shell
                .settings_state
                .sources
                .selected_detail
                .as_ref()
                .map(|d| d.platform_id.as_str()),
            Some("codex")
        );
        assert_eq!(
            shell
                .voice_drawer
                .as_ref()
                .map(|(st, _)| st.speaker.clone()),
            Some(SpeakerIdentity::platform_speaker("codex"))
        );

        let lineup_out =
            shell.apply_menu_panel_action(MenuPanelAction::OpenLineupWindow, &recent);
        assert_eq!(lineup_out.popup_open, Some(false));
        assert_eq!(
            lineup_out.host_transitions,
            vec![
                HostTransition::CloseWindow {
                    window: ShellWindowId::MenuPanelPreview
                },
                HostTransition::OpenWindow {
                    window: ShellWindowId::Lineup
                }
            ]
        );

        let settings_out =
            shell.apply_menu_panel_action(MenuPanelAction::OpenSettingsWindow, &recent);
        assert_eq!(settings_out.popup_open, Some(false));
        assert_eq!(
            settings_out.host_transitions,
            vec![
                HostTransition::CloseWindow {
                    window: ShellWindowId::MenuPanelPreview
                },
                HostTransition::OpenWindow {
                    window: ShellWindowId::Settings
                }
            ]
        );

        let dnd_out =
            shell.apply_menu_panel_action(MenuPanelAction::ToggleManualDoNotDisturb, &recent);
        assert!(shell.manual_dnd);
        assert_eq!(
            dnd_out.intents,
            vec![UserIntent::ToggleQuiet { enabled: true }]
        );

        let quit_out = shell.apply_menu_panel_action(MenuPanelAction::QuitApplication, &recent);
        assert!(quit_out.request_app_quit);
        assert_eq!(quit_out.popup_open, Some(false));
    }

    #[test]
    fn recent_report_context_menu_titles_and_tray_mount_helpers_match_spec() {
        let recent = sample_recent_items();
        assert_eq!(
            recent[0].context_menu_titles(),
            [
                "复制原文".to_string(),
                "在阵容里调整 Codex · sonori…".to_string(),
                "Codex 的平台默认…".to_string()
            ]
        );
        assert_eq!(recent[0].ax_identifier(), "sonori.menu.recent.rep-1");
        assert_eq!(
            recent[0].time_ax_identifier(),
            "sonori.menu.recentTime.rep-1"
        );

        assert_eq!(TrayMount::format_tray_title(0), None);
        assert_eq!(TrayMount::format_tray_title(4), Some("4".to_string()));
        for state in MenuBarState::ALL {
            assert!(
                SuzuGlyph::tray_icon(state).is_ok(),
                "SuzuGlyph::tray_icon failed for {state:?}"
            );
        }
    }

    #[test]
    fn capsule_panel_model_formats_inline_summary_and_tracks_generation() {
        let model = CapsulePanelModel::from_state(
            true,
            "Codex · sonori",
            "完成菜单栏面板与悬浮胶囊重构。",
            "codex",
            Some("1.2s".to_string()),
            GenerationId(9),
        );
        assert!(model.is_visible);
        assert_eq!(model.generation, GenerationId(9));
        assert_eq!(
            model.inline_summary_line(),
            "Codex · sonori  完成菜单栏面板与悬浮胶囊重构。"
        );
        let _element = CapsulePanelElement::new(model).reduce_motion(true).at_time(0.5);
    }
}
