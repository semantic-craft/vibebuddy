//! GPUI + gpui-component presentation layer (`MenuBarPanel`, `LineupWall`, `LineupVoiceDrawer`, `Settings`, `Capsule`).
//! Strictly consumes `sonori_contract::ViewModelSnapshot` and emits `sonori_contract::UserIntent`.
//! Never imports `sonori-ingest` or network clients directly.

use serde::{Deserialize, Serialize};
use sonori_contract::{
    canonical_platforms, AxIdentifier, OverriddenField, PlatformLink, PlaybackPhase, QuickPresetId,
    QuietMode, SettingsPanelId, ShellWindowId, SpeakerIdentity, UserIntent, ViewModelSnapshot,
    VoiceSource,
};
use std::collections::{BTreeMap, BTreeSet};

pub trait ViewProjection {
    fn render_snapshot(&mut self, snapshot: &ViewModelSnapshot) -> Vec<UserIntent>;
}

/// Typed `gpui-component` binding descriptors attached to Accessibility nodes so headless
/// verification can assert exact widget contracts without spinning up a GPU compositor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "widget", rename_all = "camelCase")]
pub enum GpuiComponentBinding {
    MenuTopStatusFocusTrap {
        focusable: bool,
        focus_effect_disabled: bool,
    },
    SegmentedTabs {
        active_tab: String,
        tabs: Vec<String>,
    },
    AccordionHeaderButton {
        field_id: String,
        expanded: bool,
    },
    InnerDisclosureButton {
        expanded: bool,
    },
    QuickPresetCard {
        preset: QuickPresetId,
        active: bool,
    },
    MonospacedSlider {
        formatted_value: String,
        min_milli: u16,
        max_milli: u16,
        current_milli: u16,
    },
    SearchInput {
        query: String,
    },
}

/// Inspectable Accessibility node exposed by GPUI views for `ShellSmokeAcceptance` and CUA drivers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibilityNode {
    pub identifier: Option<String>,
    pub role: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub enabled: bool,
    #[serde(default)]
    pub focusable: bool,
    #[serde(default)]
    pub focus_effect_disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_binding: Option<GpuiComponentBinding>,
    pub children: Vec<AccessibilityNode>,
}

impl AccessibilityNode {
    pub fn simple(
        identifier: Option<impl Into<String>>,
        role: impl Into<String>,
        label: impl Into<String>,
        enabled: bool,
        children: Vec<AccessibilityNode>,
    ) -> Self {
        Self {
            identifier: identifier.map(Into::into),
            role: role.into(),
            label: label.into(),
            value: None,
            enabled,
            focusable: false,
            focus_effect_disabled: false,
            component_binding: None,
            children,
        }
    }

    pub fn collect_identifiers(&self) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        self.collect_into(&mut ids);
        ids
    }

    pub fn find_by_identifier(&self, target: &str) -> Option<&AccessibilityNode> {
        if self.identifier.as_deref() == Some(target) {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find_by_identifier(target) {
                return Some(found);
            }
        }
        None
    }

    fn collect_into(&self, out: &mut BTreeSet<String>) {
        if let Some(id) = &self.identifier {
            out.insert(id.clone());
        }
        for child in &self.children {
            child.collect_into(out);
        }
    }
}

/// Inputs required to evaluate the 7-level `PanelStatus` precedence (`MenuBarShell.PanelStatus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelStatusInput {
    #[serde(default)]
    pub reading: bool,
    pub phase: PlaybackPhase,
    #[serde(default)]
    pub playing_voice_label: Option<String>,
    #[serde(default)]
    pub failure_message: Option<String>,
    #[serde(default)]
    pub failure_report_id: Option<String>,
    #[serde(default)]
    pub is_paused: bool,
    #[serde(default)]
    pub pending: usize,
    #[serde(default)]
    pub quiet: QuietMode,
    #[serde(default)]
    pub quiet_until_hour: Option<u8>,
    #[serde(default)]
    pub now_secs: i64,
}

/// Resolved top status row in the menu bar panel (`PanelStatus` in `MenuBarShell.swift`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelStatus {
    pub headline: String,
    pub line: Option<String>,
    pub ax_value: String,
    pub retry_report_id: Option<String>,
}

impl PanelStatus {
    pub fn resting(headline: &str, line: impl Into<String>) -> Self {
        let resolved_line = line.into();
        Self {
            headline: headline.to_string(),
            line: Some(resolved_line.clone()),
            ax_value: resolved_line,
            retry_report_id: None,
        }
    }

    pub fn resolve(input: &PanelStatusInput) -> Self {
        if input.reading || matches!(input.phase, PlaybackPhase::Speaking { .. }) {
            let ax_value = match input
                .playing_voice_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(v) => format!("播放中 · {v}"),
                None => "播放中".to_string(),
            };
            return Self {
                headline: "正在播报".to_string(),
                line: None,
                ax_value,
                retry_report_id: None,
            };
        }

        if matches!(input.phase, PlaybackPhase::Failed { .. }) {
            let msg = input
                .failure_message
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("播放失败")
                .to_string();
            let retry_id = input.failure_report_id.clone().or_else(|| {
                if let PlaybackPhase::Failed { report_id, .. } = &input.phase {
                    Some(report_id.clone())
                } else {
                    None
                }
            });
            return Self {
                headline: "播放失败".to_string(),
                line: Some(msg.clone()),
                ax_value: msg,
                retry_report_id: retry_id,
            };
        }

        if input.is_paused || matches!(input.phase, PlaybackPhase::Paused { .. }) {
            let line = if input.pending > 0 {
                format!("已暂停，{} 条待播；按「继续」播放", input.pending)
            } else {
                "已暂停；新回报先排队，按「继续」播放".to_string()
            };
            return Self::resting("已暂停", line);
        }

        match input.quiet {
            QuietMode::Manual => {
                return Self::resting("勿扰", "勿扰中，回报先排队");
            }
            QuietMode::Timed { until_secs } => {
                let rem_secs = (until_secs - input.now_secs).max(0);
                let minutes_left = ((rem_secs as f64) / 60.0).ceil().max(1.0) as i64;
                return Self::resting(
                    "静音中",
                    format!("静音中，约 {minutes_left} 分钟后恢复；回报先排队"),
                );
            }
            QuietMode::Off => {}
        }

        if let Some(hour) = input.quiet_until_hour {
            return Self::resting("勿扰", format!("勿扰到 {:02}:00", hour));
        }

        if input.pending > 0 {
            return Self::resting("等待播放", format!("{} 条等待播放", input.pending));
        }

        Self::resting("安静", "安静，等下一条回报")
    }
}

/// 15-minute timed mute button copy and enablement (`MuteControl` in `MenuBarShell.swift`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuteControl {
    pub title: String,
    pub label: String,
    pub value: String,
    pub enabled: bool,
}

impl MuteControl {
    pub fn resolve(quiet: &QuietMode, now_secs: i64) -> Self {
        match *quiet {
            QuietMode::Off => Self {
                title: "静音 15 分".to_string(),
                label: "静音 15 分钟".to_string(),
                value: "未静音".to_string(),
                enabled: true,
            },
            QuietMode::Manual => Self {
                title: "静音 15 分".to_string(),
                label: "静音 15 分钟".to_string(),
                value: "勿扰中，在下方「勿扰」关闭".to_string(),
                enabled: false,
            },
            QuietMode::Timed { until_secs } => {
                let rem = (until_secs - now_secs).max(0);
                Self {
                    title: "取消静音".to_string(),
                    label: "取消静音".to_string(),
                    value: format!("剩余 {:02}:{:02}", rem / 60, rem % 60),
                    enabled: true,
                }
            }
        }
    }
}

/// Empty-inbox guidance card in the menu bar panel (`MenuEmptyState` in `MenuBarShell.swift`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuEmptyState {
    pub title: String,
    pub symbol: String,
    pub detail: String,
    pub action: String,
}

