use crate::brand::{BrandMark, BrandTile};
use crate::lineup_wall::StatusDot;
use crate::theme::{AppearanceMode, Font, Opacity, Radius, Size, Space, Surface, Theme};
use crate::voice_drawer::{
    LineupVoiceDrawerElement, VoiceDrawerAction, VoiceDrawerActionCallback, VoiceDrawerSnapshot,
    VoiceDrawerWidgets, VoicePickerModel,
};
use crate::{
    AccessibilityNode, DrawerInteraction, GeneralPanelState, InheritanceCopy, LineupVoiceDrawer,
    LineupWallActionOutcome, PersonasPanelState, PlatformDetailState, PlatformSpeakerRowSpec,
    SettingsInteraction, SourcesPanelState, SpeakerStanding, UiShellProjection, VoicesPanelState,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::separator::Separator;
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenu, SidebarMenuItem,
};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Disableable as _, IndexPath, Sizable as _,
};
use gpui_kit::{
    actions, div, prelude::FluentBuilder as _, px, rgb, AnyWindowHandle, App, AppContext as _,
    Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyBinding,
    MouseButton, ParentElement, Point, Render, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled, Subscription, TitlebarOptions, Window, WindowBounds,
    WindowKind, WindowOptions,
};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, AxIdentifier, HostTransition, PlatformLink, PrefixMode, ProviderAction,
    ProviderConnectionState, SettingsPanelId, SpeakerIdentity, SummaryForm, SummaryProvider,
    UserIntent, ViewModelSnapshot, VoiceProvider,
};
use std::rc::Rc;

actions!(sonori_settings_view, [CloseSettingsWindow, DismissSettingsModal]);

