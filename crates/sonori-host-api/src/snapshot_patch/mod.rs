mod dirty_plan;

pub(crate) use dirty_plan::IntentDirtyPlan;

use crate::projection::{
    project_menu_bar, project_now_playing, project_recent_deliveries, DEFAULT_SYSTEM_VOICE,
};
use crate::snapshot::{MenuBarSnapshot, NowPlayingSnapshot, RecentDeliverySnapshot};
use crate::snapshot_bulletin::{project_bulletin_overlay, BulletinOverlaySnapshot};
use crate::snapshot_lineup::{
    project_lineup_wall, project_voice_drawer, LineupWallSnapshot, VoiceDrawerSnapshot,
};
use crate::snapshot_settings::{
    project_onboarding, project_settings_with_license, OnboardingSnapshot, ShellSettingsSnapshot,
};
use crate::state::HostRuntimeCore;
use serde::{Deserialize, Serialize};
use sonori_app::{DrainedEventFlags, LiveHostSession};
use sonori_contract::{ActivationPolicy, CapsulePanelState, ShellWindowId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellStatePatch {
    pub activation_policy: ActivationPolicy,
    pub visible_windows: Vec<ShellWindowId>,
    pub key_window: Option<ShellWindowId>,
    #[serde(default)]
    pub relaunch_requested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchSurfacePatch {
    pub api_version: u32,
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<ShellStatePatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu_bar: Option<MenuBarSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now_playing: Option<NowPlayingSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recent_deliveries: Option<Vec<RecentDeliverySnapshot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capsule: Option<CapsulePanelState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bulletin: Option<BulletinOverlaySnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineup_wall: Option<LineupWallSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_drawer: Option<VoiceDrawerSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<ShellSettingsSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboarding: Option<OnboardingSnapshot>,
}

pub use crate::state::SurfaceRevisions;

const LINEUP_BIT: u8 = 1 << 0;
const SETTINGS_BIT: u8 = 1 << 1;
const ONBOARDING_BIT: u8 = 1 << 2;
const MENU_PANEL_BIT: u8 = 1 << 3;

fn windows_bitmask(windows: impl Iterator<Item = ShellWindowId>) -> u8 {
    let mut mask = 0u8;
    for w in windows {
        mask |= match w {
            ShellWindowId::Lineup => LINEUP_BIT,
            ShellWindowId::Settings => SETTINGS_BIT,
            ShellWindowId::Onboarding => ONBOARDING_BIT,
            ShellWindowId::MenuPanelPreview => MENU_PANEL_BIT,
        };
    }
    mask
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ShellStateKey {
    activation_policy: ActivationPolicy,
    windows_mask: u8,
    key_window: Option<ShellWindowId>,
    relaunch_requested: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StepSnapshot {
    shell: ShellStateKey,
    capsule: sonori_contract::shell::CapsuleRevision,
    panel_open: bool,
    search_focused: bool,
    drawer_open: bool,
    queued_len: usize,
    has_failure: bool,
    reports_len: usize,
    bulletin_shows_entries: bool,
}

impl StepSnapshot {
    pub(crate) fn capture(session: &LiveHostSession, drawer_open: bool) -> Self {
        let eph = &session.core.ephemeral;
        Self {
            shell: ShellStateKey {
                activation_policy: session.machine.activation_policy(),
                windows_mask: windows_bitmask(session.machine.visible_windows()),
                key_window: session.machine.key_window(),
                relaunch_requested: session.relaunch_requested,
            },
            capsule: session.machine.capsule_revision(),
            panel_open: session.machine.is_menu_panel_open(),
            search_focused: session.machine.is_search_focused(),
            drawer_open,
            queued_len: eph.queued_report_ids.len(),
            has_failure: eph.last_failure.is_some(),
            reports_len: eph.reports.len(),
            bulletin_shows_entries: session.core.settings.bulletin.mode.shows_bulletin()
                && !eph.bulletin_board.entries.is_empty(),
        }
    }

    fn settings_visible(&self) -> bool {
        self.shell.windows_mask & SETTINGS_BIT != 0
    }
}

/// Tracks surface revisions only. The caller owns all path probing and I/O.
pub(crate) fn apply_step_revisions(
    revs: &mut SurfaceRevisions,
    rev: u64,
    pre: &StepSnapshot,
    post: &StepSnapshot,
    plan: &IntentDirtyPlan,
    drained: &DrainedEventFlags,
) -> bool {
    let opened = |bit, window| {
        post.shell.windows_mask & bit != 0
            && (pre.shell.windows_mask & bit == 0 || plan.explicit_open == Some(window))
    };
    let lineup_opened = opened(LINEUP_BIT, ShellWindowId::Lineup);
    let onboarding_opened = opened(ONBOARDING_BIT, ShellWindowId::Onboarding);
    let queue_changed = pre.queued_len != post.queued_len;
    let reports_changed = pre.reports_len != post.reports_len;
    let playback = drained.report_or_playback;

    if pre.shell != post.shell || drained.relaunch_ready {
        revs.shell = rev;
    }
    if pre.capsule != post.capsule {
        revs.capsule = rev;
    }
    if plan.menu_bar
        || playback
        || drained.update_state
        || queue_changed
        || pre.panel_open != post.panel_open
    {
        revs.menu_bar = rev;
    }
    if plan.persona_chips {
        revs.persona_chips = rev;
    }
    if plan.now_playing || playback || queue_changed {
        revs.now_playing = rev;
    }
    if plan.recent_deliveries || playback || reports_changed {
        revs.recent_deliveries = rev;
    }
    if plan.bulletin || playback || drained.bulletin {
        revs.bulletin = rev;
    }
    if plan.lineup_wall
        || playback
        || drained.speaker_paths_probed
        || drained.source_status
        || pre.search_focused != post.search_focused
        || lineup_opened
    {
        revs.lineup_wall = rev;
    }
    if plan.voice_drawer || playback || drained.credentials || onboarding_opened {
        revs.voice_drawer = rev;
    }
    if pre.drawer_open != post.drawer_open {
        revs.voice_drawer_open = rev;
    }
    if plan.settings
        || drained.source_status
        || drained.credentials
        || drained.update_state
        || drained.settings_only
        || opened(SETTINGS_BIT, ShellWindowId::Settings)
        || (post.settings_visible() && (playback || reports_changed))
        || (reports_changed && plan.check_retention_drop)
    {
        revs.settings = rev;
    }
    if plan.onboarding
        || playback
        || drained.source_status
        || drained.credentials
        || reports_changed
        || onboarding_opened
    {
        revs.onboarding = rev;
    }
    lineup_opened
}

pub fn project_workbench_patch(
    core: &HostRuntimeCore,
    since_revision: u64,
) -> WorkbenchSurfacePatch {
    let full_baseline = since_revision == 0 || since_revision > core.revision;
    let effective_since = if full_baseline { 0 } else { since_revision };
    let revs = core.surface_revs;
    let need_shell = revs.shell > effective_since;
    let need_menu_bar = revs.menu_bar > effective_since;
    let need_now_playing = revs.now_playing > effective_since;
    let need_recent = revs.recent_deliveries > effective_since;
    let need_capsule = revs.capsule > effective_since;
    let need_bulletin = revs.bulletin > effective_since;
    let need_lineup = core.session.machine.is_window_open(ShellWindowId::Lineup)
        && revs.lineup_wall > effective_since;
    let onboarding_visible = core
        .session
        .machine
        .is_window_open(ShellWindowId::Onboarding);
    let need_voice_drawer = (revs.voice_drawer > effective_since
        && (core.workbench.drawer_open || onboarding_visible))
        || revs.voice_drawer_open > effective_since;
    let need_settings = revs.settings > effective_since;
    let need_onboarding = onboarding_visible && revs.onboarding > effective_since;

    let store = need_lineup.then(|| core.session.core.app_store_snapshot(DEFAULT_SYSTEM_VOICE));
    let platforms = (!need_lineup && (need_settings || need_onboarding))
        .then(|| core.session.core.platform_snapshots(DEFAULT_SYSTEM_VOICE));
    let phase = (need_menu_bar || need_now_playing).then(|| core.session.core.playback_phase());

    let bulletin = need_bulletin.then(|| project_bulletin_overlay(core));
    let menu_bar = phase.as_ref().filter(|_| need_menu_bar).map(|phase| {
        let unread = bulletin
            .as_ref()
            .map(|b| b.unread_count)
            .unwrap_or_else(|| core.session.core.ephemeral.bulletin_board.unread_count());
        let pending = core.session.core.ephemeral.queued_report_ids.len();
        let include_chips = full_baseline || revs.persona_chips > effective_since;
        project_menu_bar(core, phase, pending, unread, include_chips)
    });
    let now_playing = phase.as_ref().filter(|_| need_now_playing).map(|phase| {
        let is_paused = core.session.core.ephemeral.is_paused;
        project_now_playing(core, phase, is_paused)
    });
    let recent_deliveries = need_recent.then(|| project_recent_deliveries(core));
    let capsule = need_capsule.then(|| core.session.machine.capsule_snapshot());
    let lineup_wall = store.as_ref().map(|s| project_lineup_wall(core, s));
    let voice_drawer = need_voice_drawer.then(|| project_voice_drawer(core));
    let plat_slice = store
        .as_ref()
        .map(|s| s.platforms.as_slice())
        .or(platforms.as_deref());
    let settings = plat_slice
        .filter(|_| need_settings)
        .map(|plats| project_settings_with_license(core, plats, full_baseline));
    let onboarding = plat_slice
        .filter(|_| need_onboarding)
        .map(|plats| project_onboarding(core, plats));
    let shell = need_shell.then(|| ShellStatePatch {
        activation_policy: core.session.machine.activation_policy(),
        visible_windows: core.session.machine.visible_windows().collect(),
        key_window: core.session.machine.key_window(),
        relaunch_requested: core.session.relaunch_requested,
    });

    WorkbenchSurfacePatch {
        api_version: crate::SONORI_HOST_API_VERSION,
        revision: core.revision,
        shell,
        menu_bar,
        now_playing,
        recent_deliveries,
        capsule,
        bulletin,
        lineup_wall,
        voice_drawer,
        settings,
        onboarding,
    }
}

#[cfg(test)]
mod tests;