impl MenuEmptyState {
    pub fn resolve(platforms: &[(String, PlatformLink)]) -> Self {
        let connected: Vec<&str> = platforms
            .iter()
            .filter(|(_, link)| link.is_connected())
            .map(|(name, _)| name.as_str())
            .collect();

        if connected.is_empty() {
            if platforms
                .iter()
                .any(|(_, link)| *link == PlatformLink::AwaitingPlugin)
            {
                return Self {
                    title: "等待 Cindy 回报".to_string(),
                    symbol: "tray".to_string(),
                    detail: "在 Cindy 导入 Sonori 插件，再完成一条新任务。".to_string(),
                    action: "设置平台…".to_string(),
                };
            }
            return Self {
                title: "等待第一条回报".to_string(),
                symbol: "tray".to_string(),
                detail: "安装平台 Hook，接收第一条回报。".to_string(),
                action: "设置平台…".to_string(),
            };
        }

        let names = if connected.len() > 3 {
            format!(
                "{}、{} 等 {} 个平台",
                connected[0],
                connected[1],
                connected.len()
            )
        } else {
            connected.join("、")
        };

        Self {
            title: format!("已接入 {names}"),
            symbol: "dot.radiowaves.left.and.right".to_string(),
            detail: "新任务开始和完成时会播报，最近几条列在这里。".to_string(),
            action: "查看平台…".to_string(),
        }
    }
}

/// Non-wrapping keyboard cursor anchored by report ID across the top 3 recent reports (`#357`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentCursor {
    pub selected_report_id: Option<String>,
}

impl RecentCursor {
    fn visible_slice(recent_report_ids: &[String]) -> &[String] {
        let limit = recent_report_ids.len().min(3);
        &recent_report_ids[..limit]
    }

    pub fn sync(&mut self, recent_report_ids: &[String]) {
        let top3 = Self::visible_slice(recent_report_ids);
        if let Some(current) = &self.selected_report_id {
            if !top3.iter().any(|id| id == current) {
                self.selected_report_id = top3.first().cloned();
            }
        }
    }

    pub fn move_down(&mut self, recent_report_ids: &[String]) {
        let top3 = Self::visible_slice(recent_report_ids);
        if top3.is_empty() {
            self.selected_report_id = None;
            return;
        }
        match self
            .selected_report_id
            .as_ref()
            .and_then(|sel| top3.iter().position(|id| id == sel))
        {
            Some(idx) => {
                let next = (idx + 1).min(top3.len() - 1);
                self.selected_report_id = Some(top3[next].clone());
            }
            None => {
                self.selected_report_id = Some(top3[0].clone());
            }
        }
    }

    pub fn move_up(&mut self, recent_report_ids: &[String]) {
        let top3 = Self::visible_slice(recent_report_ids);
        if top3.is_empty() {
            self.selected_report_id = None;
            return;
        }
        match self
            .selected_report_id
            .as_ref()
            .and_then(|sel| top3.iter().position(|id| id == sel))
        {
            Some(idx) => {
                let prev = idx.saturating_sub(1);
                self.selected_report_id = Some(top3[prev].clone());
            }
            None => {
                self.selected_report_id = Some(top3[0].clone());
            }
        }
    }

    pub fn sync_and_move(&mut self, recent_report_ids: &[String], delta: i8) -> Option<String> {
        self.sync(recent_report_ids);
        if delta > 0 {
            for _ in 0..delta {
                self.move_down(recent_report_ids);
            }
        } else if delta < 0 {
            for _ in 0..(-delta) {
                self.move_up(recent_report_ids);
            }
        }
        self.selected_report_id.clone()
    }
}

/// Complete menu bar popover projection combining status, mute control, empty state, and AX tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuBarPanel {
    pub status: PanelStatus,
    pub mute_control: MuteControl,
    pub empty_state: Option<MenuEmptyState>,
    pub recent_report_ids: Vec<String>,
    pub selected_report_id: Option<String>,
    pub ax_root: AccessibilityNode,
}

impl MenuBarPanel {
    pub fn resolve(
        status_input: &PanelStatusInput,
        platforms: &[(String, PlatformLink)],
        recent_report_ids: &[String],
        cursor: &RecentCursor,
    ) -> Self {
        let status = PanelStatus::resolve(status_input);
        let mute_control = MuteControl::resolve(&status_input.quiet, status_input.now_secs);
        let visible_recent: Vec<String> = recent_report_ids.iter().take(3).cloned().collect();
        let empty_state = if visible_recent.is_empty() {
            Some(MenuEmptyState::resolve(platforms))
        } else {
            None
        };
        let mut synced_cursor = cursor.clone();
        synced_cursor.sync(&visible_recent);

        // `#303`: Top status row absorbs initial focus with `focus_effect_disabled: true`
        // so pressing Space after opening the menu bar panel never triggers Pause by mistake.
        let phase_node = AccessibilityNode {
            identifier: Some(AxIdentifier::MENU_PHASE.to_string()),
            role: "AXStaticText".to_string(),
            label: status.headline.clone(),
            value: Some(status.ax_value.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: true,
            component_binding: Some(GpuiComponentBinding::MenuTopStatusFocusTrap {
                focusable: true,
                focus_effect_disabled: true,
            }),
            children: Vec::new(),
        };

        let is_paused =
            status_input.is_paused || matches!(status_input.phase, PlaybackPhase::Paused { .. });
        let is_manual_dnd = matches!(status_input.quiet, QuietMode::Manual);

        let mut children = vec![
            phase_node,
            AccessibilityNode::simple(
                Some(AxIdentifier::PANEL_PAUSE),
                "AXButton",
                if is_paused { "继续" } else { "暂停" },
                true,
                Vec::new(),
            ),
            AccessibilityNode::simple(
                Some(AxIdentifier::PANEL_SKIP),
                "AXButton",
                "跳过",
                true,
                Vec::new(),
            ),
            AccessibilityNode {
                identifier: Some("panelMute15m".to_string()),
                role: "AXButton".to_string(),
                label: mute_control.label.clone(),
                value: Some(mute_control.value.clone()),
                enabled: mute_control.enabled,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: None,
                children: Vec::new(),
            },
            AccessibilityNode::simple(
                Some(AxIdentifier::PANEL_QUIET),
                "AXButton",
                if is_manual_dnd {
                    "勿扰已开启"
                } else {
                    "勿扰"
                },
                true,
                Vec::new(),
            ),
            AccessibilityNode::simple(
                Some(AxIdentifier::PANEL_QUIT),
                "AXButton",
                "退出 Sonori",
                true,
                Vec::new(),
            ),
        ];

        if let Some(retry_id) = &status.retry_report_id {
            children.push(AccessibilityNode {
                identifier: Some("panelRetryReport".to_string()),
                role: "AXButton".to_string(),
                label: "重试".to_string(),
                value: Some(retry_id.clone()),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: None,
                children: Vec::new(),
            });
        }

        let ax_root = AccessibilityNode::simple(
            Some(ShellWindowId::MenuPanelPreview.ax_identifier()),
            "AXGroup",
            "Sonori 菜单面板",
            true,
            children,
        );

        Self {
            status,
            mute_control,
            empty_state,
            recent_report_ids: visible_recent,
            selected_report_id: synced_cursor.selected_report_id,
            ax_root,
        }
    }
}

/// Speaker voice provenance copy across card chip, drawer summary, and AX value (`#244`, `#319`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InheritanceCopy {
    pub chip: String,
    pub drawer_current_voice: String,
    pub ax_value: String,
}

impl InheritanceCopy {
    pub fn resolve(
        speaker: &SpeakerIdentity,
        voice_display_name: &str,
        source: &VoiceSource,
        followed_speaker_display_name: Option<&str>,
    ) -> Self {
        if speaker.is_platform_speaker() {
            let label = format!("平台默认 · {voice_display_name}");
            return Self {
                chip: label.clone(),
                drawer_current_voice: format!("{voice_display_name}（平台默认）"),
                ax_value: label,
            };
        }

        match source {
            VoiceSource::Own => Self {
                chip: voice_display_name.to_string(),
                drawer_current_voice: voice_display_name.to_string(),
                ax_value: format!("音色 {voice_display_name}"),
            },
            VoiceSource::PlatformDefault => {
                let label = format!("跟随平台默认 · {voice_display_name}");
                Self {
                    chip: label.clone(),
                    drawer_current_voice: format!("{voice_display_name}（跟随平台默认）"),
                    ax_value: label,
                }
            }
            VoiceSource::Speaker(target) if target.is_platform_speaker() => {
                let label = format!("跟随平台默认 · {voice_display_name}");
                Self {
                    chip: label.clone(),
                    drawer_current_voice: format!("{voice_display_name}（跟随平台默认）"),
                    ax_value: label,
                }
            }
            VoiceSource::Speaker(target) => {
                let followed = followed_speaker_display_name
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(target.session_id.as_str());
                let label = format!("跟随 {followed} · {voice_display_name}");
                Self {
                    chip: label.clone(),
                    drawer_current_voice: format!("{voice_display_name}（跟随 {followed}）"),
                    ax_value: label,
                }
            }
        }
    }

