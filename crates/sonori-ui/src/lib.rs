//! GPUI + gpui-component presentation layer (`LineupWall`, `LineupVoiceDrawer`, `Settings`, `Capsule`).
//! Strictly consumes `sonori_contract::ViewModelSnapshot` and emits `sonori_contract::UserIntent`.
//! Never imports `sonori-ingest` or network clients directly.

use serde::{Deserialize, Serialize};
use sonori_contract::{
    AxIdentifier, PlaybackPhase, SettingsPanelId, ShellWindowId, UserIntent, ViewModelSnapshot,
};
use std::collections::BTreeSet;

pub trait ViewProjection {
    fn render_snapshot(&mut self, snapshot: &ViewModelSnapshot) -> Vec<UserIntent>;
}

/// Inspectable Accessibility node exposed by GPUI views for `ShellSmokeAcceptance` and CUA drivers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibilityNode {
    pub identifier: Option<String>,
    pub role: String,
    pub label: String,
    pub enabled: bool,
    pub children: Vec<AccessibilityNode>,
}

impl AccessibilityNode {
    pub fn collect_identifiers(&self) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        self.collect_into(&mut ids);
        ids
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
    pub pending_intents: Vec<UserIntent>,
    pub last_snapshot: Option<ViewModelSnapshot>,
}

impl Default for UiShellProjection {
    fn default() -> Self {
        Self {
            active_settings_panel: SettingsPanelId::General,
            manual_dnd: false,
            search_query: String::new(),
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
        WindowChrome {
            window_id: ShellWindowId::Lineup,
            ax_identifier: ShellWindowId::Lineup.ax_identifier().to_string(),
            title: "阵容".to_string(),
            unified_toolbar: true,
            zoom_disabled: false,
            ax_root: AccessibilityNode {
                identifier: Some(ShellWindowId::Lineup.ax_identifier().to_string()),
                role: "AXWindow".to_string(),
                label: "阵容".to_string(),
                enabled: true,
                children: vec![
                    AccessibilityNode {
                        identifier: Some(AxIdentifier::LINEUP_NEW_GROUP.to_string()),
                        role: "AXButton".to_string(),
                        label: "新建分组".to_string(),
                        enabled: true,
                        children: Vec::new(),
                    },
                    AccessibilityNode {
                        identifier: Some("lineupSearchField".to_string()),
                        role: "AXTextField".to_string(),
                        label: "搜索".to_string(),
                        enabled: true,
                        children: Vec::new(),
                    },
                    AccessibilityNode {
                        identifier: Some("lineupActiveReports".to_string()),
                        role: "AXGroup".to_string(),
                        label: format!("活跃回报 ({})", snapshot.active_report_ids.len()),
                        enabled: true,
                        children: Vec::new(),
                    },
                ],
            },
        }
    }

    pub fn project_settings_window(&self, snapshot: &ViewModelSnapshot) -> WindowChrome {
        let mut children = vec![AccessibilityNode {
            identifier: Some("settingsSidebar".to_string()),
            role: "AXList".to_string(),
            label: "设置分类".to_string(),
            enabled: true,
            children: Vec::new(),
        }];

        if self.active_settings_panel == SettingsPanelId::Voices {
            children.push(AccessibilityNode {
                identifier: Some(AxIdentifier::SUMMARY_CONNECT.to_string()),
                role: "AXButton".to_string(),
                label: "连接摘要服务".to_string(),
                enabled: true,
                children: Vec::new(),
            });
        }

        if self.active_settings_panel == SettingsPanelId::Sources {
            children.push(AccessibilityNode {
                identifier: Some("sourcesEnabledCount".to_string()),
                role: "AXStaticText".to_string(),
                label: format!("已启用来源 ({})", snapshot.enabled_platforms.len()),
                enabled: true,
                children: Vec::new(),
            });
        }

        WindowChrome {
            window_id: ShellWindowId::Settings,
            ax_identifier: AxIdentifier::SETTINGS_WINDOW.to_string(),
            title: self.active_settings_panel.title().to_string(),
            unified_toolbar: true,
            zoom_disabled: true,
            ax_root: AccessibilityNode {
                identifier: Some(AxIdentifier::SETTINGS_WINDOW.to_string()),
                role: "AXWindow".to_string(),
                label: self.active_settings_panel.title().to_string(),
                enabled: true,
                children,
            },
        }
    }

    pub fn project_menu_bar_panel(&self, snapshot: &ViewModelSnapshot) -> AccessibilityNode {
        let is_paused = matches!(snapshot.playback_phase, PlaybackPhase::Paused { .. });
        AccessibilityNode {
            identifier: Some(ShellWindowId::MenuPanelPreview.ax_identifier().to_string()),
            role: "AXGroup".to_string(),
            label: "Sonori 菜单面板".to_string(),
            enabled: true,
            children: vec![
                AccessibilityNode {
                    identifier: Some(AxIdentifier::PANEL_PAUSE.to_string()),
                    role: "AXButton".to_string(),
                    label: if is_paused { "继续" } else { "暂停" }.to_string(),
                    enabled: true,
                    children: Vec::new(),
                },
                AccessibilityNode {
                    identifier: Some(AxIdentifier::PANEL_SKIP.to_string()),
                    role: "AXButton".to_string(),
                    label: "跳过".to_string(),
                    enabled: true,
                    children: Vec::new(),
                },
                AccessibilityNode {
                    identifier: Some(AxIdentifier::PANEL_QUIET.to_string()),
                    role: "AXButton".to_string(),
                    label: if self.manual_dnd {
                        "勿扰已开启"
                    } else {
                        "勿扰"
                    }
                    .to_string(),
                    enabled: true,
                    children: Vec::new(),
                },
                AccessibilityNode {
                    identifier: Some(AxIdentifier::PANEL_QUIT.to_string()),
                    role: "AXButton".to_string(),
                    label: "退出 Sonori".to_string(),
                    enabled: true,
                    children: Vec::new(),
                },
            ],
        }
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
}
