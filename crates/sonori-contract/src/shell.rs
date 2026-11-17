use crate::intents::{
    ActivationPolicy, GenerationId, HostTransition, SettingsTabId, ShellShortcut, ShellWindowId,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Resolved CLI launch and runtime hold policy exposed to the native host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPolicySnapshot {
    pub version_json_only: bool,
    pub ui_smoke_test: bool,
    pub is_preview: bool,
    pub is_isolated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_duration_seconds: Option<u64>,
    pub should_run_resident_loop: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl ScreenRect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[inline]
    pub const fn mid_x(self) -> f32 {
        self.x + self.width * 0.5
    }

    #[inline]
    pub const fn max_y(self) -> f32 {
        self.y + self.height
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsulePanelState {
    pub is_visible: bool,
    pub speaker_title: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_platform: Option<String>,
    #[serde(default)]
    pub dismissal_generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown_at_secs: Option<i64>,
}

impl CapsulePanelState {
    pub const STYLE_MASK_BORDERLESS: u64 = 0;
    pub const STYLE_MASK_NONACTIVATING_PANEL: u64 = 1 << 7;
    pub const AUTO_DISMISS_SECS: i64 = 4;
    pub const DEFAULT_WIDTH: f32 = 520.0;
    pub const DEFAULT_HEIGHT: f32 = 48.0;
    pub const TOP_OFFSET: f32 = 80.0;
    pub const HORIZONTAL_MARGIN: f32 = 32.0;

    pub fn style_mask() -> u64 {
        Self::STYLE_MASK_BORDERLESS | Self::STYLE_MASK_NONACTIVATING_PANEL
    }

    pub fn can_become_key(&self) -> bool {
        false
    }

    pub fn can_become_main(&self) -> bool {
        false
    }

    pub fn compute_frame(&self, visible_frame: ScreenRect) -> ScreenRect {
        let width =
            Self::DEFAULT_WIDTH.min((visible_frame.width - Self::HORIZONTAL_MARGIN).max(120.0));
        let x = visible_frame.mid_x() - width * 0.5;
        let y = visible_frame.max_y() - Self::TOP_OFFSET;
        ScreenRect::new(x, y, width, Self::DEFAULT_HEIGHT)
    }

    pub fn show(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        manual_dnd: bool,
    ) {
        self.dismissal_generation = self.dismissal_generation.saturating_add(1);
        self.speaker_title = speaker_title.into();
        self.text = text.into();
        self.source_platform = None;
        self.shown_at_secs = None;
        self.is_visible = !manual_dnd;
    }

    pub fn show_timed(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        source_platform: Option<String>,
        manual_dnd: bool,
        now_secs: i64,
    ) -> GenerationId {
        self.dismissal_generation = self.dismissal_generation.saturating_add(1);
        self.speaker_title = speaker_title.into();
        self.text = text.into();
        self.source_platform = source_platform;
        self.is_visible = !manual_dnd;
        self.shown_at_secs = if manual_dnd { None } else { Some(now_secs) };
        GenerationId(self.dismissal_generation)
    }

    pub fn expire_if_due(&mut self, generation: GenerationId, now_secs: i64) -> bool {
        if self.is_visible
            && self.dismissal_generation == generation.0
            && self
                .shown_at_secs
                .is_some_and(|shown_at| now_secs - shown_at >= Self::AUTO_DISMISS_SECS)
        {
            self.hide();
            true
        } else {
            false
        }
    }

    pub fn hide(&mut self) {
        self.is_visible = false;
        self.shown_at_secs = None;
    }

    pub fn dismiss_for_generation(&mut self, generation: Option<u64>) -> bool {
        if !self.is_visible {
            return false;
        }
        if let Some(gen) = generation {
            if self.dismissal_generation != gen {
                return false;
            }
        }
        self.hide();
        true
    }

    pub fn on_dnd_changed(&mut self, manual_dnd: bool) {
        if manual_dnd {
            self.hide();
        }
    }
}

/// Pure window/panel/capsule state machine for the native macOS host shell.
///
/// Pause and quiet/DND state live exclusively in `CoreState.ephemeral`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostShellMachine {
    pub visible_windows: BTreeSet<ShellWindowId>,
    pub key_window: Option<ShellWindowId>,
    pub window_instance_ids: BTreeMap<ShellWindowId, u64>,
    next_instance_id: u64,
    pub active_settings_tab: SettingsTabId,
    pub remembered_settings_tab: SettingsTabId,
    pub show_menu_bar: bool,
    pub status_item_registered: bool,
    pub is_search_focused: bool,
    pub skip_count: u64,
    pub frontmost_pid: u32,
    pub capsule: CapsulePanelState,
}

impl Default for HostShellMachine {
    fn default() -> Self {
        Self {
            visible_windows: BTreeSet::new(),
            key_window: None,
            window_instance_ids: BTreeMap::new(),
            next_instance_id: 1,
            active_settings_tab: SettingsTabId::General,
            remembered_settings_tab: SettingsTabId::General,
            show_menu_bar: true,
            status_item_registered: true,
            is_search_focused: false,
            skip_count: 0,
            frontmost_pid: std::process::id(),
            capsule: CapsulePanelState::default(),
        }
    }
}

impl HostShellMachine {
    pub fn activation_policy(&self) -> ActivationPolicy {
        let has_shell = self.visible_windows.iter().any(|w| w.is_shell_window());
        ActivationPolicy::compute(self.show_menu_bar, has_shell)
    }

    pub fn settings_window_title(&self) -> &'static str {
        self.active_settings_tab.title()
    }

    pub fn window_instance_id(&self, window: ShellWindowId) -> Option<u64> {
        self.window_instance_ids.get(&window).copied()
    }

    pub fn step(&mut self, transition: HostTransition) -> ActivationPolicy {
        match transition {
            HostTransition::OpenWindow { window } => {
                self.open_window_internal(window);
            }
            HostTransition::CloseWindow { window } => {
                self.close_window_internal(window);
            }
            HostTransition::CloseAllWindows => {
                let open: Vec<ShellWindowId> = self.visible_windows.iter().copied().collect();
                for w in open {
                    self.close_window_internal(w);
                }
            }
            HostTransition::SelectSettingsTab { tab } => {
                self.active_settings_tab = tab;
                self.remembered_settings_tab = tab;
            }
            HostTransition::SetShowMenuBar { show } => {
                self.show_menu_bar = show;
                self.status_item_registered = show;
                if !show {
                    self.close_window_internal(ShellWindowId::MenuPanelPreview);
                }
            }
            HostTransition::SetManualDoNotDisturb { enabled } => {
                self.capsule.on_dnd_changed(enabled);
            }
            HostTransition::ShowCapsule {
                speaker_title,
                text,
            } => {
                self.capsule.show(speaker_title, text, false);
            }
            HostTransition::HideCapsule => {
                self.capsule.hide();
            }
            HostTransition::TriggerShortcut { shortcut } => match shortcut {
                ShellShortcut::Search => {
                    if self.key_window == Some(ShellWindowId::Lineup) {
                        self.is_search_focused = true;
                    }
                }
                ShellShortcut::LineupToggle => {
                    self.close_window_internal(ShellWindowId::MenuPanelPreview);
                    if self.visible_windows.contains(&ShellWindowId::Lineup) {
                        self.close_window_internal(ShellWindowId::Lineup);
                    } else {
                        self.open_window_internal(ShellWindowId::Lineup);
                    }
                }
                ShellShortcut::SettingsOpen => {
                    self.close_window_internal(ShellWindowId::MenuPanelPreview);
                    self.open_window_internal(ShellWindowId::Settings);
                }
                ShellShortcut::PlaybackSkip => {
                    self.skip_count += 1;
                }
                ShellShortcut::PlaybackTogglePause | ShellShortcut::PlaybackQuiet => {}
            },
            HostTransition::ApplicationReopen {
                has_visible_windows,
            } => {
                if !has_visible_windows && self.visible_windows.is_empty() {
                    self.open_window_internal(ShellWindowId::Lineup);
                }
            }
        }
        self.activation_policy()
    }

    pub fn is_menu_panel_open(&self) -> bool {
        self.visible_windows
            .contains(&ShellWindowId::MenuPanelPreview)
    }

    pub fn toggle_menu_panel(&mut self) -> bool {
        if self.is_menu_panel_open() {
            self.close_window_internal(ShellWindowId::MenuPanelPreview);
            false
        } else {
            self.open_window_internal(ShellWindowId::MenuPanelPreview);
            self.is_menu_panel_open()
        }
    }

    pub fn dismiss_menu_panel(&mut self) -> bool {
        if self.is_menu_panel_open() {
            self.close_window_internal(ShellWindowId::MenuPanelPreview);
            true
        } else {
            false
        }
    }

    pub fn show_capsule_with_auto_dismiss(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        source_platform: Option<String>,
        manual_dnd: bool,
        now_secs: i64,
    ) -> GenerationId {
        self.capsule
            .show_timed(speaker_title, text, source_platform, manual_dnd, now_secs)
    }

    pub fn expire_capsule_if_due(&mut self, generation: GenerationId, now_secs: i64) -> bool {
        self.capsule.expire_if_due(generation, now_secs)
    }

    fn open_window_internal(&mut self, window: ShellWindowId) {
        if window == ShellWindowId::MenuPanelPreview && !self.show_menu_bar {
            return;
        }
        if window.is_shell_window() {
            self.visible_windows
                .remove(&ShellWindowId::MenuPanelPreview);
            self.window_instance_ids
                .remove(&ShellWindowId::MenuPanelPreview);
        }
        if window == ShellWindowId::Settings {
            self.active_settings_tab = self.remembered_settings_tab;
        }
        if !self.visible_windows.contains(&window) {
            let id = self.next_instance_id;
            self.next_instance_id += 1;
            self.window_instance_ids.insert(window, id);
            self.visible_windows.insert(window);
        }
        if window.is_shell_window() {
            self.key_window = Some(window);
        }
    }

    fn close_window_internal(&mut self, window: ShellWindowId) {
        self.visible_windows.remove(&window);
        self.window_instance_ids.remove(&window);
        if window == ShellWindowId::Lineup {
            self.is_search_focused = false;
        }
        if self.key_window == Some(window) {
            self.key_window = self
                .visible_windows
                .iter()
                .copied()
                .rfind(|w| w.is_shell_window());
        }
    }
}