    pub fn format_setting_summary(
        platform_name: &str,
        overridden_fields: &BTreeSet<OverriddenField>,
    ) -> String {
        if overridden_fields.is_empty() {
            format!("跟随 {platform_name} 默认")
        } else {
            let names: Vec<&str> = overridden_fields.iter().map(|f| f.label()).collect();
            format!("单独设置：{}", names.join("、"))
        }
    }
}

/// Speaker playback standing badge and spoken AX description (`#318`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeakerStanding {
    Muted,
    Manual,
    Reading,
    Paused,
    Automatic,
}

impl SpeakerStanding {
    pub fn compute(is_muted: bool, is_manual: bool, is_speaking: bool, is_paused: bool) -> Self {
        if is_muted {
            Self::Muted
        } else if is_manual {
            Self::Manual
        } else if is_speaking {
            Self::Reading
        } else if is_paused {
            Self::Paused
        } else {
            Self::Automatic
        }
    }

    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Muted => Some("已静音 · 只记不播"),
            Self::Manual => Some("手动朗读"),
            Self::Reading => Some("正在朗读"),
            Self::Paused => Some("朗读已暂停"),
            Self::Automatic => None,
        }
    }

    pub fn spoken(self) -> &'static str {
        match self {
            Self::Muted => "项目已静音，回报只记不播",
            Self::Manual => "手动朗读，收到回报不自动播",
            Self::Reading => "正在朗读",
            Self::Paused => "朗读已暂停",
            Self::Automatic => "自动朗读",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Muted => "speaker.slash",
            Self::Manual => "hand.raised",
            Self::Reading | Self::Paused => "waveform",
            Self::Automatic => "speaker.wave.2",
        }
    }
}

/// Candidate speaker entry evaluated by `LineupWall::project`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupSpeakerCandidate {
    pub identity: SpeakerIdentity,
    pub display_name: String,
    pub voice_display_name: String,
    pub voice_source: VoiceSource,
    #[serde(default)]
    pub followed_speaker_display_name: Option<String>,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub is_active_session: bool,
    #[serde(default)]
    pub is_merged_into_project_or_platform: bool,
    #[serde(default)]
    pub is_muted: bool,
    #[serde(default)]
    pub is_manual: bool,
    #[serde(default)]
    pub is_speaking: bool,
    #[serde(default)]
    pub is_paused: bool,
    #[serde(default)]
    pub opening_prefix: Option<String>,
}

/// Projected speaker card on `LineupWall`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupCard {
    pub identity: SpeakerIdentity,
    pub display_name: String,
    pub platform_id: String,
    pub platform_name: String,
    pub is_pinned: bool,
    pub inheritance: InheritanceCopy,
    pub standing: SpeakerStanding,
    pub standing_label: Option<String>,
    pub standing_spoken: String,
    pub standing_symbol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_prefix: Option<String>,
}

/// Projected platform section on `LineupWall`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupPlatformGroup {
    pub platform_id: String,
    pub platform_name: String,
    pub cards: Vec<LineupCard>,
}

/// Projected `LineupWall` (`⌘L`) grouped by canonical platform order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupWall {
    pub show_ended: bool,
    pub search_query: String,
    pub groups: Vec<LineupPlatformGroup>,
}

impl LineupWall {
    pub fn project(
        enabled_platforms: &BTreeSet<String>,
        candidates: &[LineupSpeakerCandidate],
        show_ended: bool,
        search_query: &str,
    ) -> Self {
        let needle = search_query.trim().to_lowercase();
        let mut groups = Vec::new();

        for platform in canonical_platforms() {
            if !enabled_platforms.contains(&platform.id) {
                continue;
            }

            let mut matching: Vec<&LineupSpeakerCandidate> = candidates
                .iter()
                .filter(|c| c.identity.source == platform.id)
                .filter(|c| {
                    let is_individual_session =
                        !c.identity.is_platform_speaker() && !c.identity.is_project_speaker();
                    !(is_individual_session && c.is_merged_into_project_or_platform)
                })
                .filter(|c| {
                    let is_active_entry = c.identity.is_platform_speaker()
                        || c.identity.is_project_speaker()
                        || c.is_pinned
                        || c.is_active_session;
                    if show_ended {
                        !is_active_entry
                    } else {
                        is_active_entry
                    }
                })
                .filter(|c| {
                    if needle.is_empty() {
                        true
                    } else {
                        c.display_name.to_lowercase().contains(&needle)
                            || platform.name.to_lowercase().contains(&needle)
                            || c.voice_display_name.to_lowercase().contains(&needle)
                    }
                })
                .collect();

            matching.sort_by(|a, b| {
                b.is_pinned
                    .cmp(&a.is_pinned)
                    .then_with(|| {
                        a.display_name
                            .to_lowercase()
                            .cmp(&b.display_name.to_lowercase())
                    })
                    .then_with(|| a.display_name.cmp(&b.display_name))
                    .then_with(|| a.identity.session_id.cmp(&b.identity.session_id))
            });

            if !matching.is_empty() {
                let cards = matching
                    .into_iter()
                    .map(|c| {
                        let inheritance = InheritanceCopy::resolve(
                            &c.identity,
                            &c.voice_display_name,
                            &c.voice_source,
                            c.followed_speaker_display_name.as_deref(),
                        );
                        let standing = SpeakerStanding::compute(
                            c.is_muted,
                            c.is_manual,
                            c.is_speaking,
                            c.is_paused,
                        );
                        LineupCard {
                            identity: c.identity.clone(),
                            display_name: c.display_name.clone(),
                            platform_id: platform.id.clone(),
                            platform_name: platform.name.clone(),
                            is_pinned: c.is_pinned,
                            inheritance,
                            standing,
                            standing_label: standing.label().map(str::to_string),
                            standing_spoken: standing.spoken().to_string(),
                            standing_symbol: standing.symbol().to_string(),
                            opening_prefix: c.opening_prefix.clone(),
                        }
                    })
                    .collect();

                groups.push(LineupPlatformGroup {
                    platform_id: platform.id,
                    platform_name: platform.name,
                    cards,
                });
            }
        }

        Self {
            show_ended,
            search_query: search_query.to_string(),
            groups,
        }
    }
}

/// Deterministic fixture seeded when `--ui-smoke-test` + `--lineup-preview` are active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupPreviewFixture {
    pub enabled_platforms: BTreeSet<String>,
    pub global_persona_id: String,
    pub candidates: Vec<LineupSpeakerCandidate>,
}

impl LineupPreviewFixture {
    pub fn seed() -> Self {
        let platforms = canonical_platforms();
        let enabled_platforms: BTreeSet<String> = platforms.iter().map(|p| p.id.clone()).collect();
        let mut candidates = Vec::new();

        for p in &platforms {
            candidates.push(LineupSpeakerCandidate {
                identity: SpeakerIdentity::platform_speaker(&p.id),
                display_name: p.name.clone(),
                voice_display_name: "晓晓".to_string(),
                voice_source: VoiceSource::PlatformDefault,
                followed_speaker_display_name: None,
                is_pinned: false,
                is_active_session: true,
                is_merged_into_project_or_platform: false,
                is_muted: false,
                is_manual: false,
                is_speaking: false,
                is_paused: false,
                opening_prefix: None,
            });
        }

        candidates.push(LineupSpeakerCandidate {
            identity: SpeakerIdentity {
                source: "claude-code".to_string(),
                session_id: "project:/fixture/sonori".to_string(),
            },
            display_name: "sonori".to_string(),
            voice_display_name: "云希".to_string(),
            voice_source: VoiceSource::Own,
            followed_speaker_display_name: None,
            is_pinned: true,
            is_active_session: true,
            is_merged_into_project_or_platform: false,
            is_muted: false,
            is_manual: false,
            is_speaking: false,
            is_paused: false,
            opening_prefix: None,
        });

        candidates.push(LineupSpeakerCandidate {
            identity: SpeakerIdentity {
                source: "codex".to_string(),
                session_id: "project:/fixture/sonori".to_string(),
            },
            display_name: "sonori".to_string(),
            voice_display_name: "晓晓".to_string(),
            voice_source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker("codex")),
            followed_speaker_display_name: Some("Codex".to_string()),
            is_pinned: true,
            is_active_session: true,
            is_merged_into_project_or_platform: false,
            is_muted: false,
            is_manual: false,
            is_speaking: false,
            is_paused: false,
            opening_prefix: None,
        });

