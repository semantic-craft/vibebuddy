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
use sonori_app::DrainedEventFlags;
use sonori_contract::{ActivationPolicy, CapsulePanelState, ShellWindowId};
use std::collections::BTreeSet;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceRevisions {
    pub shell: u64,
    pub menu_bar: u64,
    pub persona_chips: u64,
    pub now_playing: u64,
    pub recent_deliveries: u64,
    pub capsule: u64,
    pub bulletin: u64,
    pub lineup_wall: u64,
    pub voice_drawer: u64,
    pub voice_drawer_open: u64,
    pub settings: u64,
    pub onboarding: u64,
}

impl SurfaceRevisions {
    pub const fn initial(rev: u64) -> Self {
        Self {
            shell: rev,
            menu_bar: rev,
            persona_chips: rev,
            now_playing: rev,
            recent_deliveries: rev,
            capsule: rev,
            bulletin: rev,
            lineup_wall: rev,
            voice_drawer: rev,
            voice_drawer_open: rev,
            settings: rev,
            onboarding: rev,
        }
    }
}

const LINEUP_BIT: u8 = 1 << 0;
const SETTINGS_BIT: u8 = 1 << 1;
const ONBOARDING_BIT: u8 = 1 << 2;
const MENU_PANEL_BIT: u8 = 1 << 3;

