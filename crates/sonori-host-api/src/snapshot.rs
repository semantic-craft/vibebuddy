use crate::snapshot_bulletin::BulletinOverlaySnapshot;
use crate::snapshot_lineup::{LineupWallSnapshot, VoiceDrawerSnapshot};
use crate::snapshot_settings::{OnboardingSnapshot, ShellSettingsSnapshot};
use crate::state::SuzuBellState;
use serde::{Deserialize, Serialize};
use sonori_contract::{
    ActivationPolicy, BroadcastMode, CapsulePanelState, LaunchPolicySnapshot, PlaybackPhase,
    QuietMode, ReportPlaybackState, ShellWindowId, SpeakerIdentity, StyleCategory,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaChipSnapshot {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub is_selected: bool,
    pub ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleGroupSnapshot {
    pub category: StyleCategory,
    pub title: String,
    pub subtitle: String,
    pub items: Vec<PersonaChipSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuBarUpdatePillSnapshot {
    pub title: String,
    pub action_label: String,
    pub is_ready_to_install: bool,
    pub ax_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuBarSnapshot {
    pub bell_state: SuzuBellState,
    pub status_headline: String,
    pub pending_queue_count: usize,
    pub pending_badge_text: String,
    pub is_panel_open: bool,
    pub show_menu_bar: bool,
    pub manual_dnd: bool,
    pub quiet_mode: QuietMode,
    pub broadcast_mode: BroadcastMode,
    pub unread_bulletin_count: usize,
    pub global_persona_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona_chips: Option<Vec<PersonaChipSnapshot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_pill: Option<MenuBarUpdatePillSnapshot>,
    pub ax_menu_icon: String,
    pub ax_menu_phase: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlayingSnapshot {
    pub phase: PlaybackPhase,
    pub is_speaking: bool,
    pub is_paused: bool,
    pub active_report_id: Option<String>,
    pub speaker: Option<SpeakerIdentity>,
    pub speaker_title: String,
    pub voice_summary: String,
    pub body_text: String,
    pub can_pause_or_resume: bool,
    pub can_skip: bool,
    pub ax_pause_id: String,
    pub ax_skip_id: String,
    pub ax_quiet_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentDeliverySnapshot {
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub platform_id: String,
    pub platform_name: String,
    pub speaker_label: String,
    pub body_excerpt: String,
    pub is_opening: bool,
    pub occurred_at_secs: i64,
    pub playback_state: ReportPlaybackState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchSnapshot {
    pub api_version: u32,
    pub revision: u64,
    pub activation_policy: ActivationPolicy,
    pub visible_windows: Vec<ShellWindowId>,
    pub key_window: Option<ShellWindowId>,
    pub menu_bar: MenuBarSnapshot,
    pub now_playing: NowPlayingSnapshot,
    pub recent_deliveries: Vec<RecentDeliverySnapshot>,
    pub capsule: CapsulePanelState,
    pub bulletin: BulletinOverlaySnapshot,
    pub lineup_wall: LineupWallSnapshot,
    pub voice_drawer: VoiceDrawerSnapshot,
    pub settings: ShellSettingsSnapshot,
    pub onboarding: OnboardingSnapshot,
    pub launch_policy: LaunchPolicySnapshot,
    #[serde(default)]
    pub relaunch_requested: bool,
}