        candidates.push(LineupSpeakerCandidate {
            identity: SpeakerIdentity {
                source: "codex".to_string(),
                session_id: "project:/fixture/xw-skills".to_string(),
            },
            display_name: "xw-skills".to_string(),
            voice_display_name: "晓晓".to_string(),
            voice_source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker("codex")),
            followed_speaker_display_name: Some("Codex".to_string()),
            is_pinned: false,
            is_active_session: true,
            is_merged_into_project_or_platform: false,
            is_muted: true,
            is_manual: false,
            is_speaking: false,
            is_paused: false,
            opening_prefix: Some("小 X 报告".to_string()),
        });

        Self {
            enabled_platforms,
            global_persona_id: "sajiao".to_string(),
            candidates,
        }
    }
}

/// Top-level tabs in `LineupVoiceDrawer` (`ax("tabs")`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceDrawerTab {
    Voice,
    Announcement,
    Sessions,
    Advanced,
}

impl VoiceDrawerTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Voice => "声音",
            Self::Announcement => "播报",
            Self::Sessions => "对话",
            Self::Advanced => "高级",
        }
    }

    pub fn visible_tabs(speaker: &SpeakerIdentity) -> Vec<Self> {
        if speaker.is_platform_speaker() || speaker.is_project_speaker() {
            vec![Self::Voice, Self::Announcement, Self::Sessions, Self::Advanced]
        } else {
            vec![Self::Voice, Self::Announcement, Self::Advanced]
        }
    }
}

/// Single-expansion accordion sections inside the `Voice` tab (`LineupVoiceDrawer.ComboField`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ComboField {
    Voice,
    Persona,
    Delivery,
    Shape,
}

impl ComboField {
    pub const ALL: [Self; 4] = [Self::Voice, Self::Persona, Self::Delivery, Self::Shape];

    pub fn title(self) -> &'static str {
        match self {
            Self::Voice => "音色",
            Self::Persona => "人设",
            Self::Delivery => "演绎",
            Self::Shape => "播报内容",
        }
    }

    pub fn container_ax_id(self) -> &'static str {
        match self {
            Self::Voice => AxIdentifier::COMBO_VOICE,
            Self::Persona => AxIdentifier::COMBO_PERSONA,
            Self::Delivery => AxIdentifier::COMBO_DELIVERY,
            Self::Shape => AxIdentifier::COMBO_SHAPE,
        }
    }

    pub fn toggle_ax_id(self) -> &'static str {
        match self {
            Self::Voice => AxIdentifier::COMBO_VOICE_TOGGLE,
            Self::Persona => AxIdentifier::COMBO_PERSONA_TOGGLE,
            Self::Delivery => AxIdentifier::COMBO_DELIVERY_TOGGLE,
            Self::Shape => AxIdentifier::COMBO_SHAPE_TOGGLE,
        }
    }
}

/// Provenance badge rendered on each `ComboField` accordion header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum SourceBadge {
    Preset(String),
    Edited,
    Inherited,
    Custom,
}

impl SourceBadge {
    pub fn label(&self) -> Option<String> {
        match self {
            Self::Preset(name) => Some(format!("来自{name}")),
            Self::Edited => Some("已单独改".to_string()),
            Self::Inherited => Some("跟随".to_string()),
            Self::Custom => None,
        }
    }
}

/// Interactive state of `LineupVoiceDrawer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupVoiceDrawerState {
    pub speaker: SpeakerIdentity,
    pub selected_tab: VoiceDrawerTab,
    pub expanded_field: Option<ComboField>,
    pub choosing_voice: bool,
    pub rate_milli: u16,
    pub volume_milli: u16,
    pub active_preset: Option<QuickPresetId>,
    #[serde(default)]
    pub edited_combo_fields: BTreeSet<ComboField>,
}

impl LineupVoiceDrawerState {
    pub fn new(speaker: SpeakerIdentity) -> Self {
        Self {
            speaker,
            selected_tab: VoiceDrawerTab::Voice,
            expanded_field: Some(ComboField::Voice),
            choosing_voice: true,
            rate_milli: 500,
            volume_milli: 1000,
            active_preset: None,
            edited_combo_fields: BTreeSet::new(),
        }
    }
}

/// User interactions handled by `LineupVoiceDrawer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", content = "payload", rename_all = "camelCase")]
pub enum DrawerInteraction {
    SelectTab(VoiceDrawerTab),
    ToggleComboField(ComboField),
    ToggleInnerVoicePicker,
    SelectQuickPreset(QuickPresetId),
    PickCustomVoice { voice_id: String },
    RestoreDefaultVoice,
    SetRateMilli(u16),
    SetVolumeMilli(u16),
}

/// Domain context supplied to project `LineupVoiceDrawer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDrawerContext {
    pub platform_name: String,
    pub voice_display_name: String,
    pub voice_source: VoiceSource,
    #[serde(default)]
    pub followed_speaker_display_name: Option<String>,
    #[serde(default)]
    pub overridden_fields: BTreeSet<OverriddenField>,
    #[serde(default)]
    pub language_incompatible: bool,
}

/// Projected view state and Accessibility tree for `LineupVoiceDrawer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineupVoiceDrawerProjection {
    pub visible_tabs: Vec<VoiceDrawerTab>,
    pub selected_tab: VoiceDrawerTab,
    pub expanded_field: Option<ComboField>,
    pub choosing_voice: bool,
    pub combo_section_title: String,
    pub current_voice_summary: String,
    pub setting_summary: String,
    pub formatted_rate: String,
    pub formatted_volume: String,
    pub language_warning: Option<String>,
    pub field_badges: BTreeMap<ComboField, Option<String>>,
    pub ax_root: AccessibilityNode,
}

pub struct LineupVoiceDrawer;

impl LineupVoiceDrawer {
    pub const LANGUAGE_WARNING_TEXT: &'static str =
        "朗读语言与音色不兼容，请改选对应语言的音色或朗读语言。";

    /// Rate slider (`[250, 750]` milli -> `0.5×`..`1.5×`) formatted with U+00D7 (`×`).
    pub fn format_rate(rate_milli: u16) -> String {
        let clamped = rate_milli.clamp(250, 750);
        let multiplier = (clamped as f64 / 1000.0) * 2.0;
        format!("{multiplier:.1}\u{00d7}")
    }

    /// Volume slider (`[0, 1000]` milli -> `0%`..`100%`).
    pub fn format_volume(volume_milli: u16) -> String {
        let clamped = volume_milli.clamp(0, 1000);
        let percent = (clamped as f64 / 10.0).round() as i32;
        format!("{percent}%")
    }

    pub fn format_combo_title(active_preset: Option<QuickPresetId>, edited_count: usize) -> String {
        match active_preset {
            None => "当前组合".to_string(),
            Some(preset) if edited_count == 0 => {
                format!("当前组合（来自 {}）", preset.title())
            }
            Some(preset) => format!(
                "当前组合（来自 {}（已改 {} 项））",
                preset.title(),
                edited_count
            ),
        }
    }