pub fn bind_settings_view_keys(cx: &mut App) {
    let ctx = Some(ShellSettingsView::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-w", CloseSettingsWindow, ctx),
        KeyBinding::new("escape", DismissSettingsModal, ctx),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsTab {
    #[default]
    General,
    Platforms,
    Voices,
    Personas,
    Announce,
    Status,
}

impl SettingsTab {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Platforms,
        Self::Voices,
        Self::Personas,
        Self::Announce,
        Self::Status,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::Platforms => "平台",
            Self::Voices => "声音与摘要",
            Self::Personas => "人设",
            Self::Announce => "播报",
            Self::Status => "状态",
        }
    }

    pub const fn icon_name(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Platforms => "tray.and.arrow.down",
            Self::Voices => "waveform",
            Self::Personas => "theatermasks",
            Self::Announce => "megaphone",
            Self::Status => "waveform.path.ecg",
        }
    }

    pub const fn ax_id(self) -> &'static str {
        match self {
            Self::General => "sonori.settings.general",
            Self::Platforms => "sonori.settings.platforms",
            Self::Voices => "sonori.settings.voices",
            Self::Personas => "sonori.settings.personas",
            Self::Announce => "sonori.settings.announce",
            Self::Status => "sonori.settings.status",
        }
    }

    pub const fn as_contract_panel(self) -> SettingsPanelId {
        match self {
            Self::General | Self::Announce | Self::Status => SettingsPanelId::General,
            Self::Platforms => SettingsPanelId::Sources,
            Self::Voices => SettingsPanelId::Voices,
            Self::Personas => SettingsPanelId::Personas,
        }
    }

    pub const fn from_contract_panel(panel: SettingsPanelId) -> Self {
        match panel {
            SettingsPanelId::General => Self::General,
            SettingsPanelId::Sources => Self::Platforms,
            SettingsPanelId::Voices => Self::Voices,
            SettingsPanelId::Personas => Self::Personas,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusFilterPill {
    #[default]
    All,
    Inconsistent,
    OverLimit,
    Unknown,
}

impl StatusFilterPill {
    pub const ALL: [Self; 4] = [
        Self::All,
        Self::Inconsistent,
        Self::OverLimit,
        Self::Unknown,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Inconsistent => "不一致",
            Self::OverLimit => "超限",
            Self::Unknown => "未知",
        }
    }

    pub const fn ax_id(self) -> &'static str {
        match self {
            Self::All => "sonori.settings.status.filter.all",
            Self::Inconsistent => "sonori.settings.status.filter.inconsistent",
            Self::OverLimit => "sonori.settings.status.filter.overLimit",
            Self::Unknown => "sonori.settings.status.filter.unknown",
        }
    }

    pub fn matches(self, row: &StatusFactRow) -> bool {
        match self {
            Self::All => true,
            Self::Inconsistent => row.verdict == StatusFactVerdict::Mismatch,
            Self::OverLimit => row.verdict == StatusFactVerdict::OverLimit,
            Self::Unknown => row.verdict == StatusFactVerdict::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusChainSection {
    Host,
    Bridge,
    Execution,
    Health,
}

impl StatusChainSection {
    pub const ALL: [Self; 4] = [
        Self::Host,
        Self::Bridge,
        Self::Execution,
        Self::Health,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Host => "本机与保活",
            Self::Bridge => "接收与桥接",
            Self::Execution => "模型与执行",
            Self::Health => "运行健康",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusFactVerdict {
    Aligned,
    Mismatch,
    OverLimit,
    Unknown,
}

impl StatusFactVerdict {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Aligned => "一致",
            Self::Mismatch => "不一致",
            Self::OverLimit => "超限",
            Self::Unknown => "未知",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusFactRow {
    pub id: String,
    pub section: StatusChainSection,
    pub platform_id: Option<String>,
    pub title: String,
    pub configured_expectation: String,
    pub live_evidence: String,
    pub verdict: StatusFactVerdict,
    pub repair_tab: Option<SettingsTab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthMetricCard {
    pub id: String,
    pub title: String,
    pub value_mono: String,
    pub subtitle: String,
    pub verdict: StatusFactVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusOverviewSnapshot {
    pub active_filter: StatusFilterPill,
    pub mismatch_count: usize,
    pub over_limit_count: usize,
    pub unknown_count: usize,
    pub fact_rows: Vec<StatusFactRow>,
    pub memory_24h_metrics: Vec<HealthMetricCard>,
}

impl StatusOverviewSnapshot {
    pub fn visible_rows(&self) -> Vec<&StatusFactRow> {
        self.fact_rows
            .iter()
            .filter(|r| self.active_filter.matches(r))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSecretModalSnapshot {
    pub provider: VoiceProvider,
    pub title: String,
    pub placeholder: String,
    pub has_existing_secret: bool,
    pub draft_secret: String,
    pub error_message: Option<String>,
}

impl ProviderSecretModalSnapshot {
    pub fn new(provider: VoiceProvider, has_existing_secret: bool) -> Self {
        let label = provider_display_name(provider);
        Self {
            provider,
            title: format!("配置 {label} API 密钥"),
            placeholder: format!("输入 {label} API Key（保存在系统钥匙串）"),
            has_existing_secret,
            draft_secret: String::new(),
            error_message: None,
        }
    }
}

pub fn provider_display_name(provider: VoiceProvider) -> &'static str {
    match provider {
        VoiceProvider::Grok => "Grok",
        VoiceProvider::Qwen => "通义千问 Qwen",
        VoiceProvider::Openai => "OpenAI",
        VoiceProvider::Doubao => "豆包 Doubao",
        VoiceProvider::Minimax => "MiniMax",
        VoiceProvider::Gemini => "Gemini",
        VoiceProvider::Mimo => "小米 MiMo",
        VoiceProvider::Deepseek => "DeepSeek",
        VoiceProvider::EdgeTTS => "Edge 朗读",
    }
}

pub fn summary_provider_label(provider: SummaryProvider) -> &'static str {
    match provider {
        SummaryProvider::Gemini => "Gemini",
        SummaryProvider::Qwen => "Qwen",
        SummaryProvider::Openai => "OpenAI",
        SummaryProvider::Deepseek => "DeepSeek",
        SummaryProvider::Grok => "Grok",
    }
}

pub fn summary_provider_from_label(label: &str) -> Option<SummaryProvider> {
    match label {
        "Gemini" | "gemini" => Some(SummaryProvider::Gemini),
        "Qwen" | "qwen" => Some(SummaryProvider::Qwen),
        "OpenAI" | "openai" => Some(SummaryProvider::Openai),
        "DeepSeek" | "deepseek" => Some(SummaryProvider::Deepseek),
        "Grok" | "grok" => Some(SummaryProvider::Grok),
        _ => None,
    }
}

pub fn summary_form_label(form: SummaryForm) -> &'static str {
    match form {
        SummaryForm::Short => "简短",
        SummaryForm::Standard => "标准",
        SummaryForm::Detailed => "详细",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsViewSnapshot {
    pub active_tab: SettingsTab,
    pub window_title: String,
    pub general: GeneralPanelState,
    pub sources: SourcesPanelState,
    pub voices: VoicesPanelState,
    pub personas: PersonasPanelState,
    pub shared_voice_drawer: Option<VoiceDrawerSnapshot>,
    pub secret_modal: Option<ProviderSecretModalSnapshot>,
    pub status_overview: StatusOverviewSnapshot,
    pub appearance: AppearanceMode,
    pub reduce_motion: bool,
    pub advanced_expanded: bool,
    pub ax_root: AccessibilityNode,
}

impl SettingsViewSnapshot {
    pub const WINDOW_WIDTH_PT: f32 = Size::SETTINGS_WIDTH;
    pub const WINDOW_HEIGHT_PT: f32 = Size::SETTINGS_HEIGHT;
    pub const SIDEBAR_WIDTH_PT: f32 = Size::SIDEBAR;

    pub fn project_from_shell(
        shell: &UiShellProjection,
        snap: &ViewModelSnapshot,
        active_tab: SettingsTab,
        status_filter: StatusFilterPill,
        secret_modal: Option<ProviderSecretModalSnapshot>,
    ) -> Self {
        let shared_voice_drawer = if active_tab == SettingsTab::Platforms
            && shell.settings_state.sources.selected_detail.is_some()
        {
            shell.voice_drawer.as_ref().map(|(drawer_state, drawer_ctx)| {
                let display_name = shell
                    .settings_state
                    .sources
                    .selected_detail
                    .as_ref()
                    .and_then(|detail| {
                        detail
                            .speakers
                            .iter()
                            .find(|r| r.identity == drawer_state.speaker)
                            .map(|r| r.display_name.clone())
                    })
                    .unwrap_or_else(|| drawer_ctx.platform_name.clone());
                LineupVoiceDrawer::project_snapshot(
                    drawer_state,
                    drawer_ctx,
                    &shell.voice_drawer_extras,
                    &shell.settings_state.voices,
                    &shell.settings_state.personas,
                    &display_name,
                )
            })
        } else {
            None
        };

        let status_overview = Self::build_status_overview(shell, snap, status_filter);
        let chrome = shell.project_settings_window(snap);
        let mut ax_root = chrome.ax_root;
        ax_root.label = active_tab.title().to_string();

        if let Some(sidebar_node) = ax_root
            .children
            .iter_mut()
            .find(|n| n.identifier.as_deref() == Some("settingsSidebar"))
        {
            sidebar_node.children.push(AccessibilityNode::simple(
                Some(SettingsTab::Announce.ax_id()),
                "AXButton",
                SettingsTab::Announce.title(),
                true,
                Vec::new(),
            ));
            sidebar_node.children.push(AccessibilityNode::simple(
                Some(SettingsTab::Status.ax_id()),
                "AXButton",
                SettingsTab::Status.title(),
                true,
                Vec::new(),
            ));
        }

        if active_tab == SettingsTab::Status {
            let pill_nodes = StatusFilterPill::ALL
                .into_iter()
                .map(|p| {
                    AccessibilityNode::simple(Some(p.ax_id()), "AXButton", p.label(), true, Vec::new())
                })
                .collect();
            ax_root.children.push(AccessibilityNode::simple(
                Some("sonori.settings.status.filters"),
                "AXTabGroup",
                "状态筛选",
                true,
                pill_nodes,
            ));
            for metric in &status_overview.memory_24h_metrics {
                ax_root.children.push(AccessibilityNode {
                    identifier: Some(format!("sonori.settings.status.metric.{}", metric.id)),
                    role: "AXGroup".to_string(),
                    label: metric.title.clone(),
                    value: Some(metric.value_mono.clone()),
                    enabled: true,
                    focusable: false,
                    focus_effect_disabled: false,
                    component_binding: None,
                    children: Vec::new(),
                });
            }
            for row in status_overview.visible_rows() {
                ax_root.children.push(AccessibilityNode {
                    identifier: Some(format!("sonori.settings.status.fact.{}", row.id)),
                    role: "AXGroup".to_string(),
                    label: row.title.clone(),
                    value: Some(row.verdict.label().to_string()),
                    enabled: true,
                    focusable: false,
                    focus_effect_disabled: false,
                    component_binding: None,
                    children: Vec::new(),
                });
            }
        }

        if let Some(modal) = &secret_modal {
            ax_root.children.push(AccessibilityNode::simple(
                Some(format!("sonori.voiceProvider.{}.modal", modal.provider.slug())),
                "AXSheet",
                modal.title.clone(),
                true,
                Vec::new(),
            ));
        }

        Self {
            active_tab,
            window_title: active_tab.title().to_string(),
            general: shell.settings_state.general.clone(),
            sources: shell.settings_state.sources.clone(),
            voices: shell.settings_state.voices.clone(),
            personas: shell.settings_state.personas.clone(),
            shared_voice_drawer,
            secret_modal,
            status_overview,
            appearance: AppearanceMode::Aqua,
            reduce_motion: false,
            advanced_expanded: shell.settings_state.general.hide_menu_bar,
            ax_root,
        }
    }

    fn build_status_overview(
        shell: &UiShellProjection,
        snap: &ViewModelSnapshot,
        active_filter: StatusFilterPill,
    ) -> StatusOverviewSnapshot {
        let mut fact_rows = Vec::new();

        fact_rows.push(StatusFactRow {
            id: "host.menu_bar".to_string(),
            section: StatusChainSection::Host,
            platform_id: None,
            title: "菜单栏与常驻状态".to_string(),
            configured_expectation: if shell.settings_state.general.hide_menu_bar {
                "仅 Dock 常驻".to_string()
            } else {
                "菜单栏图标常驻".to_string()
            },
            live_evidence: if shell.settings_state.general.automatic_speech {
                "自动播报开启 · 胶囊已就绪".to_string()
            } else {
                "手动播报模式".to_string()
            },
            verdict: StatusFactVerdict::Aligned,
            repair_tab: Some(SettingsTab::General),
        });

        for platform in canonical_platforms() {
            let link = shell
                .settings_state
                .sources
                .platform_links
                .get(&platform.id)
                .copied()
                .unwrap_or(PlatformLink::AwaitingOptIn);
            let enabled_in_snap = snap.enabled_platforms.contains(&platform.id);
            let verdict = match link {
                PlatformLink::HookInstalled
                | PlatformLink::HookReceived { .. }
                | PlatformLink::Watching
                | PlatformLink::External => StatusFactVerdict::Aligned,
                PlatformLink::TurnedOff if !enabled_in_snap => StatusFactVerdict::Aligned,
                PlatformLink::Unlinked | PlatformLink::TurnedOff => StatusFactVerdict::Mismatch,
                PlatformLink::AwaitingOptIn | PlatformLink::AwaitingPlugin => {
                    if enabled_in_snap {
                        StatusFactVerdict::Mismatch
                    } else {
                        StatusFactVerdict::Unknown
                    }
                }
            };
            let repair_tab = (verdict != StatusFactVerdict::Aligned).then_some(SettingsTab::Platforms);
            fact_rows.push(StatusFactRow {
                id: format!("bridge.{}", platform.id),
                section: StatusChainSection::Bridge,
                platform_id: Some(platform.id.clone()),
                title: platform.name,
                configured_expectation: if enabled_in_snap || link.is_connected() {
                    "已启用接收".to_string()
                } else {
                    "待启用".to_string()
                },
                live_evidence: link.label(),
                verdict,
                repair_tab,
            });
        }

        for provider in [VoiceProvider::Openai, VoiceProvider::Minimax, VoiceProvider::EdgeTTS] {
            let st = shell
                .settings_state
                .voices
                .provider_states
                .get(&provider)
                .cloned()
                .unwrap_or(ProviderConnectionState::NotConnected);
            let verdict = match st {
                ProviderConnectionState::Verified { .. }
                | ProviderConnectionState::IsolatedReady { .. } => StatusFactVerdict::Aligned,
                ProviderConnectionState::TestFailed { .. }
                | ProviderConnectionState::KeychainReadDenied
                | ProviderConnectionState::KeychainTimedOut => StatusFactVerdict::Mismatch,
                ProviderConnectionState::SavedUntested { .. }
                | ProviderConnectionState::Testing { .. }
                | ProviderConnectionState::NotConnected => StatusFactVerdict::Unknown,
            };
            fact_rows.push(StatusFactRow {
                id: format!("execution.{}", provider.slug()),
                section: StatusChainSection::Execution,
                platform_id: None,
                title: format!("{} 语音通道", provider_display_name(provider)),
                configured_expectation: if provider == VoiceProvider::EdgeTTS {
                    "免密钥直连".to_string()
                } else {
                    "钥匙串 API 密钥".to_string()
                },
                live_evidence: st.status_text().to_string(),
                verdict,
                repair_tab: (verdict != StatusFactVerdict::Aligned).then_some(SettingsTab::Voices),
            });
        }

        let active_reports = snap.active_report_ids.len();
        let pending_queue = snap.pending_queue_count;
        let retention_limit = sonori_contract::RetentionLimits::LIVE.sessions
            * sonori_contract::RetentionLimits::LIVE.reports_per_session;
        let retention_verdict = if active_reports > retention_limit {
            StatusFactVerdict::OverLimit
        } else {
            StatusFactVerdict::Aligned
        };

        fact_rows.push(StatusFactRow {
            id: "health.retention".to_string(),
            section: StatusChainSection::Health,
            platform_id: None,
            title: "24 小时内存收件箱预算".to_string(),
            configured_expectation: format!("上限 {retention_limit} 条回报（15 会话 × 2）"),
            live_evidence: format!("当前驻留 {active_reports} 条 · 待播队列 {pending_queue} 条"),
            verdict: retention_verdict,
            repair_tab: (retention_verdict != StatusFactVerdict::Aligned)
                .then_some(SettingsTab::Announce),
        });

        let mismatch_count = fact_rows
            .iter()
            .filter(|r| r.verdict == StatusFactVerdict::Mismatch)
            .count();
        let over_limit_count = fact_rows
            .iter()
            .filter(|r| r.verdict == StatusFactVerdict::OverLimit)
            .count();
        let unknown_count = fact_rows
            .iter()
            .filter(|r| r.verdict == StatusFactVerdict::Unknown)
            .count();

        let connected_platforms = shell
            .settings_state
            .sources
            .platform_links
            .values()
            .filter(|l| l.is_connected())
            .count();

        let memory_24h_metrics = vec![
            HealthMetricCard {
                id: "resident_reports".to_string(),
                title: "内存活跃回报".to_string(),
                value_mono: format!("{active_reports}/{retention_limit}"),
                subtitle: "超出自动按会话 FIFO 裁剪".to_string(),
                verdict: retention_verdict,
            },
            HealthMetricCard {
                id: "pending_queue".to_string(),
                title: "待播合成队列".to_string(),
                value_mono: format!("{pending_queue} 条"),
                subtitle: "24kHz PCM 连续队列".to_string(),
                verdict: if pending_queue > 15 {
                    StatusFactVerdict::OverLimit
                } else {
                    StatusFactVerdict::Aligned
                },
            },
            HealthMetricCard {
                id: "connected_bridges".to_string(),
                title: "已连通平台桥".to_string(),
                value_mono: format!("{connected_platforms}/9"),
                subtitle: "本机 /hook 127.0.0.1:9876".to_string(),
                verdict: if connected_platforms > 0 {
                    StatusFactVerdict::Aligned
                } else {
                    StatusFactVerdict::Unknown
                },
            },
        ];

        StatusOverviewSnapshot {
            active_filter,
            mismatch_count,
            over_limit_count,
            unknown_count,
            fact_rows,
            memory_24h_metrics,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", content = "payload", rename_all = "camelCase")]
pub enum SettingsViewAction {
    SelectTab(SettingsTab),
    StepSettings(SettingsInteraction),
    ToggleAdvancedSection,
    OpenPlatformDefaultVoiceDrawer(String),
    OpenPlatformSpeakerDrawer(SpeakerIdentity),
    CloseVoiceDrawer,
    DispatchVoiceDrawer(VoiceDrawerAction),
    OpenProviderSecretModal(VoiceProvider),
    UpdateProviderSecretDraft(String),
    SubmitProviderSecret {
        provider: VoiceProvider,
        secret: String,
    },
    DismissProviderSecretModal,
    DeleteProviderSecret(VoiceProvider),
    SetStatusFilter(StatusFilterPill),
    JumpToRepairTab(SettingsTab),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsViewState {
    pub active_tab: SettingsTab,
    pub status_filter: StatusFilterPill,
    pub secret_modal: Option<ProviderSecretModalSnapshot>,
    pub advanced_expanded: bool,
}

impl UiShellProjection {
    pub fn apply_settings_view_action(
        &mut self,
        view_state: &mut SettingsViewState,
        action: SettingsViewAction,
    ) -> LineupWallActionOutcome {
        let mut outcome = LineupWallActionOutcome::default();

        match action {
            SettingsViewAction::SelectTab(tab) => {
                view_state.active_tab = tab;
                let panel = tab.as_contract_panel();
                let intents = self.step_settings(SettingsInteraction::SelectPanel(panel));
                outcome.intents.extend(intents);
                outcome
                    .host_transitions
                    .push(HostTransition::SelectSettingsPanel { panel });
            }
            SettingsViewAction::StepSettings(interaction) => {
                match &interaction {
                    SettingsInteraction::SelectPanel(panel) => {
                        view_state.active_tab = SettingsTab::from_contract_panel(*panel);
                    }
                    SettingsInteraction::OpenPlatformDetail(_) => {
                        view_state.active_tab = SettingsTab::Platforms;
                    }
                    SettingsInteraction::ClickVoiceProviderPrimaryAction(provider) => {
                        let st = self
                            .settings_state
                            .voices
                            .provider_states
                            .get(provider)
                            .cloned()
                            .unwrap_or(ProviderConnectionState::NotConnected);
                        if matches!(st, ProviderConnectionState::NotConnected)
                            && provider.requires_api_key()
                        {
                            view_state.secret_modal =
                                Some(ProviderSecretModalSnapshot::new(*provider, false));
                        }
                    }
                    _ => {}
                }
                let intents = self.step_settings(interaction);
                outcome.intents.extend(intents);
            }
            SettingsViewAction::ToggleAdvancedSection => {
                view_state.advanced_expanded = !view_state.advanced_expanded;
            }
            SettingsViewAction::OpenPlatformDefaultVoiceDrawer(platform_id) => {
                view_state.active_tab = SettingsTab::Platforms;
                self.active_settings_panel = SettingsPanelId::Sources;
                let needs_detail = self
                    .settings_state
                    .sources
                    .selected_detail
                    .as_ref()
                    .map(|d| d.platform_id != platform_id)
                    .unwrap_or(true);
                if needs_detail {
                    self.settings_state.sources.selected_detail =
                        Some(self.build_platform_detail(&platform_id));
                }
                let speaker = SpeakerIdentity::platform_speaker(platform_id.clone());
                let intents =
                    self.step_settings(SettingsInteraction::OpenPlatformSpeakerSheet(speaker.clone()));
                let platform_name = canonical_platforms()
                    .into_iter()
                    .find(|p| p.id == platform_id)
                    .map(|p| p.name)
                    .unwrap_or(platform_id);
                self.voice_drawer_extras
                    .sync_for_speaker(&speaker, &platform_name, None);
                outcome.intents.extend(intents);
            }
            SettingsViewAction::OpenPlatformSpeakerDrawer(speaker) => {
                view_state.active_tab = SettingsTab::Platforms;
                self.active_settings_panel = SettingsPanelId::Sources;
                let platform_id = speaker.source.clone();
                if self.settings_state.sources.selected_detail.is_none() {
                    self.settings_state.sources.selected_detail =
                        Some(self.build_platform_detail(&platform_id));
                }
                let intents =
                    self.step_settings(SettingsInteraction::OpenPlatformSpeakerSheet(speaker.clone()));
                let platform_name = canonical_platforms()
                    .into_iter()
                    .find(|p| p.id == platform_id)
                    .map(|p| p.name)
                    .unwrap_or(platform_id);
                let cand = self
                    .lineup_preview
                    .as_ref()
                    .and_then(|f| f.candidates.iter().find(|c| c.identity == speaker));
                self.voice_drawer_extras
                    .sync_for_speaker(&speaker, &platform_name, cand);
                outcome.intents.extend(intents);
            }
            SettingsViewAction::CloseVoiceDrawer => {
                let intents = self.step_settings(SettingsInteraction::ClosePlatformSpeakerSheet);
                outcome.intents.extend(intents);
            }
            SettingsViewAction::DispatchVoiceDrawer(drawer_action) => {
                match drawer_action {
                    VoiceDrawerAction::Close => {
                        let intents =
                            self.step_settings(SettingsInteraction::ClosePlatformSpeakerSheet);
                        outcome.intents.extend(intents);
                    }
                    VoiceDrawerAction::Core(core_interaction) => {
                        if let DrawerInteraction::PickCustomVoice { ref voice_id } =
                            core_interaction
                        {
                            let is_platform_default = self
                                .voice_drawer
                                .as_ref()
                                .is_some_and(|(st, _)| st.speaker.is_platform_speaker());
                            if is_platform_default {
                                let display_name = VoicePickerModel::canonical_catalog()
                                    .into_iter()
                                    .find(|(vid, _, _, _, _)| vid == voice_id)
                                    .map(|(_, name, _, _, _)| name)
                                    .unwrap_or_else(|| voice_id.clone());
                                let select_intents = self.step_settings(
                                    SettingsInteraction::SelectPlatformDefaultVoice {
                                        voice_id: voice_id.clone(),
                                        voice_display_name: display_name,
                                        language_incompatible: false,
                                    },
                                );
                                outcome.intents.extend(select_intents);
                            }
                        }
                        let intents = self.step_settings(
                            SettingsInteraction::StepPlatformSpeakerSheet(core_interaction),
                        );
                        outcome.intents.extend(intents);
                    }
                    other => {
                        return self.apply_voice_drawer_action(other);
                    }
                }
            }
            SettingsViewAction::OpenProviderSecretModal(provider) => {
                let has_existing = self
                    .settings_state
                    .voices
                    .provider_states
                    .get(&provider)
                    .is_some_and(ProviderConnectionState::has_stored_key);
                view_state.secret_modal =
                    Some(ProviderSecretModalSnapshot::new(provider, has_existing));
            }
            SettingsViewAction::UpdateProviderSecretDraft(draft) => {
                if let Some(modal) = &mut view_state.secret_modal {
                    modal.draft_secret = draft;
                    modal.error_message = None;
                }
            }
            SettingsViewAction::SubmitProviderSecret { provider, secret } => {
                let trimmed = secret.trim().to_string();
                if trimmed.is_empty() {
                    if let Some(modal) = &mut view_state.secret_modal {
                        modal.error_message = Some("API 密钥不能为空".to_string());
                    }
                } else {
                    self.settings_state.voices.provider_states.insert(
                        provider,
                        ProviderConnectionState::SavedUntested { env_managed: false },
                    );
                    view_state.secret_modal = None;
                    let intent = UserIntent::TriggerVoiceProviderAction {
                        provider,
                        action: ProviderAction::Test,
                    };
                    self.pending_intents.push(intent.clone());
                    outcome.intents.push(intent);
                }
            }
            SettingsViewAction::DismissProviderSecretModal => {
                view_state.secret_modal = None;
            }
            SettingsViewAction::DeleteProviderSecret(provider) => {
                self.settings_state
                    .voices
                    .provider_states
                    .insert(provider, ProviderConnectionState::NotConnected);
                view_state.secret_modal = None;
            }
            SettingsViewAction::SetStatusFilter(filter) => {
                view_state.status_filter = filter;
            }
            SettingsViewAction::JumpToRepairTab(tab) => {
                view_state.active_tab = tab;
                let panel = tab.as_contract_panel();
                let intents = self.step_settings(SettingsInteraction::SelectPanel(panel));
                outcome.intents.extend(intents);
            }
        }

        outcome
    }

    pub fn build_platform_detail(&self, platform_id: &str) -> PlatformDetailState {
        let mut detail = PlatformDetailState::new(platform_id);
        detail.choosing_default_voice = false;
        if let Some(fixture) = &self.lineup_preview {
            for cand in fixture
                .candidates
                .iter()
                .filter(|c| c.identity.source == platform_id)
            {
                if cand.identity.is_platform_speaker() {
                    detail.default_voice_display_name = cand.voice_display_name.clone();
                }
                detail.speakers.push(PlatformSpeakerRowSpec {
                    identity: cand.identity.clone(),
                    display_name: cand.display_name.clone(),
                    voice_display_name: cand.voice_display_name.clone(),
                    voice_source: cand.voice_source.clone(),
                    followed_speaker_display_name: cand.followed_speaker_display_name.clone(),
                    overridden_fields: Default::default(),
                    is_muted: cand.is_muted,
                    is_manual: cand.is_manual,
                    is_speaking: cand.is_speaking,
                    is_paused: cand.is_paused,
                });
            }
        }
        detail
    }
}

pub type SettingsActionCallback = Rc<dyn Fn(SettingsViewAction, &mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct ShellSettingsViewWidgets {
    pub custom_prefix_input: Option<Entity<InputState>>,
    pub secret_modal_input: Option<Entity<InputState>>,
    pub summary_provider_select: Option<Entity<SelectState<SearchableVec<SharedString>>>>,
    pub quiet_start_select: Option<Entity<SelectState<SearchableVec<SharedString>>>>,
    pub quiet_end_select: Option<Entity<SelectState<SearchableVec<SharedString>>>>,
    pub drawer_widgets: VoiceDrawerWidgets,
}

impl ShellSettingsViewWidgets {
    pub fn new_with_subscriptions<V: 'static>(
        initial: &SettingsViewSnapshot,
        window: &mut Window,
        cx: &mut Context<V>,
        dispatch: impl Fn(&mut V, SettingsViewAction, &mut Window, &mut Context<V>) + Clone + 'static,
    ) -> (Self, Vec<Subscription>) {
        let initial_prefix = initial.general.custom_prefix.clone();
        let custom_prefix_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("例如：小助手汇报");
            if !initial_prefix.is_empty() {
                st.set_value(initial_prefix, window, cx);
            }
            st
        });

        let initial_secret = initial
            .secret_modal
            .as_ref()
            .map(|m| m.draft_secret.clone())
            .unwrap_or_default();
        let secret_modal_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("输入 API Key…");
            if !initial_secret.is_empty() {
                st.set_value(initial_secret, window, cx);
            }
            st
        });

        let summary_providers = [
            SummaryProvider::Gemini,
            SummaryProvider::Qwen,
            SummaryProvider::Openai,
            SummaryProvider::Deepseek,
            SummaryProvider::Grok,
        ];
        let sp_items: Vec<SharedString> = summary_providers
            .into_iter()
            .map(|p| SharedString::from(summary_provider_label(p)))
            .collect();
        let sp_idx = summary_providers
            .iter()
            .position(|p| *p == initial.voices.summary_provider)
            .unwrap_or(0);
        let summary_provider_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(sp_items),
                Some(IndexPath::default().row(sp_idx)),
                window,
                cx,
            )
        });

        let hour_items: Vec<SharedString> = (0u8..24)
            .map(|h| SharedString::from(format!("{h:02}:00")))
            .collect();
        let start_idx = usize::from(initial.general.quiet_start_hour.min(23));
        let end_idx = usize::from(initial.general.quiet_end_hour.min(23));
        let quiet_start_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(hour_items.clone()),
                Some(IndexPath::default().row(start_idx)),
                window,
                cx,
            )
        });
        let quiet_end_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(hour_items),
                Some(IndexPath::default().row(end_idx)),
                window,
                cx,
            )
        });

        let d_drawer = dispatch.clone();
        let (drawer_widgets, mut subs) = VoiceDrawerWidgets::new_with_subscriptions(
            initial.shared_voice_drawer.as_ref(),
            window,
            cx,
            move |this, drawer_action, window, cx| {
                d_drawer(
                    this,
                    SettingsViewAction::DispatchVoiceDrawer(drawer_action),
                    window,
                    cx,
                );
            },
        );

        let d_prefix = dispatch.clone();
        let sub_prefix =
            cx.subscribe_in(&custom_prefix_input, window, move |this, state, ev, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let custom_prefix = state.read(cx).value().to_string();
                    d_prefix(
                        this,
                        SettingsViewAction::StepSettings(SettingsInteraction::SetPrefixMode {
                            mode: PrefixMode::Custom,
                            custom_prefix,
                        }),
                        window,
                        cx,
                    );
                }
            });

        let d_secret = dispatch.clone();
        let sub_secret =
            cx.subscribe_in(&secret_modal_input, window, move |this, state, ev, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let draft = state.read(cx).value().to_string();
                    d_secret(
                        this,
                        SettingsViewAction::UpdateProviderSecretDraft(draft),
                        window,
                        cx,
                    );
                }
            });

        let d_sp = dispatch.clone();
        let sub_sp = cx.subscribe_in(
            &summary_provider_select,
            window,
            move |this, _, ev, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = ev {
                    if let Some(provider) = summary_provider_from_label(val.as_ref()) {
                        d_sp(
                            this,
                            SettingsViewAction::StepSettings(
                                SettingsInteraction::SelectSummaryProvider(provider),
                            ),
                            window,
                            cx,
                        );
                    }
                }
            },
        );

        let d_qstart = dispatch.clone();
        let sub_qstart =
            cx.subscribe_in(&quiet_start_select, window, move |this, _, ev, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = ev {
                    if let Some(hour_str) = val.as_ref().split(':').next() {
                        if let Ok(start_hour) = hour_str.parse::<u8>() {
                            d_qstart(
                                this,
                                SettingsViewAction::StepSettings(
                                    SettingsInteraction::SetQuietHours {
                                        enabled: true,
                                        start_hour,
                                        end_hour: 7,
                                    },
                                ),
                                window,
                                cx,
                            );
                        }
                    }
                }
            });

        let d_qend = dispatch;
        let sub_qend =
            cx.subscribe_in(&quiet_end_select, window, move |this, _, ev, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = ev {
                    if let Some(hour_str) = val.as_ref().split(':').next() {
                        if let Ok(end_hour) = hour_str.parse::<u8>() {
                            d_qend(
                                this,
                                SettingsViewAction::StepSettings(
                                    SettingsInteraction::SetQuietHours {
                                        enabled: true,
                                        start_hour: 23,
                                        end_hour,
                                    },
                                ),
                                window,
                                cx,
                            );
                        }
                    }
                }
            });

        subs.extend([sub_prefix, sub_secret, sub_sp, sub_qstart, sub_qend]);

        (
            Self {
                custom_prefix_input: Some(custom_prefix_input),
                secret_modal_input: Some(secret_modal_input),
                summary_provider_select: Some(summary_provider_select),
                quiet_start_select: Some(quiet_start_select),
                quiet_end_select: Some(quiet_end_select),
                drawer_widgets,
            },
            subs,
        )
    }

    pub fn sync_from_snapshot(
        &self,
        snapshot: &SettingsViewSnapshot,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(input) = &self.custom_prefix_input {
            if input.read(cx).value().as_ref() != snapshot.general.custom_prefix {
                let v = snapshot.general.custom_prefix.clone();
                input.update(cx, |st, cx| st.set_value(v, window, cx));
            }
        }
        if let Some(input) = &self.secret_modal_input {
            let target = snapshot
                .secret_modal
                .as_ref()
                .map(|m| m.draft_secret.as_str())
                .unwrap_or("");
            if input.read(cx).value().as_ref() != target {
                let v = target.to_string();
                input.update(cx, |st, cx| st.set_value(v, window, cx));
            }
        }
        if let Some(drawer_snap) = &snapshot.shared_voice_drawer {
            self.drawer_widgets
                .sync_from_snapshot(drawer_snap, window, cx);
        }
    }
}