fn windows_bitmask(windows: &BTreeSet<ShellWindowId>) -> u8 {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CapsuleKey {
    is_visible: bool,
    dismissal_generation: u64,
    shown_at_secs: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PreStepSnapshot {
    shell: ShellStateKey,
    capsule: CapsuleKey,
    panel_open: bool,
    search_focused: bool,
    drawer_open: bool,
    queued_len: usize,
    reports_len: usize,
    bulletin_shows_entries: bool,
}

impl PreStepSnapshot {
    pub(crate) fn capture(core: &HostRuntimeCore) -> Self {
        let cap = &core.session.machine.capsule;
        let eph = &core.session.core.ephemeral;
        Self {
            shell: ShellStateKey {
                activation_policy: core.session.machine.activation_policy(),
                windows_mask: windows_bitmask(&core.session.machine.visible_windows),
                key_window: core.session.machine.key_window,
                relaunch_requested: core.session.relaunch_requested,
            },
            capsule: CapsuleKey {
                is_visible: cap.is_visible,
                dismissal_generation: cap.dismissal_generation,
                shown_at_secs: cap.shown_at_secs,
            },
            panel_open: core.session.machine.is_menu_panel_open(),
            search_focused: core.session.machine.is_search_focused,
            drawer_open: core.workbench.drawer_open,
            queued_len: eph.queued_report_ids.len(),
            reports_len: eph.reports.len(),
            bulletin_shows_entries: core.session.core.settings.bulletin.mode.shows_bulletin()
                && !eph.bulletin_board.entries.is_empty(),
        }
    }
}

pub(crate) fn apply_step_revisions(
    core: &mut HostRuntimeCore,
    pre: &PreStepSnapshot,
    plan: Option<IntentDirtyPlan>,
    drained: DrainedEventFlags,
) {
    let rev = core.revision;
    let explicit_open = plan.as_ref().and_then(|p| p.explicit_open);
    let check_retention_drop = plan.as_ref().is_some_and(|p| p.check_retention_drop);

    if let Some(p) = plan {
        if let Some(ref spk) = p.probed_speaker {
            core.enqueue_speaker_path(spk);
        }
        if p.menu_bar {
            core.surface_revs.menu_bar = rev;
        }
        if p.persona_chips {
            core.surface_revs.persona_chips = rev;
        }
        if p.now_playing {
            core.surface_revs.now_playing = rev;
        }
        if p.recent_deliveries {
            core.surface_revs.recent_deliveries = rev;
        }
        if p.bulletin {
            core.surface_revs.bulletin = rev;
        }
        if p.lineup_wall {
            core.surface_revs.lineup_wall = rev;
        }
        if p.voice_drawer {
            core.surface_revs.voice_drawer = rev;
        }
        if p.settings {
            core.surface_revs.settings = rev;
        }
        if p.onboarding {
            core.surface_revs.onboarding = rev;
        }
    }

    for spk in &drained.ingested_speakers {
        core.enqueue_speaker_path(spk);
    }
    if drained.speaker_paths_probed {
        core.surface_revs.lineup_wall = rev;
    }
    if drained.report_or_playback {
        core.surface_revs.menu_bar = rev;
        core.surface_revs.now_playing = rev;
        core.surface_revs.recent_deliveries = rev;
        core.surface_revs.bulletin = rev;
        core.surface_revs.lineup_wall = rev;
        core.surface_revs.voice_drawer = rev;
        core.surface_revs.onboarding = rev;
        if core
            .session
            .machine
            .visible_windows
            .contains(&ShellWindowId::Settings)
        {
            core.surface_revs.settings = rev;
        }
    }
    if drained.source_status {
        core.surface_revs.lineup_wall = rev;
        core.surface_revs.settings = rev;
        core.surface_revs.onboarding = rev;
    }
    if drained.credentials {
        core.surface_revs.settings = rev;
        core.surface_revs.voice_drawer = rev;
        core.surface_revs.onboarding = rev;
    }
    if drained.bulletin {
        core.surface_revs.bulletin = rev;
    }
    if drained.update_state {
        core.surface_revs.settings = rev;
        core.surface_revs.menu_bar = rev;
    }
    if drained.relaunch_ready {
        core.surface_revs.shell = rev;
    }
    if drained.settings_only {
        core.surface_revs.settings = rev;
    }

    let post = PreStepSnapshot::capture(core);
    if post.shell != pre.shell {
        core.surface_revs.shell = rev;
    }
    if post.capsule != pre.capsule {
        core.surface_revs.capsule = rev;
    }
    if post.panel_open != pre.panel_open {
        core.surface_revs.menu_bar = rev;
    }
    if post.search_focused != pre.search_focused {
        core.surface_revs.lineup_wall = rev;
    }
    if post.drawer_open != pre.drawer_open {
        core.surface_revs.voice_drawer_open = rev;
    }
    if post.queued_len != pre.queued_len {
        core.surface_revs.menu_bar = rev;
        core.surface_revs.now_playing = rev;
    }
    if post.reports_len != pre.reports_len {
        core.surface_revs.recent_deliveries = rev;
        core.surface_revs.onboarding = rev;
        if check_retention_drop
            || core
                .session
                .machine
                .visible_windows
                .contains(&ShellWindowId::Settings)
        {
            core.surface_revs.settings = rev;
        }
    }

    let after_mask = post.shell.windows_mask;
    let before_mask = pre.shell.windows_mask;
    if (after_mask & LINEUP_BIT != 0)
        && ((before_mask & LINEUP_BIT == 0) || explicit_open == Some(ShellWindowId::Lineup))
    {
        core.surface_revs.lineup_wall = rev;
        core.enqueue_all_speaker_paths();
    }
    if (after_mask & SETTINGS_BIT != 0)
        && ((before_mask & SETTINGS_BIT == 0) || explicit_open == Some(ShellWindowId::Settings))
    {
        core.surface_revs.settings = rev;
    }
    if (after_mask & ONBOARDING_BIT != 0)
        && ((before_mask & ONBOARDING_BIT == 0) || explicit_open == Some(ShellWindowId::Onboarding))
    {
        core.surface_revs.onboarding = rev;
        core.surface_revs.voice_drawer = rev;
    }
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
    let need_lineup = core
        .session
        .machine
        .visible_windows
        .contains(&ShellWindowId::Lineup)
        && revs.lineup_wall > effective_since;
    let onboarding_visible = core
        .session
        .machine
        .visible_windows
        .contains(&ShellWindowId::Onboarding);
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
    let capsule = need_capsule.then(|| core.session.machine.capsule.clone());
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
        visible_windows: core.session.machine.visible_windows.iter().copied().collect(),
        key_window: core.session.machine.key_window,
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