    pub fn step(
        state: &mut LineupVoiceDrawerState,
        interaction: DrawerInteraction,
    ) -> Vec<UserIntent> {
        match interaction {
            DrawerInteraction::SelectTab(tab) => {
                if VoiceDrawerTab::visible_tabs(&state.speaker).contains(&tab) {
                    state.selected_tab = tab;
                }
                Vec::new()
            }
            DrawerInteraction::ToggleComboField(field) => {
                if state.expanded_field == Some(field) {
                    state.expanded_field = None;
                } else {
                    state.expanded_field = Some(field);
                }
                Vec::new()
            }
            DrawerInteraction::ToggleInnerVoicePicker => {
                // `#371`: Custom button header isolates inner voice-picker disclosure so
                // toggling `choosing_voice` never collapses outer `ComboField::Voice`.
                state.choosing_voice = !state.choosing_voice;
                Vec::new()
            }
            DrawerInteraction::SelectQuickPreset(preset) => {
                state.active_preset = Some(preset);
                state.edited_combo_fields.clear();
                vec![UserIntent::ApplyQuickPreset {
                    speaker: state.speaker.clone(),
                    preset,
                }]
            }
            DrawerInteraction::PickCustomVoice { voice_id } => {
                if state.active_preset.is_some() {
                    state.edited_combo_fields.insert(ComboField::Voice);
                }
                vec![UserIntent::SetSpeakerVoice {
                    speaker: state.speaker.clone(),
                    voice_id,
                }]
            }
            DrawerInteraction::RestoreDefaultVoice => {
                state.edited_combo_fields.remove(&ComboField::Voice);
                vec![UserIntent::FollowPlatformVoice {
                    speaker: state.speaker.clone(),
                }]
            }
            DrawerInteraction::SetRateMilli(milli) => {
                let clamped = milli.clamp(250, 750);
                state.rate_milli = clamped;
                vec![UserIntent::SetSpeakerRate {
                    speaker: state.speaker.clone(),
                    rate_milli: clamped,
                }]
            }
            DrawerInteraction::SetVolumeMilli(milli) => {
                let clamped = milli.clamp(0, 1000);
                state.volume_milli = clamped;
                vec![UserIntent::SetSpeakerVolume {
                    speaker: state.speaker.clone(),
                    volume_milli: clamped,
                }]
            }
        }
    }

    pub fn project(
        state: &LineupVoiceDrawerState,
        ctx: &VoiceDrawerContext,
    ) -> LineupVoiceDrawerProjection {
        let visible_tabs = VoiceDrawerTab::visible_tabs(&state.speaker);
        let selected_tab = if visible_tabs.contains(&state.selected_tab) {
            state.selected_tab
        } else {
            VoiceDrawerTab::Voice
        };
        let inheritance = InheritanceCopy::resolve(
            &state.speaker,
            &ctx.voice_display_name,
            &ctx.voice_source,
            ctx.followed_speaker_display_name.as_deref(),
        );
        let setting_summary =
            InheritanceCopy::format_setting_summary(&ctx.platform_name, &ctx.overridden_fields);
        let combo_section_title =
            Self::format_combo_title(state.active_preset, state.edited_combo_fields.len());
        let formatted_rate = Self::format_rate(state.rate_milli);
        let formatted_volume = Self::format_volume(state.volume_milli);
        let language_warning = if ctx.language_incompatible {
            Some(Self::LANGUAGE_WARNING_TEXT.to_string())
        } else {
            None
        };

        let mut field_badges = BTreeMap::new();
        for field in ComboField::ALL {
            let badge = if state.edited_combo_fields.contains(&field) {
                SourceBadge::Edited
            } else if let Some(preset) = state.active_preset {
                if preset == QuickPresetId::ShapeAction && field != ComboField::Shape {
                    SourceBadge::Inherited
                } else {
                    SourceBadge::Preset(preset.title().to_string())
                }
            } else if field == ComboField::Voice && matches!(ctx.voice_source, VoiceSource::Own) {
                SourceBadge::Custom
            } else {
                SourceBadge::Inherited
            };
            field_badges.insert(field, badge.label());
        }

        let tabs_node = AccessibilityNode {
            identifier: Some(AxIdentifier::DRAWER_TABS.to_string()),
            role: "AXTabGroup".to_string(),
            label: "声音侧栏分组".to_string(),
            value: Some(selected_tab.title().to_string()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: Some(GpuiComponentBinding::SegmentedTabs {
                active_tab: selected_tab.title().to_string(),
                tabs: visible_tabs
                    .iter()
                    .map(|t| t.title().to_string())
                    .collect(),
            }),
            children: Vec::new(),
        };

        let mut drawer_children = vec![
            tabs_node,
            AccessibilityNode::simple(
                Some(AxIdentifier::PREVIEW_BUTTON),
                "AXButton",
                "试听",
                true,
                Vec::new(),
            ),
            AccessibilityNode::simple(
                Some(AxIdentifier::INHERITANCE_RESET),
                "AXButton",
                setting_summary.clone(),
                !ctx.overridden_fields.is_empty(),
                Vec::new(),
            ),
        ];

        if let Some(warn) = &language_warning {
            drawer_children.push(AccessibilityNode::simple(
                Some(AxIdentifier::LANGUAGE_WARNING),
                "AXStaticText",
                warn.clone(),
                true,
                Vec::new(),
            ));
        }

        for preset in QuickPresetId::ALL {
            drawer_children.push(AccessibilityNode {
                identifier: Some(preset.ax_id().to_string()),
                role: "AXButton".to_string(),
                label: preset.title().to_string(),
                value: Some(preset.subtitle().to_string()),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: Some(GpuiComponentBinding::QuickPresetCard {
                    preset,
                    active: state.active_preset == Some(preset),
                }),
                children: Vec::new(),
            });
        }

        for field in ComboField::ALL {
            let is_expanded = state.expanded_field == Some(field);
            let badge_val = field_badges.get(&field).and_then(|b| b.clone());
            let toggle_node = AccessibilityNode {
                identifier: Some(field.toggle_ax_id().to_string()),
                role: "AXButton".to_string(),
                label: field.title().to_string(),
                value: badge_val,
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: Some(GpuiComponentBinding::AccordionHeaderButton {
                    field_id: field.container_ax_id().to_string(),
                    expanded: is_expanded,
                }),
                children: Vec::new(),
            };

            let mut section_children = vec![toggle_node];
            if is_expanded && field == ComboField::Voice {
                section_children.push(AccessibilityNode {
                    identifier: Some("combo.voice.innerPickerToggle".to_string()),
                    role: "AXButton".to_string(),
                    label: inheritance.drawer_current_voice.clone(),
                    value: Some(inheritance.ax_value.clone()),
                    enabled: true,
                    focusable: true,
                    focus_effect_disabled: false,
                    component_binding: Some(GpuiComponentBinding::InnerDisclosureButton {
                        expanded: state.choosing_voice,
                    }),
                    children: Vec::new(),
                });
                section_children.push(AccessibilityNode::simple(
                    Some(AxIdentifier::FOLLOW_VOICE),
                    "AXButton",
                    "恢复默认",
                    matches!(ctx.voice_source, VoiceSource::Own),
                    Vec::new(),
                ));
            }

            drawer_children.push(AccessibilityNode::simple(
                Some(field.container_ax_id()),
                "AXGroup",
                field.title(),
                true,
                section_children,
            ));
        }

        drawer_children.push(AccessibilityNode {
            identifier: Some(AxIdentifier::RATE_SLIDER.to_string()),
            role: "AXSlider".to_string(),
            label: "语速".to_string(),
            value: Some(formatted_rate.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: Some(GpuiComponentBinding::MonospacedSlider {
                formatted_value: formatted_rate.clone(),
                min_milli: 250,
                max_milli: 750,
                current_milli: state.rate_milli.clamp(250, 750),
            }),
            children: Vec::new(),
        });

        drawer_children.push(AccessibilityNode {
            identifier: Some(AxIdentifier::VOLUME_SLIDER.to_string()),
            role: "AXSlider".to_string(),
            label: "音量".to_string(),
            value: Some(formatted_volume.clone()),
            enabled: true,
            focusable: true,
            focus_effect_disabled: false,
            component_binding: Some(GpuiComponentBinding::MonospacedSlider {
                formatted_value: formatted_volume.clone(),
                min_milli: 0,
                max_milli: 1000,
                current_milli: state.volume_milli.clamp(0, 1000),
            }),
            children: Vec::new(),
        });

        let ax_root = AccessibilityNode::simple(
            Some("lineupVoiceDrawer"),
            "AXGroup",
            "声音抽屉",
            true,
            drawer_children,
        );

        LineupVoiceDrawerProjection {
            visible_tabs,
            selected_tab,
            expanded_field: state.expanded_field,
            choosing_voice: state.choosing_voice,
            combo_section_title,
            current_voice_summary: inheritance.drawer_current_voice,
            setting_summary,
            formatted_rate,
            formatted_volume,
            language_warning,
            field_badges,
            ax_root,
        }
    }

    pub fn step_and_project(
        state: &mut LineupVoiceDrawerState,
        interaction: DrawerInteraction,
        ctx: &VoiceDrawerContext,
    ) -> (LineupVoiceDrawerProjection, Vec<UserIntent>) {
        let intents = Self::step(state, interaction);
        let projection = Self::project(state, ctx);
        (projection, intents)
    }
}

/// Menu command registration inspected by shortcut smoke checks (`NSMenu` equivalents).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuCommandSpec {
    pub title: String,
    pub key_equivalent: String,
    pub command_modifier: bool,
    pub shift_modifier: bool,
    pub enabled: bool,
}

/// Window-level chrome invariants (`ShellSmokeAcceptance`: unified toolbar + zoom button policy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowChrome {
    pub window_id: ShellWindowId,
    pub ax_identifier: String,
    pub title: String,
    pub unified_toolbar: bool,
    pub zoom_disabled: bool,
    pub ax_root: AccessibilityNode,
}