#[derive(IntoElement)]
pub struct ShellSettingsElement {
    pub snapshot: SettingsViewSnapshot,
    pub widgets: ShellSettingsViewWidgets,
    pub on_action: Option<SettingsActionCallback>,
}

impl ShellSettingsElement {
    pub fn new(snapshot: SettingsViewSnapshot) -> Self {
        Self {
            snapshot,
            widgets: ShellSettingsViewWidgets::default(),
            on_action: None,
        }
    }

    pub fn with_widgets(mut self, widgets: ShellSettingsViewWidgets) -> Self {
        self.widgets = widgets;
        self
    }

    pub fn with_action_callback(mut self, callback: Option<SettingsActionCallback>) -> Self {
        self.on_action = callback;
        self
    }

    fn render_sidebar(
        active_tab: SettingsTab,
        on_action: Option<SettingsActionCallback>,
        cx: &App,
    ) -> Sidebar<SidebarGroup<SidebarMenu>> {
        let mut menu = SidebarMenu::new();
        for tab in SettingsTab::ALL {
            let cb = on_action.clone();
            let item = SidebarMenuItem::new(tab.title())
                .active(tab == active_tab)
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &cb {
                        cb(SettingsViewAction::SelectTab(tab), window, cx);
                    }
                });
            menu = menu.child(item);
        }

        Sidebar::new("settingsSidebar")
            .collapsible(SidebarCollapsible::None)
            .w(px(Size::SIDEBAR))
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .header(div().h(px(32.0)).w_full())
            .child(SidebarGroup::new("设置").child(menu))
    }

    fn render_general_tab(
        snapshot: &SettingsViewSnapshot,
        on_action: Option<SettingsActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let g = &snapshot.general;
        let cb_auto = on_action.clone();
        let cb_capsule = on_action.clone();
        let cb_login = on_action.clone();
        let cb_adv = on_action.clone();
        let cb_hide = on_action.clone();
        let cb_onboarding = on_action;

        v_flex()
            .id("sonori.settings.general.pane")
            .w_full()
            .gap(Space::md())
            .child(
                div()
                    .text_size(Font::TITLE.size())
                    .font_weight(Font::HEADLINE.weight)
                    .text_color(cx.theme().foreground)
                    .child("通用"),
            )
            .child(
                v_flex()
                    .w_full()
                    .p(Space::md())
                    .gap(Space::md())
                    .rounded(Radius::lg())
                    .bg(cx.theme().group_box)
                    .border_1()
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
                                            .text_size(Font::BODY.size())
                                            .font_weight(Font::HEADLINE.weight)
                                            .text_color(cx.theme().foreground)
                                            .child("自动播报新回报"),
                                    )
                                    .child(
                                        div()
                                            .text_size(Font::META.size())
                                            .text_color(cx.theme().muted_foreground)
                                            .child("收到智能体任务完成回报时自动加入语音队列"),
                                    ),
                            )
                            .child(
                                Switch::new(AxIdentifier::AUTOMATIC_SPEECH_TOGGLE)
                                    .checked(g.automatic_speech)
                                    .accessibility_label("自动播报新回报")
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_auto {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ToggleAutomaticSpeech(
                                                        checked,
                                                    ),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(Separator::horizontal())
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
                                            .text_size(Font::BODY.size())
                                            .font_weight(Font::HEADLINE.weight)
                                            .text_color(cx.theme().foreground)
                                            .child("播报时显示顶部字幕胶囊"),
                                    )
                                    .child(
                                        div()
                                            .text_size(Font::META.size())
                                            .text_color(cx.theme().muted_foreground)
                                            .child("屏幕顶部非抢焦点悬浮条，实时显示朗读说话者与摘要"),
                                    ),
                            )
                            .child(
                                Switch::new(AxIdentifier::TOP_CAPSULE_TOGGLE)
                                    .checked(g.show_top_capsule)
                                    .accessibility_label("播报时显示顶部字幕胶囊")
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_capsule {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ToggleTopCapsule(checked),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(Separator::horizontal())
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .font_weight(Font::HEADLINE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child("登录时启动"),
                            )
                            .child(
                                Switch::new(AxIdentifier::LOGIN_ITEM_TOGGLE)
                                    .checked(g.launch_at_login)
                                    .accessibility_label("登录时启动")
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_login {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ToggleLaunchAtLogin(
                                                        checked,
                                                    ),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    ),
            )
            .child(
                Collapsible::new()
                    .open(snapshot.advanced_expanded)
                    .motion_id("sonori.settings.general.advanced")
                    .w_full()
                    .child(
                        h_flex().w_full().justify_start().child(
                            Button::new("sonori.settings.general.advanced.toggle")
                                .ghost()
                                .small()
                                .label("高级选项")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_adv {
                                        cb(SettingsViewAction::ToggleAdvancedSection, window, cx);
                                    }
                                }),
                        ),
                    )
                    .content(
                        v_flex()
                            .w_full()
                            .p(Space::md())
                            .gap(Space::sm())
                            .rounded(Radius::lg())
                            .bg(cx.theme().group_box)
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(Font::BODY.size())
                                            .text_color(cx.theme().foreground)
                                            .child("隐藏菜单栏图标（仅在 Dock 显示）"),
                                    )
                                    .child(
                                        Switch::new(AxIdentifier::HIDE_MENU_BAR_TOGGLE)
                                            .checked(g.hide_menu_bar)
                                            .accessibility_label("隐藏菜单栏图标（仅在 Dock 显示）")
                                            .on_click(move |&checked, window, cx| {
                                                if let Some(cb) = &cb_hide {
                                                    cb(
                                                        SettingsViewAction::StepSettings(
                                                            SettingsInteraction::ToggleHideMenuBar(
                                                                checked,
                                                            ),
                                                        ),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }),
                                    ),
                            ),
                    ),
            )
            .child(
                h_flex().w_full().child(
                    Button::new(AxIdentifier::OPEN_ONBOARDING)
                        .secondary()
                        .small()
                        .label("重新运行首次设置引导…")
                        .on_click(move |_, window, cx| {
                            if let Some(cb) = &cb_onboarding {
                                cb(
                                    SettingsViewAction::StepSettings(
                                        SettingsInteraction::OpenOnboarding,
                                    ),
                                    window,
                                    cx,
                                );
                            }
                        }),
                ),
            )
    }

    fn render_platforms_tab(
        snapshot: &SettingsViewSnapshot,
        widgets: &ShellSettingsViewWidgets,
        on_action: Option<SettingsActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        if let Some(detail) = &snapshot.sources.selected_detail {
            let pid = detail.platform_id.clone();
            let pid_toggle = pid.clone();
            let pid_default = pid.clone();
            let mark = BrandMark::platform(&pid);
            let pname = canonical_platforms()
                .into_iter()
                .find(|p| p.id == pid)
                .map(|p| p.name)
                .unwrap_or_else(|| pid.clone());
            let link = snapshot
                .sources
                .platform_links
                .get(&pid)
                .copied()
                .unwrap_or(PlatformLink::AwaitingOptIn);
            let is_enabled = link.is_connected();

            let cb_back = on_action.clone();
            let cb_toggle = on_action.clone();
            let cb_default_voice = on_action.clone();

            let mut speaker_list = v_flex().w_full().gap(Space::xs());
            for spk in &detail.speakers {
                let spk_id = spk.identity.clone();
                let spk_mark = BrandMark::platform(&spk.identity.source);
                let token = spk.identity.drag_token();
                let inheritance = InheritanceCopy::resolve(
                    &spk.identity,
                    &spk.voice_display_name,
                    &spk.voice_source,
                    spk.followed_speaker_display_name.as_deref(),
                );
                let standing = SpeakerStanding::compute(
                    spk.is_muted,
                    spk.is_manual,
                    spk.is_speaking,
                    spk.is_paused,
                );
                let cb_row = on_action.clone();

                speaker_list = speaker_list.child(
                    h_flex()
                        .id(SharedString::from(format!(
                            "sonori.settings.platform.{pid}.speaker.{token}"
                        )))
                        .w_full()
                        .px(Space::sm())
                        .py(Space::xs())
                        .rounded(Radius::base())
                        .bg(cx.theme().group_box)
                        .border_1()
                        .border_color(cx.theme().border)
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(0x888888).opacity(Opacity::HOVER)))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            if let Some(cb) = &cb_row {
                                cb(
                                    SettingsViewAction::OpenPlatformSpeakerDrawer(spk_id.clone()),
                                    window,
                                    cx,
                                );
                            }
                        })
                        .child(
                            h_flex()
                                .items_center()
                                .gap(Space::xs())
                                .child(BrandTile::inline(spk_mark))
                                .child(
                                    div()
                                        .text_size(Font::BODY.size())
                                        .font_weight(Font::ROW_TITLE.weight)
                                        .text_color(cx.theme().foreground)
                                        .child(spk.display_name.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap(Space::xs())
                                .child(Tag::secondary().outline().small().child(inheritance.chip))
                                .child(
                                    div()
                                        .text_size(Font::META.size())
                                        .text_color(cx.theme().muted_foreground)
                                        .child(standing.spoken()),
                                ),
                        ),
                );
            }

            let detail_col = v_flex()
                .id(SharedString::from(format!(
                    "sonori.settings.platform.{pid}.detail"
                )))
                .flex_1()
                .min_w_0()
                .gap(Space::md())
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(Space::sm())
                        .child(
                            Button::new(AxIdentifier::PLATFORMS_BACK)
                                .ghost()
                                .small()
                                .label("‹ 所有平台")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_back {
                                        cb(
                                            SettingsViewAction::StepSettings(
                                                SettingsInteraction::BackToSourcesIndex,
                                            ),
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                        )
                        .child(BrandTile::sidebar(mark))
                        .child(
                            div()
                                .text_size(Font::TITLE.size())
                                .font_weight(Font::HEADLINE.weight)
                                .text_color(cx.theme().foreground)
                                .child(pname),
                        ),
                )
                .child(
                    v_flex()
                        .id(SharedString::from(format!(
                            "sonori.settings.platform.{pid}.section.defaultVoice"
                        )))
                        .w_full()
                        .p(Space::md())
                        .gap(Space::xs())
                        .rounded(Radius::lg())
                        .bg(cx.theme().group_box)
                        .border_1()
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
                                                .child(format!(
                                                    "平台默认 · {}",
                                                    detail.default_voice_display_name
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(Font::META.size())
                                                .text_color(cx.theme().muted_foreground)
                                                .child(
                                                    "置顶默认声音：新项目与未单独覆盖的对话自动继承",
                                                ),
                                        ),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "sonori.settings.platform.{pid}.defaultVoice"
                                    )))
                                    .secondary()
                                    .small()
                                    .label("在声音抽屉中配置…")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_default_voice {
                                            cb(
                                                SettingsViewAction::OpenPlatformDefaultVoiceDrawer(
                                                    pid_default.clone(),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .id(SharedString::from(format!(
                            "sonori.settings.platform.{pid}.section.receive"
                        )))
                        .w_full()
                        .p(Space::md())
                        .gap(Space::xs())
                        .rounded(Radius::lg())
                        .bg(cx.theme().group_box)
                        .border_1()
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
                                                .text_size(Font::BODY.size())
                                                .font_weight(Font::HEADLINE.weight)
                                                .text_color(cx.theme().foreground)
                                                .child("接收回报与 Hook 一键配置"),
                                        )
                                        .child(
                                            div()
                                                .text_size(Font::META.size())
                                                .text_color(cx.theme().muted_foreground)
                                                .child(link.label()),
                                        ),
                                )
                                .child(
                                    Switch::new(SharedString::from(format!(
                                        "sonori.settings.platform.{pid}.toggle"
                                    )))
                                    .checked(is_enabled)
                                    .accessibility_label("接收回报")
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_toggle {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::TogglePlatformEnabled {
                                                        platform_id: pid_toggle.clone(),
                                                        enabled: checked,
                                                    },
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .id(SharedString::from(format!(
                            "sonori.settings.platform.{pid}.section.speakers"
                        )))
                        .w_full()
                        .gap(Space::xs())
                        .child(
                            div()
                                .text_size(Font::HEADLINE.size())
                                .font_weight(Font::HEADLINE.weight)
                                .text_color(cx.theme().foreground)
                                .child("说话者"),
                        )
                        .child(speaker_list),
                );

            let mut row = h_flex().w_full().min_h_0().items_start().gap(Space::md()).child(detail_col);
            if let Some(drawer_snap) = &snapshot.shared_voice_drawer {
                let cb_drawer = on_action;
                let drawer_cb: VoiceDrawerActionCallback = Rc::new(move |act, window, cx| {
                    if let Some(cb) = &cb_drawer {
                        cb(SettingsViewAction::DispatchVoiceDrawer(act), window, cx);
                    }
                });
                row = row.child(
                    div()
                        .w(px(Size::INSPECTOR_IDEAL))
                        .min_h(px(520.0))
                        .flex_shrink_0()
                        .rounded(Radius::lg())
                        .border_1()
                        .border_color(cx.theme().border)
                        .overflow_hidden()
                        .child(
                            LineupVoiceDrawerElement::new(drawer_snap.clone())
                                .widgets(widgets.drawer_widgets.clone())
                                .with_action_callback(Some(drawer_cb)),
                        ),
                );
            }
            return row.into_any_element();
        }

        let mut rows = v_flex().w_full().gap(Space::xs());
        for p in canonical_platforms() {
            let pid = p.id.clone();
            let pid_toggle = pid.clone();
            let pid_open = pid.clone();
            let mark = BrandMark::platform(&pid);
            let link = snapshot
                .sources
                .platform_links
                .get(&pid)
                .copied()
                .unwrap_or(PlatformLink::AwaitingOptIn);
            let is_connected = link.is_connected();
            let cb_toggle = on_action.clone();
            let cb_open = on_action.clone();

            rows = rows.child(
                h_flex()
                    .id(SharedString::from(format!("sonori.settings.platform.{pid}")))
                    .w_full()
                    .px(Space::md())
                    .py(Space::xs())
                    .rounded(Radius::base())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::sm())
                            .child(BrandTile::sidebar(mark))
                            .child(
                                v_flex()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .text_size(Font::BODY.size())
                                            .font_weight(Font::ROW_TITLE.weight)
                                            .text_color(cx.theme().foreground)
                                            .child(p.name.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(Space::xxs())
                                            .child(StatusDot::from_bool(is_connected))
                                            .child(
                                                div()
                                                    .text_size(Font::META.size())
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(link.label()),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::sm())
                            .child(
                                Button::new(SharedString::from(format!(
                                    "sonori.settings.platform.{pid}.open"
                                )))
                                .ghost()
                                .xsmall()
                                .label("平台设置…")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_open {
                                        cb(
                                            SettingsViewAction::StepSettings(
                                                SettingsInteraction::OpenPlatformDetail(
                                                    PlatformDetailState::new(pid_open.clone()),
                                                ),
                                            ),
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                            )
                            .child(
                                Switch::new(SharedString::from(format!(
                                    "sonori.settings.platform.{pid}.toggle"
                                )))
                                .small()
                                .checked(is_connected)
                                .accessibility_label(p.name)
                                .on_click(move |&checked, window, cx| {
                                    if let Some(cb) = &cb_toggle {
                                        cb(
                                            SettingsViewAction::StepSettings(
                                                SettingsInteraction::TogglePlatformEnabled {
                                                    platform_id: pid_toggle.clone(),
                                                    enabled: checked,
                                                },
                                            ),
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                            ),
                    ),
            );
        }

        v_flex()
            .id(AxIdentifier::SOURCES_SETTINGS)
            .w_full()
            .gap(Space::md())
            .child(
                div()
                    .text_size(Font::TITLE.size())
                    .font_weight(Font::HEADLINE.weight)
                    .text_color(cx.theme().foreground)
                    .child("平台接入与默认声音"),
            )
            .child(rows)
            .into_any_element()
    }

    fn render_voices_tab(
        snapshot: &SettingsViewSnapshot,
        widgets: &ShellSettingsViewWidgets,
        on_action: Option<SettingsActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let v = &snapshot.voices;
        let providers = [
            VoiceProvider::Openai,
            VoiceProvider::Minimax,
            VoiceProvider::Gemini,
            VoiceProvider::Grok,
            VoiceProvider::Qwen,
            VoiceProvider::Doubao,
            VoiceProvider::Mimo,
            VoiceProvider::Deepseek,
            VoiceProvider::EdgeTTS,
        ];

        let mut provider_list = v_flex().w_full().gap(Space::xs());
        for provider in providers {
            let slug = provider.slug();
            let mark = BrandMark::provider(slug);
            let st = v
                .provider_states
                .get(&provider)
                .cloned()
                .unwrap_or(ProviderConnectionState::NotConnected);
            let cb_primary = on_action.clone();
            let cb_modal = on_action.clone();

            provider_list = provider_list.child(
                h_flex()
                    .id(SharedString::from(format!("sonori.voiceProvider.{slug}")))
                    .w_full()
                    .px(Space::md())
                    .py(Space::xs())
                    .rounded(Radius::base())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::sm())
                            .child(BrandTile::inline(mark))
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .font_weight(Font::ROW_TITLE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(provider_display_name(provider)),
                            )
                            .child(
                                Tag::secondary()
                                    .outline()
                                    .small()
                                    .child(st.status_text().to_string()),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::xs())
                            .when_some(st.primary_action(), |row, act| {
                                row.child(
                                    Button::new(SharedString::from(format!(
                                        "sonori.voiceProvider.{slug}.connect"
                                    )))
                                    .secondary()
                                    .xsmall()
                                    .label(act.title())
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_primary {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ClickVoiceProviderPrimaryAction(
                                                        provider,
                                                    ),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                                )
                            })
                            .when(provider.requires_api_key(), |row| {
                                row.child(
                                    Button::new(SharedString::from(format!(
                                        "sonori.voiceProvider.{slug}.menu"
                                    )))
                                    .ghost()
                                    .xsmall()
                                    .label("密钥…")
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_modal {
                                            cb(
                                                SettingsViewAction::OpenProviderSecretModal(
                                                    provider,
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                                )
                            }),
                    ),
            );
        }

        let forms = [SummaryForm::Short, SummaryForm::Standard, SummaryForm::Detailed];
        let form_idx = forms
            .iter()
            .position(|f| *f == v.summary_form)
            .unwrap_or(1);
        let cb_form = on_action.clone();
        let cb_sum_act = on_action.clone();

        let mut form_tabs = TabBar::new(AxIdentifier::SUMMARY_STYLE)
            .segmented()
            .small()
            .selected_index(form_idx);
        for f in forms {
            form_tabs = form_tabs.child(Tab::new().label(summary_form_label(f)));
        }
        form_tabs = form_tabs.on_click(move |&idx, window, cx| {
            if let Some(&form) = forms.get(idx) {
                if let Some(cb) = &cb_form {
                    cb(
                        SettingsViewAction::StepSettings(SettingsInteraction::SelectSummaryForm(
                            form,
                        )),
                        window,
                        cx,
                    );
                }
            }
        });

        let summary_btn_title = v
            .summary_state
            .primary_action()
            .map(ProviderAction::title)
            .unwrap_or("测试中…");

        v_flex()
            .id("sonori.settings.voices.pane")
            .w_full()
            .gap(Space::md())
            .child(
                div()
                    .text_size(Font::TITLE.size())
                    .font_weight(Font::HEADLINE.weight)
                    .text_color(cx.theme().foreground)
                    .child("声音服务商与摘要"),
            )
            .when_some(snapshot.secret_modal.clone(), |col, modal| {
                let provider = modal.provider;
                let draft = modal.draft_secret.clone();
                let cb_save = on_action.clone();
                let cb_cancel = on_action.clone();
                let cb_delete = on_action.clone();

                col.child(
                    v_flex()
                        .id("sonori.voiceProvider.secretModal")
                        .w_full()
                        .p(Space::md())
                        .gap(Space::sm())
                        .rounded(Radius::lg())
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(cx.theme().accent)
                        .child(
                            div()
                                .text_size(Font::HEADLINE.size())
                                .font_weight(Font::HEADLINE.weight)
                                .text_color(cx.theme().foreground)
                                .child(modal.title),
                        )
                        .when_some(widgets.secret_modal_input.clone(), |d, input| {
                            d.child(Input::new(&input).small())
                        })
                        .when_some(modal.error_message, |d, err| {
                            d.child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(Surface::caution(snapshot.appearance))
                                    .child(err),
                            )
                        })
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    h_flex().when(modal.has_existing_secret, |r| {
                                        r.child(
                                            Button::new("sonori.voiceProvider.secretModal.delete")
                                                .ghost()
                                                .xsmall()
                                                .label("从钥匙串删除")
                                                .on_click(move |_, window, cx| {
                                                    if let Some(cb) = &cb_delete {
                                                        cb(
                                                            SettingsViewAction::DeleteProviderSecret(
                                                                provider,
                                                            ),
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                }),
                                        )
                                    }),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(Space::xs())
                                        .child(
                                            Button::new("sonori.voiceProvider.secretModal.cancel")
                                                .ghost()
                                                .small()
                                                .label("取消")
                                                .on_click(move |_, window, cx| {
                                                    if let Some(cb) = &cb_cancel {
                                                        cb(
                                                            SettingsViewAction::DismissProviderSecretModal,
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                }),
                                        )
                                        .child(
                                            Button::new("sonori.voiceProvider.secretModal.save")
                                                .primary()
                                                .small()
                                                .label("保存到钥匙串并测试")
                                                .on_click(move |_, window, cx| {
                                                    if let Some(cb) = &cb_save {
                                                        cb(
                                                            SettingsViewAction::SubmitProviderSecret {
                                                                provider,
                                                                secret: draft.clone(),
                                                            },
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                }),
                                        ),
                                ),
                        ),
                )
            })
            .child(provider_list)
            .child(Separator::horizontal())
            .child(
                v_flex()
                    .w_full()
                    .p(Space::md())
                    .gap(Space::sm())
                    .rounded(Radius::lg())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .id(AxIdentifier::SUMMARY_STATUS)
                                    .text_size(Font::HEADLINE.size())
                                    .font_weight(Font::HEADLINE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(format!(
                                        "摘要文本服务 · {}",
                                        v.summary_state.status_text()
                                    )),
                            )
                            .child(
                                Button::new(AxIdentifier::SUMMARY_CONNECT)
                                    .secondary()
                                    .xsmall()
                                    .disabled(v.summary_state.primary_action().is_none())
                                    .label(summary_btn_title)
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_sum_act {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ClickSummaryPrimaryAction,
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("摘要服务商"),
                            )
                            .when_some(widgets.summary_provider_select.clone(), |r, sel| {
                                r.child(Select::new(&sel).small().w(px(180.0)))
                            }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("摘要详略"),
                            )
                            .child(form_tabs),
                    ),
            )
    }

    fn render_personas_tab(
        snapshot: &SettingsViewSnapshot,
        on_action: Option<SettingsActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let p = &snapshot.personas;
        let none_selected = p.global_persona_id.is_none();
        let cb_none = on_action.clone();

        let mut list = v_flex().w_full().gap(Space::xs());
        list = list.child(
            h_flex()
                .id(AxIdentifier::PERSONA_ROW_NONE)
                .w_full()
                .px(Space::md())
                .py(Space::xs())
                .rounded(Radius::base())
                .bg(if none_selected {
                    cx.theme().accent.opacity(Opacity::SELECTED)
                } else {
                    cx.theme().group_box
                })
                .border_1()
                .border_color(cx.theme().border)
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    if let Some(cb) = &cb_none {
                        cb(
                            SettingsViewAction::StepSettings(
                                SettingsInteraction::SelectGlobalPersona(None),
                            ),
                            window,
                            cx,
                        );
                    }
                })
                .child(
                    div()
                        .text_size(Font::BODY.size())
                        .font_weight(Font::ROW_TITLE.weight)
                        .text_color(cx.theme().foreground)
                        .child("无人设（直接播报）"),
                )
                .when(none_selected, |r| {
                    r.child(Tag::primary().small().child("当前全局"))
                }),
        );

        for card in &p.personas {
            let pid_select = card.id.clone();
            let pid_preview = card.id.clone();
            let is_selected = p.global_persona_id.as_deref() == Some(card.id.as_str());
            let cb_sel = on_action.clone();
            let cb_prev = on_action.clone();

            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("sonori.persona.row.{}", card.id)))
                    .w_full()
                    .px(Space::md())
                    .py(Space::xs())
                    .rounded(Radius::base())
                    .bg(if is_selected {
                        cx.theme().accent.opacity(Opacity::SELECTED)
                    } else {
                        cx.theme().group_box
                    })
                    .border_1()
                    .border_color(cx.theme().border)
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(cb) = &cb_sel {
                            cb(
                                SettingsViewAction::StepSettings(
                                    SettingsInteraction::SelectGlobalPersona(Some(
                                        pid_select.clone(),
                                    )),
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
                                    .text_size(Font::BODY.size())
                                    .font_weight(Font::ROW_TITLE.weight)
                                    .text_color(cx.theme().foreground)
                                    .child(card.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(Font::META.size())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(card.summary.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::xs())
                            .when(is_selected, |r| {
                                r.child(Tag::primary().small().child("当前全局"))
                            })
                            .child(
                                Button::new(SharedString::from(format!(
                                    "sonori.persona.preview.{}",
                                    card.id
                                )))
                                .ghost()
                                .xsmall()
                                .label("试听")
                                .on_click(move |_, window, cx| {
                                    if let Some(cb) = &cb_prev {
                                        cb(
                                            SettingsViewAction::StepSettings(
                                                SettingsInteraction::PreviewPersona(
                                                    pid_preview.clone(),
                                                ),
                                            ),
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                            ),
                    ),
            );
        }

        v_flex()
            .id(AxIdentifier::PERSONA_SETTINGS)
            .w_full()
            .gap(Space::md())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(Font::TITLE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("全局默认人设"),
                    )
                    .child(
                        Button::new(AxIdentifier::PERSONA_REVEAL)
                            .ghost()
                            .small()
                            .label("在访达中显示人设目录"),
                    ),
            )
            .child(list)
    }

    fn render_announce_tab(
        snapshot: &SettingsViewSnapshot,
        widgets: &ShellSettingsViewWidgets,
        on_action: Option<SettingsActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let g = &snapshot.general;
        let cb_start = on_action.clone();
        let cb_finish = on_action.clone();
        let cb_prefix = on_action.clone();
        let cb_intro = on_action.clone();
        let cb_quiet = on_action.clone();
        let cb_sample = on_action.clone();

        let prefix_modes = [
            PrefixMode::SpeakerName,
            PrefixMode::PlatformProject,
            PrefixMode::Custom,
        ];
        let mode_idx = prefix_modes
            .iter()
            .position(|m| *m == g.prefix_mode)
            .unwrap_or(1);
        let custom_prefix_copy = g.custom_prefix.clone();

        let mut prefix_tabs = TabBar::new(AxIdentifier::ANNOUNCE_PREFIX_MODE)
            .segmented()
            .small()
            .selected_index(mode_idx);
        for m in prefix_modes {
            prefix_tabs = prefix_tabs.child(Tab::new().label(m.title()));
        }
        prefix_tabs = prefix_tabs.on_click(move |&idx, window, cx| {
            if let Some(&mode) = prefix_modes.get(idx) {
                if let Some(cb) = &cb_prefix {
                    cb(
                        SettingsViewAction::StepSettings(SettingsInteraction::SetPrefixMode {
                            mode,
                            custom_prefix: custom_prefix_copy.clone(),
                        }),
                        window,
                        cx,
                    );
                }
            }
        });

        let quiet_start = g.quiet_start_hour;
        let quiet_end = g.quiet_end_hour;

        let mut muted_section = v_flex().w_full().gap(Space::xs());
        if g.muted_projects.is_empty() {
            muted_section = muted_section.child(
                div()
                    .id(AxIdentifier::ANNOUNCE_NONE_MUTED)
                    .text_size(Font::META.size())
                    .text_color(cx.theme().muted_foreground)
                    .child("当前没有已静音的项目。"),
            );
        } else {
            for entry in &g.muted_projects {
                let spk = entry.identity.clone();
                let token = entry.identity.drag_token();
                let cb_unmute = on_action.clone();
                muted_section = muted_section.child(
                    h_flex()
                        .id(SharedString::from(format!(
                            "sonori.settings.announce.muted.{token}"
                        )))
                        .w_full()
                        .px(Space::sm())
                        .py(Space::xs())
                        .rounded(Radius::base())
                        .bg(cx.theme().group_box)
                        .border_1()
                        .border_color(cx.theme().border)
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(Font::BODY.size())
                                .text_color(cx.theme().foreground)
                                .child(entry.display_name.clone()),
                        )
                        .child(
                            Button::new(SharedString::from(format!(
                                "sonori.settings.announce.unmute.{token}"
                            )))
                            .ghost()
                            .xsmall()
                            .label("取消静音")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_unmute {
                                    cb(
                                        SettingsViewAction::StepSettings(
                                            SettingsInteraction::UnmuteProjectSpeaker(spk.clone()),
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                        ),
                );
            }
        }

        v_flex()
            .id("sonori.settings.announce.pane")
            .w_full()
            .gap(Space::md())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(Font::TITLE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("播报规则与勿扰时段"),
                    )
                    .child(
                        Button::new(AxIdentifier::ANNOUNCE_SAMPLE)
                            .secondary()
                            .small()
                            .label("试听播报样例")
                            .on_click(move |_, window, cx| {
                                if let Some(cb) = &cb_sample {
                                    cb(
                                        SettingsViewAction::StepSettings(
                                            SettingsInteraction::PlayAnnouncementSample,
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .p(Space::md())
                    .gap(Space::sm())
                    .rounded(Radius::lg())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("任务开始时提示"),
                            )
                            .child(
                                Switch::new(AxIdentifier::ANNOUNCE_TURN_START)
                                    .checked(g.announces_turn_start)
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_start {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ToggleAnnounceTurnStart(
                                                        checked,
                                                    ),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(Separator::horizontal())
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("任务完成时播报"),
                            )
                            .child(
                                Switch::new(AxIdentifier::ANNOUNCE_TURN_FINISH)
                                    .checked(g.announces_turn_finish)
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_finish {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ToggleAnnounceTurnFinish(
                                                        checked,
                                                    ),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(Separator::horizontal())
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("开场白前缀"),
                            )
                            .child(prefix_tabs),
                    )
                    .when(g.prefix_mode == PrefixMode::Custom, |col| {
                        col.child(
                            div()
                                .id(AxIdentifier::ANNOUNCE_CUSTOM_PREFIX)
                                .w_full()
                                .when_some(widgets.custom_prefix_input.clone(), |d, input| {
                                    d.child(Input::new(&input).small())
                                }),
                        )
                    })
                    .child(Separator::horizontal())
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child("新会话首次发言先自我介绍"),
                            )
                            .child(
                                Switch::new(AxIdentifier::ANNOUNCE_INTRODUCE)
                                    .checked(g.introduces_sessions)
                                    .on_click(move |&checked, window, cx| {
                                        if let Some(cb) = &cb_intro {
                                            cb(
                                                SettingsViewAction::StepSettings(
                                                    SettingsInteraction::ToggleIntroduceSessions(
                                                        checked,
                                                    ),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                            ),
                    )
                    .child(Separator::horizontal())
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(Font::BODY.size())
                                    .text_color(cx.theme().foreground)
                                    .child(format!(
                                        "定时勿扰 ({:02}:00 – {:02}:00)",
                                        g.quiet_start_hour, g.quiet_end_hour
                                    )),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(Space::xs())
                                    .when_some(widgets.quiet_start_select.clone(), |r, sel| {
                                        r.child(Select::new(&sel).small().w(px(90.0)))
                                    })
                                    .when_some(widgets.quiet_end_select.clone(), |r, sel| {
                                        r.child(Select::new(&sel).small().w(px(90.0)))
                                    })
                                    .child(
                                        Switch::new(AxIdentifier::QUIET_HOURS_TOGGLE)
                                            .checked(g.quiet_hours_enabled)
                                            .on_click(move |&checked, window, cx| {
                                                if let Some(cb) = &cb_quiet {
                                                    cb(
                                                        SettingsViewAction::StepSettings(
                                                            SettingsInteraction::SetQuietHours {
                                                                enabled: checked,
                                                                start_hour: quiet_start,
                                                                end_hour: quiet_end,
                                                            },
                                                        ),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }),
                                    ),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(Space::xs())
                    .child(
                        div()
                            .text_size(Font::HEADLINE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("已静音项目"),
                    )
                    .child(muted_section),
            )
    }

    fn render_status_tab(
        snapshot: &SettingsViewSnapshot,
        on_action: Option<SettingsActionCallback>,
        cx: &App,
    ) -> impl IntoElement {
        let ov = &snapshot.status_overview;
        let pills = StatusFilterPill::ALL;
        let pill_idx = pills
            .iter()
            .position(|p| *p == ov.active_filter)
            .unwrap_or(0);
        let cb_pill = on_action.clone();

        let mut filter_bar = TabBar::new("sonori.settings.status.filters")
            .segmented()
            .small()
            .selected_index(pill_idx);
        for pill in pills {
            let count_suffix = match pill {
                StatusFilterPill::All => ov.fact_rows.len(),
                StatusFilterPill::Inconsistent => ov.mismatch_count,
                StatusFilterPill::OverLimit => ov.over_limit_count,
                StatusFilterPill::Unknown => ov.unknown_count,
            };
            filter_bar = filter_bar.child(
                Tab::new().label(format!("{} ({count_suffix})", pill.label())),
            );
        }
        filter_bar = filter_bar.on_click(move |&idx, window, cx| {
            if let Some(&pill) = pills.get(idx) {
                if let Some(cb) = &cb_pill {
                    cb(SettingsViewAction::SetStatusFilter(pill), window, cx);
                }
            }
        });

        let mut metrics_row = h_flex().w_full().gap(Space::sm());
        for card in &ov.memory_24h_metrics {
            metrics_row = metrics_row.child(
                v_flex()
                    .id(SharedString::from(format!(
                        "sonori.settings.status.metric.{}",
                        card.id
                    )))
                    .flex_1()
                    .p(Space::sm())
                    .gap(px(2.0))
                    .rounded(Radius::base())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(card.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(Font::TITLE.size())
                            .font_family(cx.theme().mono_font_family.clone())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child(card.value_mono.clone()),
                    )
                    .child(
                        div()
                            .text_size(Font::META.size())
                            .text_color(cx.theme().muted_foreground)
                            .child(card.subtitle.clone()),
                    ),
            );
        }

        let mut fact_table = v_flex().w_full().gap(Space::xs());
        for row in ov.visible_rows() {
            let cb_repair = on_action.clone();
            let verdict_tag = match row.verdict {
                StatusFactVerdict::Aligned => {
                    Tag::secondary().outline().small().child(row.verdict.label())
                }
                StatusFactVerdict::Mismatch | StatusFactVerdict::OverLimit => {
                    Tag::primary().small().child(row.verdict.label())
                }
                StatusFactVerdict::Unknown => {
                    Tag::secondary().small().child(row.verdict.label())
                }
            };

            fact_table = fact_table.child(
                h_flex()
                    .id(SharedString::from(format!(
                        "sonori.settings.status.fact.{}",
                        row.id
                    )))
                    .w_full()
                    .px(Space::md())
                    .py(Space::xs())
                    .rounded(Radius::base())
                    .bg(cx.theme().group_box)
                    .border_1()
                    .border_color(cx.theme().border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::sm())
                            .when_some(row.platform_id.clone(), |r, pid| {
                                r.child(BrandTile::inline(BrandMark::platform(&pid)))
                            })
                            .child(
                                v_flex()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .text_size(Font::BODY.size())
                                            .font_weight(Font::ROW_TITLE.weight)
                                            .text_color(cx.theme().foreground)
                                            .child(row.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(Font::META.size())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!(
                                                "{} · {}",
                                                row.configured_expectation, row.live_evidence
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(Space::xs())
                            .child(verdict_tag)
                            .when_some(row.repair_tab, |r, tab| {
                                r.child(
                                    Button::new(SharedString::from(format!(
                                        "sonori.settings.status.repair.{}",
                                        row.id
                                    )))
                                    .ghost()
                                    .xsmall()
                                    .label(format!("前往{}", tab.title()))
                                    .on_click(move |_, window, cx| {
                                        if let Some(cb) = &cb_repair {
                                            cb(
                                                SettingsViewAction::JumpToRepairTab(tab),
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
                                )
                            }),
                    ),
            );
        }

        v_flex()
            .id("sonori.settings.status.pane")
            .w_full()
            .gap(Space::md())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(Font::TITLE.size())
                            .font_weight(Font::HEADLINE.weight)
                            .text_color(cx.theme().foreground)
                            .child("四段链路证据与 24 小时健康"),
                    )
                    .child(filter_bar),
            )
            .child(metrics_row)
            .child(fact_table)
    }
}

impl RenderOnce for ShellSettingsElement {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let sidebar = Self::render_sidebar(self.snapshot.active_tab, self.on_action.clone(), cx);
        let body = match self.snapshot.active_tab {
            SettingsTab::General => {
                Self::render_general_tab(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
            SettingsTab::Platforms => Self::render_platforms_tab(
                &self.snapshot,
                &self.widgets,
                self.on_action.clone(),
                cx,
            )
            .into_any_element(),
            SettingsTab::Voices => Self::render_voices_tab(
                &self.snapshot,
                &self.widgets,
                self.on_action.clone(),
                cx,
            )
            .into_any_element(),
            SettingsTab::Personas => {
                Self::render_personas_tab(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
            SettingsTab::Announce => Self::render_announce_tab(
                &self.snapshot,
                &self.widgets,
                self.on_action.clone(),
                cx,
            )
            .into_any_element(),
            SettingsTab::Status => {
                Self::render_status_tab(&self.snapshot, self.on_action.clone(), cx)
                    .into_any_element()
            }
        };

        h_flex()
            .id(AxIdentifier::SETTINGS_WINDOW)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(sidebar)
            .child(
                div()
                    .id("sonori.settings.contentScroll")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .p(Space::lg())
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}

pub struct ShellSettingsView {
    pub snapshot: SettingsViewSnapshot,
    focus_handle: FocusHandle,
    widgets: ShellSettingsViewWidgets,
    on_action: Option<SettingsActionCallback>,
    _subscriptions: Vec<Subscription>,
}

impl ShellSettingsView {
    pub const KEY_CONTEXT: &'static str = "SonoriSettingsView";

    pub fn new(
        snapshot: SettingsViewSnapshot,
        on_action: Option<SettingsActionCallback>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let (widgets, subscriptions) = ShellSettingsViewWidgets::new_with_subscriptions(
            &snapshot,
            window,
            cx,
            |this, action, window, cx| {
                this.dispatch(action, window, cx);
            },
        );

        Self {
            snapshot,
            focus_handle,
            widgets,
            on_action,
            _subscriptions: subscriptions,
        }
    }

    pub fn update_snapshot(
        &mut self,
        snapshot: SettingsViewSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.widgets.sync_from_snapshot(&snapshot, window, cx);
        self.snapshot = snapshot;
        cx.notify();
    }

    fn dispatch(&mut self, action: SettingsViewAction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = &self.on_action {
            let cb = cb.clone();
            cb(action, window, cx);
        }
        cx.notify();
    }
}

impl Focusable for ShellSettingsView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ShellSettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = AppearanceMode::from_window_appearance(window.appearance());
        Theme::apply(mode, cx);

        let callback = self.on_action.clone();

        div()
            .size_full()
            .key_context(Self::KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &DismissSettingsModal, window, cx| {
                if this.snapshot.secret_modal.is_some() {
                    this.dispatch(SettingsViewAction::DismissProviderSecretModal, window, cx);
                } else if this.snapshot.shared_voice_drawer.is_some() {
                    this.dispatch(SettingsViewAction::CloseVoiceDrawer, window, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &CloseSettingsWindow, window, _| {
                window.remove_window();
            }))
            .child(
                ShellSettingsElement::new(self.snapshot.clone())
                    .with_widgets(self.widgets.clone())
                    .with_action_callback(callback),
            )
    }
}

pub struct SettingsWindowController {
    window_handle: Option<AnyWindowHandle>,
    view: Option<Entity<ShellSettingsView>>,
}

impl Default for SettingsWindowController {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsWindowController {
    pub const fn new() -> Self {
        Self {
            window_handle: None,
            view: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.window_handle.is_some()
    }

    pub fn window_options(title: &str, cx: &App) -> WindowOptions {
        let size = gpui_kit::size(px(Size::SETTINGS_WIDTH), px(Size::SETTINGS_HEIGHT));
        let bounds = Bounds::centered(None, size, cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(SharedString::from(title.to_string())),
                appears_transparent: true,
                traffic_light_position: Some(Point::new(px(14.0), px(14.0))),
            }),
            focus: true,
            show: true,
            kind: WindowKind::Normal,
            is_movable: true,
            is_resizable: false,
            is_minimizable: true,
            ..Default::default()
        }
    }

    pub fn open_or_focus(
        &mut self,
        snapshot: SettingsViewSnapshot,
        on_action: Option<SettingsActionCallback>,
        cx: &mut App,
    ) -> gpui_kit::Result<()> {
        if let Some(handle) = self.window_handle {
            let still_alive = cx.windows().contains(&handle);
            let view = self.view.clone();
            let snap_now = snapshot.clone();
            let synced = handle.update(cx, |_, window, cx| {
                window.activate_window();
                if let Some(v) = &view {
                    v.update(cx, |this, cx| {
                        this.update_snapshot(snap_now, window, cx);
                    });
                }
            });
            if synced.is_ok() {
                return Ok(());
            }
            if still_alive {
                let view = self.view.clone();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        window.activate_window();
                        if let Some(v) = &view {
                            v.update(cx, |this, cx| {
                                this.update_snapshot(snapshot, window, cx);
                            });
                        }
                    });
                });
                return Ok(());
            }
            self.window_handle = None;
            self.view = None;
        }

        let options = Self::window_options(&snapshot.window_title, cx);
        let (handle, view) = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| ShellSettingsView::new(snapshot, on_action, window, cx))
        })?;
        self.window_handle = Some(handle);
        self.view = Some(view);
        Ok(())
    }

    pub fn close(&mut self, cx: &mut App) -> bool {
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

    pub fn sync_snapshot(&mut self, snapshot: SettingsViewSnapshot, cx: &mut App) {
        if let Some(handle) = self.window_handle {
            let view = self.view.clone();
            let snap_now = snapshot.clone();
            let res = handle.update(cx, |_, window, cx| {
                if let Some(v) = &view {
                    v.update(cx, |this, cx| {
                        this.update_snapshot(snap_now, window, cx);
                    });
                }
            });
            if res.is_err() {
                let view = self.view.clone();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        if let Some(v) = &view {
                            v.update(cx, |this, cx| {
                                this.update_snapshot(snapshot, window, cx);
                            });
                        }
                    });
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LineupPreviewFixture;
    use sonori_contract::PlaybackPhase;

    fn sample_snapshot() -> ViewModelSnapshot {
        ViewModelSnapshot {
            playback_phase: PlaybackPhase::Idle,
            pending_queue_count: 2,
            active_report_ids: vec!["r1".to_string(), "r2".to_string()],
            enabled_platforms: vec!["codex".to_string(), "claude-code".to_string()],
        }
    }

    #[test]
    fn settings_window_geometry_and_six_tabs_map_orthogonally_to_contract_panels() {
        assert_eq!(
            (
                SettingsViewSnapshot::WINDOW_WIDTH_PT,
                SettingsViewSnapshot::WINDOW_HEIGHT_PT,
                SettingsViewSnapshot::SIDEBAR_WIDTH_PT
            ),
            (820.0, 620.0, 170.0)
        );
        assert_eq!(SettingsTab::ALL.len(), 6);
        assert_eq!(
            SettingsTab::ALL.map(SettingsTab::title),
            ["通用", "平台", "声音与摘要", "人设", "播报", "状态"]
        );
        assert_eq!(
            SettingsTab::ALL.map(SettingsTab::icon_name),
            [
                "gearshape",
                "tray.and.arrow.down",
                "waveform",
                "theatermasks",
                "megaphone",
                "waveform.path.ecg"
            ]
        );
        assert_eq!(
            SettingsTab::General.as_contract_panel(),
            SettingsPanelId::General
        );
        assert_eq!(
            SettingsTab::Announce.as_contract_panel(),
            SettingsPanelId::General
        );
        assert_eq!(
            SettingsTab::Status.as_contract_panel(),
            SettingsPanelId::General
        );
        assert_eq!(
            SettingsTab::Platforms.as_contract_panel(),
            SettingsPanelId::Sources
        );
        assert_eq!(
            SettingsTab::Voices.as_contract_panel(),
            SettingsPanelId::Voices
        );
        assert_eq!(
            SettingsTab::Personas.as_contract_panel(),
            SettingsPanelId::Personas
        );
    }

    #[test]
    fn platform_pinned_default_voice_opens_shared_lineup_voice_drawer_and_syncs_selection() {
        let mut shell = UiShellProjection {
            lineup_preview: Some(LineupPreviewFixture::seed()),
            ..UiShellProjection::default()
        };
        let mut view_state = SettingsViewState::default();
        let vm_snap = sample_snapshot();

        shell.apply_settings_view_action(
            &mut view_state,
            SettingsViewAction::OpenPlatformDefaultVoiceDrawer("codex".to_string()),
        );
        assert_eq!(view_state.active_tab, SettingsTab::Platforms);
        assert_eq!(shell.active_settings_panel, SettingsPanelId::Sources);
        assert_eq!(
            shell
                .voice_drawer
                .as_ref()
                .map(|(st, _)| &st.speaker),
            Some(&SpeakerIdentity::platform_speaker("codex"))
        );

        let snap = SettingsViewSnapshot::project_from_shell(
            &shell,
            &vm_snap,
            view_state.active_tab,
            view_state.status_filter,
            view_state.secret_modal.clone(),
        );
        let drawer = snap
            .shared_voice_drawer
            .as_ref()
            .expect("shared LineupVoiceDrawer snapshot present in Platforms detail");
        assert!(drawer.header.speaker.is_platform_speaker());
        assert_eq!(drawer.header.visible_tabs.len(), 4);

        let outcome = shell.apply_settings_view_action(
            &mut view_state,
            SettingsViewAction::DispatchVoiceDrawer(VoiceDrawerAction::Core(
                DrawerInteraction::PickCustomVoice {
                    voice_id: "qwen-cherry".to_string(),
                },
            )),
        );
        assert!(outcome.intents.contains(&UserIntent::SetSpeakerVoice {
            speaker: SpeakerIdentity::platform_speaker("codex"),
            voice_id: "qwen-cherry".to_string(),
        }));
        assert_eq!(
            shell
                .settings_state
                .sources
                .selected_detail
                .as_ref()
                .map(|d| d.default_voice_display_name.as_str()),
            Some("芊悦 Cherry")
        );

        shell.apply_settings_view_action(&mut view_state, SettingsViewAction::CloseVoiceDrawer);
        assert!(shell.voice_drawer.is_none());
    }

    #[test]
    fn nine_providers_keychain_secret_modal_lifecycle_and_summary_controls() {
        let mut shell = UiShellProjection::default();
        let mut view_state = SettingsViewState {
            active_tab: SettingsTab::Voices,
            ..SettingsViewState::default()
        };

        shell.apply_settings_view_action(
            &mut view_state,
            SettingsViewAction::OpenProviderSecretModal(VoiceProvider::Openai),
        );
        assert!(view_state.secret_modal.is_some());

        shell.apply_settings_view_action(
            &mut view_state,
            SettingsViewAction::SubmitProviderSecret {
                provider: VoiceProvider::Openai,
                secret: "   ".to_string(),
            },
        );
        assert_eq!(
            view_state
                .secret_modal
                .as_ref()
                .and_then(|m| m.error_message.as_deref()),
            Some("API 密钥不能为空")
        );

        let submit_outcome = shell.apply_settings_view_action(
            &mut view_state,
            SettingsViewAction::SubmitProviderSecret {
                provider: VoiceProvider::Openai,
                secret: "sk-test-openai-key".to_string(),
            },
        );
        assert!(view_state.secret_modal.is_none());
        assert_eq!(
            shell
                .settings_state
                .voices
                .provider_states
                .get(&VoiceProvider::Openai),
            Some(&ProviderConnectionState::SavedUntested { env_managed: false })
        );
        assert_eq!(
            submit_outcome.intents,
            vec![UserIntent::TriggerVoiceProviderAction {
                provider: VoiceProvider::Openai,
                action: ProviderAction::Test,
            }]
        );

        shell.apply_settings_view_action(
            &mut view_state,
            SettingsViewAction::DeleteProviderSecret(VoiceProvider::Openai),
        );
        assert_eq!(
            shell
                .settings_state
                .voices
                .provider_states
                .get(&VoiceProvider::Openai),
            Some(&ProviderConnectionState::NotConnected)
        );
    }

    #[test]
    fn status_tab_filter_pills_and_24h_metrics_filter_and_jump_to_repair_tab() {
        let mut shell = UiShellProjection::default();
        let mut view_state = SettingsViewState {
            active_tab: SettingsTab::Status,
            ..SettingsViewState::default()
        };
        let mut vm_snap = sample_snapshot();
        vm_snap.active_report_ids = (0..35).map(|i| format!("r-{i}")).collect();

        let snap_all = SettingsViewSnapshot::project_from_shell(
            &shell,
            &vm_snap,
            view_state.active_tab,
            StatusFilterPill::All,
            None,
        );
        assert_eq!(snap_all.status_overview.memory_24h_metrics.len(), 3);
        assert!(snap_all.status_overview.mismatch_count >= 1);
        assert_eq!(snap_all.status_overview.over_limit_count, 1);
        assert!(snap_all.status_overview.unknown_count >= 1);

        let snap_over = SettingsViewSnapshot::project_from_shell(
            &shell,
            &vm_snap,
            view_state.active_tab,
            StatusFilterPill::OverLimit,
            None,
        );
        let visible_over = snap_over.status_overview.visible_rows();
        assert_eq!(visible_over.len(), 1);
        assert_eq!(visible_over[0].id, "health.retention");

        let outcome = shell.apply_settings_view_action(
            &mut view_state,
            SettingsViewAction::JumpToRepairTab(SettingsTab::Platforms),
        );
        assert_eq!(view_state.active_tab, SettingsTab::Platforms);
        assert!(outcome.intents.contains(&UserIntent::SelectSettingsPanel {
            panel: SettingsPanelId::Sources,
        }));
    }
}
