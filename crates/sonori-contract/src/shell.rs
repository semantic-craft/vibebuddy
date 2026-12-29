use crate::intents::{
    ActivationPolicy, GenerationId, HostTransition, SettingsTabId, ShellShortcut, ShellWindowId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

/// Cheap equality key for patches. Every new presentation advances the generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapsuleRevision {
    visible: bool,
    generation: u64,
    shown_at_secs: Option<i64>,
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
        self.present(speaker_title.into(), text.into(), None, manual_dnd, None);
    }

    pub fn show_timed(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        source_platform: Option<String>,
        manual_dnd: bool,
        now_secs: i64,
    ) -> GenerationId {
        self.present(
            speaker_title.into(),
            text.into(),
            source_platform,
            manual_dnd,
            Some(now_secs),
        )
    }

    fn present(
        &mut self,
        speaker_title: String,
        text: String,
        source_platform: Option<String>,
        manual_dnd: bool,
        shown_at_secs: Option<i64>,
    ) -> GenerationId {
        self.dismissal_generation = self.dismissal_generation.saturating_add(1);
        self.speaker_title = speaker_title;
        self.text = text;
        self.source_platform = source_platform;
        self.is_visible = !manual_dnd;
        self.shown_at_secs = if manual_dnd { None } else { shown_at_secs };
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
    key_window: Option<ShellWindowId>,
    window_instance_ids: BTreeMap<ShellWindowId, u64>,
    next_instance_id: u64,
    pub active_settings_tab: SettingsTabId,
    pub remembered_settings_tab: SettingsTabId,
    pub show_menu_bar: bool,
    pub status_item_registered: bool,
    is_search_focused: bool,
    pub skip_count: u64,
    pub frontmost_pid: u32,
    capsule: CapsulePanelState,
}

impl Default for HostShellMachine {
    fn default() -> Self {
        Self {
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
    // An open window has exactly one instance, including the non-key menu panel.
    pub fn visible_windows(
        &self,
    ) -> impl ExactSizeIterator<Item = ShellWindowId> + DoubleEndedIterator + '_ {
        self.window_instance_ids.keys().copied()
    }

    pub fn is_window_open(&self, window: ShellWindowId) -> bool {
        self.window_instance_ids.contains_key(&window)
    }

    pub fn key_window(&self) -> Option<ShellWindowId> {
        self.key_window
    }

    pub fn window_became_key(&mut self, window: ShellWindowId) {
        // Native notifications can arrive after a close.
        if self.is_window_open(window) {
            self.key_window = Some(window);
        }
    }

    pub fn is_search_focused(&self) -> bool {
        self.is_search_focused
    }

    pub fn clear_search_focus(&mut self) {
        self.is_search_focused = false;
    }

    pub fn capsule_is_nonactivating(&self) -> bool {
        !self.capsule.can_become_key() && !self.capsule.can_become_main()
    }

    pub fn capsule_revision(&self) -> CapsuleRevision {
        CapsuleRevision {
            visible: self.capsule.is_visible,
            generation: self.capsule.dismissal_generation,
            shown_at_secs: self.capsule.shown_at_secs,
        }
    }

    pub fn capsule_snapshot(&self) -> CapsulePanelState {
        self.capsule.clone()
    }

    pub fn dismiss_capsule(&mut self, generation: Option<u64>) -> bool {
        self.capsule.dismiss_for_generation(generation)
    }

    pub fn activation_policy(&self) -> ActivationPolicy {
        let has_shell = self.visible_windows().any(|w| w.is_shell_window());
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
                let open: Vec<ShellWindowId> = self.visible_windows().collect();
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
            HostTransition::TriggerShortcut { shortcut } => self.trigger_shortcut(shortcut),
            HostTransition::ApplicationReopen {
                has_visible_windows,
            } => {
                if !has_visible_windows && self.window_instance_ids.is_empty() {
                    self.open_window_internal(ShellWindowId::Lineup);
                }
            }
        }
        self.activation_policy()
    }

    fn trigger_shortcut(&mut self, shortcut: ShellShortcut) {
        match shortcut {
            ShellShortcut::Search => {
                if self.key_window == Some(ShellWindowId::Lineup) {
                    self.is_search_focused = true;
                }
            }
            ShellShortcut::LineupToggle => {
                self.close_window_internal(ShellWindowId::MenuPanelPreview);
                self.toggle_window(ShellWindowId::Lineup);
            }
            ShellShortcut::SettingsOpen => {
                self.close_window_internal(ShellWindowId::MenuPanelPreview);
                self.open_window_internal(ShellWindowId::Settings);
            }
            ShellShortcut::PlaybackSkip => {
                self.skip_count += 1;
            }
            ShellShortcut::PlaybackTogglePause | ShellShortcut::PlaybackQuiet => {}
        }
    }

    pub fn is_menu_panel_open(&self) -> bool {
        self.is_window_open(ShellWindowId::MenuPanelPreview)
    }

    fn toggle_window(&mut self, window: ShellWindowId) -> bool {
        if self.is_window_open(window) {
            self.close_window_internal(window);
            false
        } else {
            self.open_window_internal(window);
            self.is_window_open(window)
        }
    }

    pub fn toggle_menu_panel(&mut self) -> bool {
        self.toggle_window(ShellWindowId::MenuPanelPreview)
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
            self.window_instance_ids
                .remove(&ShellWindowId::MenuPanelPreview);
        }
        if window == ShellWindowId::Settings {
            self.active_settings_tab = self.remembered_settings_tab;
        }
        if !self.is_window_open(window) {
            let id = self.next_instance_id;
            self.next_instance_id += 1;
            self.window_instance_ids.insert(window, id);
        }
        if window.is_shell_window() {
            self.key_window = Some(window);
        }
    }

    fn close_window_internal(&mut self, window: ShellWindowId) {
        self.window_instance_ids.remove(&window);
        if window == ShellWindowId::Lineup {
            self.clear_search_focus();
        }
        if self.key_window == Some(window) {
            let fallback = self.visible_windows().rfind(|w| w.is_shell_window());
            self.key_window = fallback;
        }
    }
}