/// GPUI shell projection over `ViewModelSnapshot` for `MenuBarPanel`, `LineupWall`, and `SettingsWindow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiShellProjection {
    pub active_settings_panel: SettingsPanelId,
    pub manual_dnd: bool,
    pub search_query: String,
    pub show_ended_speakers: bool,
    pub recent_cursor: RecentCursor,
    pub lineup_preview: Option<LineupPreviewFixture>,
    pub voice_drawer: Option<(LineupVoiceDrawerState, VoiceDrawerContext)>,
    pub pending_intents: Vec<UserIntent>,
    pub last_snapshot: Option<ViewModelSnapshot>,
}

impl Default for UiShellProjection {
    fn default() -> Self {
        Self {
            active_settings_panel: SettingsPanelId::General,
            manual_dnd: false,
            search_query: String::new(),
            show_ended_speakers: false,
            recent_cursor: RecentCursor::default(),
            lineup_preview: None,
            voice_drawer: None,
            pending_intents: Vec::new(),
            last_snapshot: None,
        }
    }
}

impl UiShellProjection {
    pub fn queue_intent(&mut self, intent: UserIntent) {
        self.pending_intents.push(intent);
    }

    pub fn project_lineup_window(&self, snapshot: &ViewModelSnapshot) -> WindowChrome {
        let mut children = vec![
            AccessibilityNode::simple(
                Some(AxIdentifier::LINEUP_NEW_GROUP),
                "AXButton",
                "新建分组",
                true,
                Vec::new(),
            ),
            AccessibilityNode {
                identifier: Some("lineupSearchField".to_string()),
                role: "AXTextField".to_string(),
                label: "搜索".to_string(),
                value: Some(self.search_query.clone()),
                enabled: true,
                focusable: true,
                focus_effect_disabled: false,
                component_binding: Some(GpuiComponentBinding::SearchInput {
                    query: self.search_query.clone(),
                }),
                children: Vec::new(),
            },
            AccessibilityNode::simple(
                Some("lineupActiveReports"),
                "AXGroup",
                format!("活跃回报 ({})", snapshot.active_report_ids.len()),
                true,
                Vec::new(),
            ),
        ];

        if let Some(preview) = &self.lineup_preview {
            let wall = LineupWall::project(
                &preview.enabled_platforms,
                &preview.candidates,
                self.show_ended_speakers,
                &self.search_query,
            );
            for group in &wall.groups {
                let card_nodes = group
                    .cards
                    .iter()
                    .map(|card| AccessibilityNode {
                        identifier: Some(format!(
                            "lineup.card.{}.{}",
                            card.identity.source, card.identity.session_id
                        )),
                        role: "AXButton".to_string(),
                        label: card.display_name.clone(),
                        value: Some(format!(
                            "{} · {}",
                            card.inheritance.ax_value, card.standing_spoken
                        )),
                        enabled: true,
                        focusable: true,
                        focus_effect_disabled: false,
                        component_binding: None,
                        children: Vec::new(),
                    })
                    .collect();
                children.push(AccessibilityNode::simple(
                    Some(format!("lineup.group.{}", group.platform_id)),
                    "AXGroup",
                    group.platform_name.clone(),
                    true,
                    card_nodes,
                ));
            }
        }

        if let Some((drawer_state, drawer_ctx)) = &self.voice_drawer {
            let projected_drawer = LineupVoiceDrawer::project(drawer_state, drawer_ctx);
            children.push(projected_drawer.ax_root);
        }

        WindowChrome {
            window_id: ShellWindowId::Lineup,
            ax_identifier: ShellWindowId::Lineup.ax_identifier().to_string(),
            title: "阵容".to_string(),
            unified_toolbar: true,
            zoom_disabled: false,
            ax_root: AccessibilityNode::simple(
                Some(ShellWindowId::Lineup.ax_identifier()),
                "AXWindow",
                "阵容",
                true,
                children,
            ),
        }
    }

    pub fn project_settings_window(&self, snapshot: &ViewModelSnapshot) -> WindowChrome {
        let mut children = vec![AccessibilityNode::simple(
            Some("settingsSidebar"),
            "AXList",
            "设置分类",
            true,
            Vec::new(),
        )];

        if self.active_settings_panel == SettingsPanelId::Voices {
            children.push(AccessibilityNode::simple(
                Some(AxIdentifier::SUMMARY_CONNECT),
                "AXButton",
                "连接摘要服务",
                true,
                Vec::new(),
            ));
        }

        if self.active_settings_panel == SettingsPanelId::Sources {
            children.push(AccessibilityNode::simple(
                Some("sourcesEnabledCount"),
                "AXStaticText",
                format!("已启用来源 ({})", snapshot.enabled_platforms.len()),
                true,
                Vec::new(),
            ));
        }

        WindowChrome {
            window_id: ShellWindowId::Settings,
            ax_identifier: AxIdentifier::SETTINGS_WINDOW.to_string(),
            title: self.active_settings_panel.title().to_string(),
            unified_toolbar: true,
            zoom_disabled: true,
            ax_root: AccessibilityNode::simple(
                Some(AxIdentifier::SETTINGS_WINDOW),
                "AXWindow",
                self.active_settings_panel.title(),
                true,
                children,
            ),
        }
    }

    pub fn project_menu_bar_panel(&self, snapshot: &ViewModelSnapshot) -> AccessibilityNode {
        let is_paused = matches!(snapshot.playback_phase, PlaybackPhase::Paused { .. });
        let status_input = PanelStatusInput {
            reading: matches!(snapshot.playback_phase, PlaybackPhase::Speaking { .. }),
            phase: snapshot.playback_phase.clone(),
            playing_voice_label: None,
            failure_message: None,
            failure_report_id: None,
            is_paused,
            pending: snapshot.pending_queue_count,
            quiet: if self.manual_dnd {
                QuietMode::Manual
            } else {
                QuietMode::Off
            },
            quiet_until_hour: None,
            now_secs: 0,
        };
        let platforms: Vec<(String, PlatformLink)> = canonical_platforms()
            .into_iter()
            .map(|p| {
                let link = if snapshot.enabled_platforms.contains(&p.id) {
                    PlatformLink::HookInstalled
                } else {
                    PlatformLink::AwaitingOptIn
                };
                (p.name, link)
            })
            .collect();
        MenuBarPanel::resolve(
            &status_input,
            &platforms,
            &snapshot.active_report_ids,
            &self.recent_cursor,
        )
        .ax_root
    }

    pub fn project_main_menu(&self, is_paused: bool) -> Vec<MenuCommandSpec> {
        vec![
            MenuCommandSpec {
                title: "搜索".to_string(),
                key_equivalent: "f".to_string(),
                command_modifier: true,
                shift_modifier: false,
                enabled: true,
            },
            MenuCommandSpec {
                title: "阵容…".to_string(),
                key_equivalent: "l".to_string(),
                command_modifier: true,
                shift_modifier: false,
                enabled: true,
            },
            MenuCommandSpec {
                title: "设置…".to_string(),
                key_equivalent: ",".to_string(),
                command_modifier: true,
                shift_modifier: false,
                enabled: true,
            },
            MenuCommandSpec {
                title: if is_paused { "继续" } else { "暂停" }.to_string(),
                key_equivalent: " ".to_string(),
                command_modifier: true,
                shift_modifier: true,
                enabled: true,
            },
            MenuCommandSpec {
                title: "跳过".to_string(),
                key_equivalent: "\u{f703}".to_string(),
                command_modifier: true,
                shift_modifier: true,
                enabled: true,
            },
            MenuCommandSpec {
                title: "勿扰".to_string(),
                key_equivalent: "d".to_string(),
                command_modifier: true,
                shift_modifier: true,
                enabled: true,
            },
        ]
    }
}

impl ViewProjection for UiShellProjection {
    fn render_snapshot(&mut self, snapshot: &ViewModelSnapshot) -> Vec<UserIntent> {
        self.last_snapshot = Some(snapshot.clone());
        std::mem::take(&mut self.pending_intents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> ViewModelSnapshot {
        ViewModelSnapshot {
            playback_phase: PlaybackPhase::Idle,
            pending_queue_count: 0,
            active_report_ids: vec!["r1".to_string()],
            enabled_platforms: vec!["codex".to_string()],
        }
    }

    #[test]
    fn shell_windows_expose_unified_toolbar_and_required_ax_identifiers() {
        let mut ui = UiShellProjection::default();
        let snap = sample_snapshot();

        let lineup = ui.project_lineup_window(&snap);
        assert!(lineup.unified_toolbar);
        assert!(!lineup.zoom_disabled);
        assert!(lineup
            .ax_root
            .collect_identifiers()
            .contains(AxIdentifier::LINEUP_NEW_GROUP));

        ui.active_settings_panel = SettingsPanelId::Voices;
        let settings = ui.project_settings_window(&snap);
        assert!(settings.unified_toolbar);
        assert!(settings.zoom_disabled);
        assert_eq!(settings.title, "声音与摘要");
        assert!(settings
            .ax_root
            .collect_identifiers()
            .contains(AxIdentifier::SUMMARY_CONNECT));

        let panel = ui.project_menu_bar_panel(&snap);
        let panel_ids = panel.collect_identifiers();
        for required in [
            AxIdentifier::MENU_PHASE,
            AxIdentifier::PANEL_PAUSE,
            AxIdentifier::PANEL_SKIP,
            AxIdentifier::PANEL_QUIET,
            AxIdentifier::PANEL_QUIT,
        ] {
            assert!(panel_ids.contains(required), "missing {required}");
        }
    }

    #[test]
    fn render_snapshot_drains_queued_user_intents() {
        let mut ui = UiShellProjection::default();
        ui.queue_intent(UserIntent::TogglePause);
        ui.queue_intent(UserIntent::SelectSettingsPanel {
            panel: SettingsPanelId::Sources,
        });
        let emitted = ui.render_snapshot(&sample_snapshot());
        assert_eq!(emitted.len(), 2);
        assert!(ui.render_snapshot(&sample_snapshot()).is_empty());
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "snake_case")]
    struct GoldenUiLineupPanelFile {
        panel_status_cases: Vec<GoldenPanelStatusCase>,
        mute_control_cases: Vec<GoldenMuteControlCase>,
        empty_state_cases: Vec<GoldenEmptyStateCase>,
        recent_cursor_cases: Vec<GoldenRecentCursorCase>,
        inheritance_copy_cases: Vec<GoldenInheritanceCopyCase>,
        speaker_standing_cases: Vec<GoldenSpeakerStandingCase>,
        lineup_wall_cases: Vec<GoldenLineupWallCase>,
        voice_drawer_cases: Vec<GoldenVoiceDrawerCase>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenPanelStatusCase {
        description: String,
        input: PanelStatusInput,
        expected: PanelStatus,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenMuteControlCase {
        description: String,
        quiet: QuietMode,
        now_secs: i64,
        expected: MuteControl,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenPlatformEntry {
        name: String,
        link: PlatformLink,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenEmptyStateCase {
        description: String,
        platforms: Vec<GoldenPlatformEntry>,
        expected: MenuEmptyState,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenRecentCursorCase {
        description: String,
        initial_selected: Option<String>,
        recent_report_ids: Vec<String>,
        moves: Vec<i8>,
        expected_selected: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenInheritanceCopyCase {
        description: String,
        speaker: SpeakerIdentity,
        voice_display_name: String,
        source: VoiceSource,
        followed_speaker_display_name: Option<String>,
        platform_name: String,
        overridden_fields: BTreeSet<OverriddenField>,
        expected: InheritanceCopy,
        expected_setting_summary: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenSpeakerStandingCase {
        description: String,
        is_muted: bool,
        is_manual: bool,
        is_speaking: bool,
        is_paused: bool,
        expected_standing: SpeakerStanding,
        expected_label: Option<String>,
        expected_spoken: String,
        expected_symbol: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenLineupWallCase {
        description: String,
        enabled_platforms: BTreeSet<String>,
        candidates: Vec<LineupSpeakerCandidate>,
        show_ended: bool,
        search_query: String,
        expected_group_ids: Vec<String>,
        expected_card_names: Vec<Vec<String>>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoldenVoiceDrawerCase {
        description: String,
        initial_state: LineupVoiceDrawerState,
        context: VoiceDrawerContext,
        interactions: Vec<DrawerInteraction>,
        expected_expanded_field: Option<ComboField>,
        expected_choosing_voice: bool,
        expected_combo_title: String,
        expected_rate: String,
        expected_volume: String,
        expected_language_warning: Option<String>,
        expected_intents: Vec<UserIntent>,
    }

    fn load_golden_ui_file() -> GoldenUiLineupPanelFile {
        let raw = include_str!("../../../Tests/golden/ui_lineup_panel.json");
        serde_json::from_str(raw).expect("valid Tests/golden/ui_lineup_panel.json")
    }

    #[test]
    fn golden_panel_status_mute_control_empty_state_and_recent_cursor_vectors_pass() {
        let golden = load_golden_ui_file();
        let total = golden.panel_status_cases.len()
            + golden.mute_control_cases.len()
            + golden.empty_state_cases.len()
            + golden.recent_cursor_cases.len()
            + golden.inheritance_copy_cases.len()
            + golden.speaker_standing_cases.len()
            + golden.lineup_wall_cases.len()
            + golden.voice_drawer_cases.len();
        assert!(total >= 35, "expected at least 35 golden vectors, got {total}");

        for case in &golden.panel_status_cases {
            let actual = PanelStatus::resolve(&case.input);
            assert_eq!(actual, case.expected, "panel_status mismatch: {}", case.description);
        }

        let mut scheduled_input = golden.panel_status_cases[7].input.clone();
        scheduled_input.quiet_until_hour = Some(7);
        assert_eq!(
            PanelStatus::resolve(&scheduled_input),
            PanelStatus::resting("勿扰", "勿扰到 07:00")
        );

        let mut pending_input = golden.panel_status_cases[7].input.clone();
        pending_input.pending = 2;
        assert_eq!(
            PanelStatus::resolve(&pending_input),
            PanelStatus::resting("等待播放", "2 条等待播放")
        );

        for case in &golden.mute_control_cases {
            let actual = MuteControl::resolve(&case.quiet, case.now_secs);
            assert_eq!(actual, case.expected, "mute_control mismatch: {}", case.description);
        }

        for case in &golden.empty_state_cases {
            let pairs: Vec<(String, PlatformLink)> = case
                .platforms
                .iter()
                .map(|p| (p.name.clone(), p.link))
                .collect();
            let actual = MenuEmptyState::resolve(&pairs);
            assert_eq!(actual, case.expected, "empty_state mismatch: {}", case.description);
        }

        for case in &golden.recent_cursor_cases {
            let mut cursor = RecentCursor {
                selected_report_id: case.initial_selected.clone(),
            };
            if case.moves.is_empty() {
                cursor.sync(&case.recent_report_ids);
            } else {
                for &delta in &case.moves {
                    cursor.sync_and_move(&case.recent_report_ids, delta);
                }
            }
            assert_eq!(
                cursor.selected_report_id, case.expected_selected,
                "recent_cursor mismatch: {}",
                case.description
            );
        }
    }

    #[test]
    fn golden_inheritance_copy_standing_lineup_wall_and_voice_drawer_vectors_pass() {
        let golden = load_golden_ui_file();

        for case in &golden.inheritance_copy_cases {
            let actual = InheritanceCopy::resolve(
                &case.speaker,
                &case.voice_display_name,
                &case.source,
                case.followed_speaker_display_name.as_deref(),
            );
            assert_eq!(
                actual, case.expected,
                "inheritance_copy mismatch: {}",
                case.description
            );
            let summary =
                InheritanceCopy::format_setting_summary(&case.platform_name, &case.overridden_fields);
            assert_eq!(
                summary, case.expected_setting_summary,
                "setting_summary mismatch: {}",
                case.description
            );
        }

        for case in &golden.speaker_standing_cases {
            let standing = SpeakerStanding::compute(
                case.is_muted,
                case.is_manual,
                case.is_speaking,
                case.is_paused,
            );
            assert_eq!(
                standing, case.expected_standing,
                "standing mismatch: {}",
                case.description
            );
            assert_eq!(standing.label().map(str::to_string), case.expected_label);
            assert_eq!(standing.spoken(), case.expected_spoken);
            assert_eq!(standing.symbol(), case.expected_symbol);
        }

        for case in &golden.lineup_wall_cases {
            let wall = LineupWall::project(
                &case.enabled_platforms,
                &case.candidates,
                case.show_ended,
                &case.search_query,
            );
            let group_ids: Vec<String> = wall.groups.iter().map(|g| g.platform_id.clone()).collect();
            let card_names: Vec<Vec<String>> = wall
                .groups
                .iter()
                .map(|g| g.cards.iter().map(|c| c.display_name.clone()).collect())
                .collect();
            assert_eq!(
                group_ids, case.expected_group_ids,
                "lineup_wall group_ids mismatch: {}",
                case.description
            );
            assert_eq!(
                card_names, case.expected_card_names,
                "lineup_wall card_names mismatch: {}",
                case.description
            );
        }

        for case in &golden.voice_drawer_cases {
            let mut state = case.initial_state.clone();
            let mut all_intents = Vec::new();
            for interaction in &case.interactions {
                let intents = LineupVoiceDrawer::step(&mut state, interaction.clone());
                all_intents.extend(intents);
            }
            let proj = LineupVoiceDrawer::project(&state, &case.context);
            assert_eq!(
                proj.expanded_field, case.expected_expanded_field,
                "drawer expanded_field mismatch: {}",
                case.description
            );
            assert_eq!(
                proj.choosing_voice, case.expected_choosing_voice,
                "drawer choosing_voice mismatch: {}",
                case.description
            );
            assert_eq!(
                proj.combo_section_title, case.expected_combo_title,
                "drawer combo_section_title mismatch: {}",
                case.description
            );
            assert_eq!(proj.formatted_rate, case.expected_rate);
            assert_eq!(proj.formatted_volume, case.expected_volume);
            assert_eq!(proj.language_warning, case.expected_language_warning);
            assert_eq!(
                all_intents, case.expected_intents,
                "drawer intents mismatch: {}",
                case.description
            );
        }
    }

    #[test]
    fn menu_panel_focus_trap_303_and_recent_cursor_357_prepend_stability() {
        let status_input = PanelStatusInput {
            reading: false,
            phase: PlaybackPhase::Idle,
            playing_voice_label: None,
            failure_message: None,
            failure_report_id: None,
            is_paused: false,
            pending: 0,
            quiet: QuietMode::Off,
            quiet_until_hour: None,
            now_secs: 100,
        };
        let platforms = vec![("Codex".to_string(), PlatformLink::HookInstalled)];
        let mut cursor = RecentCursor {
            selected_report_id: Some("r2".to_string()),
        };
        let initial_reports = vec!["r2".to_string(), "r1".to_string()];
        let panel = MenuBarPanel::resolve(&status_input, &platforms, &initial_reports, &cursor);

        let phase_node = panel
            .ax_root
            .find_by_identifier(AxIdentifier::MENU_PHASE)
            .expect("menu phase node must exist");
        assert!(phase_node.focusable);
        assert!(phase_node.focus_effect_disabled);
        assert_eq!(
            phase_node.component_binding,
            Some(GpuiComponentBinding::MenuTopStatusFocusTrap {
                focusable: true,
                focus_effect_disabled: true,
            })
        );

        let prepended_reports = vec!["r3".to_string(), "r2".to_string(), "r1".to_string()];
        cursor.sync(&prepended_reports);
        assert_eq!(
            cursor.selected_report_id.as_deref(),
            Some("r2"),
            "#357: prepending r3 must keep cursor anchored on r2 while r2 remains in top 3"
        );
    }

    #[test]
    fn lineup_preview_fixture_seeds_all_nine_platforms_and_xw_skills_muted_standing() {
        let fixture = LineupPreviewFixture::seed();
        assert_eq!(fixture.enabled_platforms.len(), 9);
        assert_eq!(fixture.global_persona_id, "sajiao");

        let wall = LineupWall::project(
            &fixture.enabled_platforms,
            &fixture.candidates,
            false,
            "",
        );
        assert_eq!(wall.groups.len(), 9);

        let codex_group = wall
            .groups
            .iter()
            .find(|g| g.platform_id == "codex")
            .expect("codex group present");
        assert_eq!(codex_group.cards[0].display_name, "sonori");
        assert!(codex_group.cards[0].is_pinned);

        let xw_card = codex_group
            .cards
            .iter()
            .find(|c| c.display_name == "xw-skills")
            .expect("xw-skills project card present");
        assert_eq!(xw_card.standing, SpeakerStanding::Muted);
        assert_eq!(xw_card.standing_label.as_deref(), Some("已静音 · 只记不播"));
        assert_eq!(xw_card.opening_prefix.as_deref(), Some("小 X 报告"));

        let mut ui = UiShellProjection {
            lineup_preview: Some(fixture),
            voice_drawer: Some((
                LineupVoiceDrawerState::new(SpeakerIdentity {
                    source: "codex".to_string(),
                    session_id: "project:/fixture/sonori".to_string(),
                }),
                VoiceDrawerContext {
                    platform_name: "Codex".to_string(),
                    voice_display_name: "晓晓".to_string(),
                    voice_source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker("codex")),
                    followed_speaker_display_name: Some("Codex".to_string()),
                    overridden_fields: BTreeSet::new(),
                    language_incompatible: false,
                },
            )),
            ..UiShellProjection::default()
        };
        let chrome = ui.project_lineup_window(&sample_snapshot());
        let ids = chrome.ax_root.collect_identifiers();
        assert!(ids.contains("lineup.group.codex"));
        assert!(ids.contains(AxIdentifier::DRAWER_TABS));
        assert!(ids.contains(AxIdentifier::COMBO_VOICE));
        assert!(ids.contains(AxIdentifier::RATE_SLIDER));
        assert!(ids.contains(AxIdentifier::VOLUME_SLIDER));

        let (drawer_state, drawer_ctx) = ui.voice_drawer.as_mut().unwrap();
        for preset in QuickPresetId::ALL {
            let (proj, intents) = LineupVoiceDrawer::step_and_project(
                drawer_state,
                DrawerInteraction::SelectQuickPreset(preset),
                drawer_ctx,
            );
            assert_eq!(
                intents,
                vec![UserIntent::ApplyQuickPreset {
                    speaker: drawer_state.speaker.clone(),
                    preset,
                }]
            );
            assert!(proj.ax_root.collect_identifiers().contains(preset.ax_id()));
        }

        assert_eq!(LineupVoiceDrawer::format_rate(250), "0.5\u{00d7}");
        assert_eq!(LineupVoiceDrawer::format_rate(500), "1.0\u{00d7}");
        assert_eq!(LineupVoiceDrawer::format_rate(750), "1.5\u{00d7}");
        assert_eq!(LineupVoiceDrawer::format_volume(0), "0%");
        assert_eq!(LineupVoiceDrawer::format_volume(500), "50%");
        assert_eq!(LineupVoiceDrawer::format_volume(1000), "100%");
    }
}
