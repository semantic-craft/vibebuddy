use crate::actions::{HostIntentEnvelope, WorkbenchUiIntent};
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
use sonori_contract::{
    ActivationPolicy, ShellShortcut, ShellWindowId, SpeakerIdentity, UserIntent,
};
use sonori_macos_sys::CapsulePanelState;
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
            queued_len: eph.queued_report_ids.len(),
            reports_len: eph.reports.len(),
            bulletin_shows_entries: core.session.core.settings.bulletin.mode.shows_bulletin()
                && !eph.bulletin_board.entries.is_empty(),
        }
    }
}

#[derive(Default)]
pub(crate) struct IntentDirtyPlan {
    pub menu_bar: bool,
    pub persona_chips: bool,
    pub now_playing: bool,
    pub recent_deliveries: bool,
    pub bulletin: bool,
    pub lineup_wall: bool,
    pub voice_drawer: bool,
    pub settings: bool,
    pub onboarding: bool,
    pub check_retention_drop: bool,
    pub explicit_open: Option<ShellWindowId>,
    pub probed_speaker: Option<SpeakerIdentity>,
}

impl IntentDirtyPlan {
    pub(crate) fn for_envelope(
        core: &HostRuntimeCore,
        pre: &PreStepSnapshot,
        envelope: &HostIntentEnvelope,
    ) -> Self {
        let mut p = Self::default();
        match envelope {
            HostIntentEnvelope::Contract(intent) => p.fill_user_intent(pre, intent),
            HostIntentEnvelope::Workbench(ui) => p.fill_workbench_intent(core, pre, ui),
        }
        p
    }

    fn mark_quiet_toggle(&mut self, pre: &PreStepSnapshot) {
        self.menu_bar = true;
        self.onboarding = true;
        if pre.queued_len > 0 {
            self.now_playing = true;
            self.recent_deliveries = true;
            self.lineup_wall = true;
        }
        if pre.bulletin_shows_entries {
            self.bulletin = true;
        }
    }

    fn mark_speaker_config(&mut self, pre: &PreStepSnapshot, speaker: &SpeakerIdentity) {
        self.probed_speaker = Some(speaker.clone());
        self.lineup_wall = true;
        self.voice_drawer = true;
        self.onboarding = true;
        if pre.reports_len > 0 {
            self.now_playing = true;
        }
    }

    fn fill_user_intent(&mut self, pre: &PreStepSnapshot, intent: &UserIntent) {
        match intent {
            UserIntent::ToggleQuiet { .. } => self.mark_quiet_toggle(pre),
            UserIntent::SetPaused { .. } | UserIntent::TogglePause => {
                self.menu_bar = true;
                self.now_playing = true;
                self.onboarding = true;
            }
            UserIntent::SkipPlayback | UserIntent::RetryReport { .. } => {
                self.menu_bar = true;
                self.now_playing = true;
                self.recent_deliveries = true;
                self.lineup_wall = true;
                self.onboarding = true;
            }
            UserIntent::SetPlatformEnabled { .. }
            | UserIntent::InstallPlatformHook { .. }
            | UserIntent::UninstallPlatformHook { .. } => {
                self.lineup_wall = true;
                self.settings = true;
                self.onboarding = true;
            }
            UserIntent::PinSpeaker { speaker, .. } => {
                self.probed_speaker = Some(speaker.clone());
                self.lineup_wall = true;
                self.check_retention_drop = true;
            }
            UserIntent::SetSpeakerVoice { speaker, .. }
            | UserIntent::FollowPlatformVoice { speaker } => {
                self.mark_speaker_config(pre, speaker);
                if !speaker.is_project_speaker() {
                    self.settings = true;
                }
            }
            UserIntent::SetSpeakerRate { speaker, .. }
            | UserIntent::SetSpeakerVolume { speaker, .. }
            | UserIntent::SetSpeakerMuted { speaker, .. }
            | UserIntent::SetSpeakerPersona { speaker, .. }
            | UserIntent::SetCustomDeliveryCue { speaker, .. }
            | UserIntent::SelectReadingShape { speaker, .. } => {
                self.mark_speaker_config(pre, speaker);
            }
            UserIntent::SetGlobalPersona { .. } => {
                self.menu_bar = true;
                self.persona_chips = true;
                self.lineup_wall = true;
                self.voice_drawer = true;
                self.settings = true;
                if pre.reports_len > 0 {
                    self.now_playing = true;
                }
            }
            UserIntent::OpenWindow { window } => {
                self.explicit_open = Some(*window);
            }
            UserIntent::CloseWindow { .. }
            | UserIntent::PreviewAnnouncementSample
            | UserIntent::TriggerVoiceProviderAction { .. }
            | UserIntent::TriggerSummaryAction { .. }
            | UserIntent::PreviewPersona { .. } => {}
            UserIntent::SelectSettingsPanel { .. }
            | UserIntent::SetLaunchAtLogin { .. }
            | UserIntent::SetShowTopCapsule { .. }
            | UserIntent::SetAutomaticSpeech { .. }
            | UserIntent::SetQuietHours { .. }
            | UserIntent::SetAnnouncesTurnStart { .. }
            | UserIntent::SetAnnouncesTurnFinish { .. }
            | UserIntent::SetPrefixMode { .. }
            | UserIntent::SetIntroducesSessions { .. }
            | UserIntent::SelectSummaryProvider { .. }
            | UserIntent::SelectSummaryForm { .. }
            | UserIntent::SetDecisionTriageEnabled { .. } => {
                self.settings = true;
            }
            UserIntent::SetShowMenuBar { .. } => {
                self.settings = true;
                self.menu_bar = true;
            }
            UserIntent::CompleteOnboarding | UserIntent::DeferOnboarding => {
                self.onboarding = true;
                self.settings = true;
            }
            UserIntent::SetBroadcastMode { .. } => {
                self.menu_bar = true;
                self.bulletin = true;
                self.settings = true;
                if pre.queued_len > 0 {
                    self.now_playing = true;
                    self.recent_deliveries = true;
                    self.lineup_wall = true;
                    self.onboarding = true;
                }
            }
            UserIntent::SetBulletinSurface { .. }
            | UserIntent::SetBulletinCapacity { .. }
            | UserIntent::SetBulletinAnchor { .. } => {
                self.bulletin = true;
                self.settings = true;
            }
            UserIntent::SetBulletinStyle { .. } => {
                self.settings = true;
                if pre.reports_len > 0 {
                    self.now_playing = true;
                }
            }
            UserIntent::ActivateBulletinSlip { .. }
            | UserIntent::DismissBulletinSlip { .. }
            | UserIntent::ClearVisitedBulletins
            | UserIntent::ClearAllBulletins => {
                self.bulletin = true;
                self.menu_bar = true;
            }
            UserIntent::SetBulletinOverflowExpanded { .. }
            | UserIntent::SetNotchTrayExpanded { .. } => {
                self.bulletin = true;
            }
            UserIntent::SetAutoCheckUpdates { .. }
            | UserIntent::CheckForUpdates
            | UserIntent::DownloadUpdate
            | UserIntent::InstallUpdateAndRelaunch
            | UserIntent::DismissUpdateError => {
                self.settings = true;
                self.menu_bar = true;
            }
        }
    }

    fn fill_workbench_intent(
        &mut self,
        core: &HostRuntimeCore,
        pre: &PreStepSnapshot,
        ui: &WorkbenchUiIntent,
    ) {
        match ui {
            WorkbenchUiIntent::SelectLineupPlatform { .. }
            | WorkbenchUiIntent::SetLineupLifecycleFilter { .. }
            | WorkbenchUiIntent::SetLineupSearchQuery { .. } => {
                self.lineup_wall = true;
            }
            WorkbenchUiIntent::SelectLineupSpeaker { speaker } => {
                self.probed_speaker = speaker.clone();
                self.lineup_wall = true;
                self.voice_drawer = true;
            }
            WorkbenchUiIntent::CloseVoiceDrawer
            | WorkbenchUiIntent::SelectDrawerTab { .. }
            | WorkbenchUiIntent::ToggleDrawerComboField { .. }
            | WorkbenchUiIntent::SetDrawerVoiceSearch { .. } => {
                self.voice_drawer = true;
            }
            WorkbenchUiIntent::SelectSettingsTab { .. }
            | WorkbenchUiIntent::InspectSettingsPlatform { .. }
            | WorkbenchUiIntent::SelectStatusFilter { .. } => {
                self.settings = true;
            }
            WorkbenchUiIntent::AdvanceOnboardingStep { .. } => {
                self.onboarding = true;
            }
            WorkbenchUiIntent::ToggleMenuPanel
            | WorkbenchUiIntent::ApplicationReopen { .. }
            | WorkbenchUiIntent::DismissCapsule { .. } => {}
            WorkbenchUiIntent::TriggerShortcut { shortcut } => match shortcut {
                ShellShortcut::Search | ShellShortcut::LineupToggle => {}
                ShellShortcut::SettingsOpen => {
                    self.explicit_open = Some(ShellWindowId::Settings);
                }
                ShellShortcut::PlaybackTogglePause => {
                    self.menu_bar = true;
                    self.now_playing = true;
                    self.onboarding = true;
                }
                ShellShortcut::PlaybackSkip => {
                    self.menu_bar = true;
                    self.now_playing = true;
                    self.recent_deliveries = true;
                    self.lineup_wall = true;
                    self.onboarding = true;
                }
                ShellShortcut::PlaybackQuiet => self.mark_quiet_toggle(pre),
            },
            WorkbenchUiIntent::IngestReport { event } => {
                if !event.is_opening {
                    self.probed_speaker = Some(event.agent.clone());
                    self.menu_bar = true;
                    self.now_playing = true;
                    self.recent_deliveries = true;
                    self.bulletin = true;
                    self.lineup_wall = true;
                    self.voice_drawer = true;
                    self.onboarding = true;
                    if core
                        .session
                        .machine
                        .visible_windows
                        .contains(&ShellWindowId::Settings)
                    {
                        self.settings = true;
                    }
                }
            }
            WorkbenchUiIntent::PlaybackTransition { .. } => {
                self.menu_bar = true;
                self.now_playing = true;
                self.recent_deliveries = true;
                self.lineup_wall = true;
                self.onboarding = true;
            }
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
        if p.check_retention_drop && core.session.core.ephemeral.reports.len() != pre.reports_len {
            core.surface_revs.recent_deliveries = rev;
            core.surface_revs.settings = rev;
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
    }
}

pub fn project_workbench_patch(
    core: &mut HostRuntimeCore,
    since_revision: u64,
) -> WorkbenchSurfacePatch {
    let revs = core.surface_revs;
    let need_shell = revs.shell > since_revision;
    let need_menu_bar = revs.menu_bar > since_revision;
    let need_now_playing = revs.now_playing > since_revision;
    let need_recent = revs.recent_deliveries > since_revision;
    let need_capsule = revs.capsule > since_revision;
    let need_bulletin = revs.bulletin > since_revision;
    let need_lineup = core
        .session
        .machine
        .visible_windows
        .contains(&ShellWindowId::Lineup)
        && revs.lineup_wall > since_revision;
    let need_voice_drawer = revs.voice_drawer > since_revision
        && (core.workbench.drawer_open || core.last_patched_drawer_open);
    let need_settings = revs.settings > since_revision;
    let need_onboarding = core
        .session
        .machine
        .visible_windows
        .contains(&ShellWindowId::Onboarding)
        && revs.onboarding > since_revision;

    let store = need_lineup.then(|| core.session.core.app_store_snapshot(DEFAULT_SYSTEM_VOICE));
    let platforms = (!need_lineup && (need_settings || need_onboarding))
        .then(|| core.session.core.platform_snapshots(DEFAULT_SYSTEM_VOICE));
    let phase = (need_menu_bar || need_now_playing).then(|| core.session.core.playback_phase());

    let bulletin = need_bulletin.then(|| project_bulletin_overlay(core));
    let menu_bar = need_menu_bar.then(|| {
        let unread = bulletin
            .as_ref()
            .map(|b| b.unread_count)
            .unwrap_or_else(|| core.session.core.ephemeral.bulletin_board.unread_count());
        let pending = core.session.core.ephemeral.queued_report_ids.len();
        let include_chips = revs.persona_chips > since_revision;
        project_menu_bar(core, phase.as_ref().unwrap(), pending, unread, include_chips)
    });
    let now_playing = need_now_playing.then(|| {
        let is_paused = core.session.core.ephemeral.is_paused || core.session.machine.is_paused;
        project_now_playing(core, phase.as_ref().unwrap(), is_paused)
    });
    let recent_deliveries = need_recent.then(|| project_recent_deliveries(core));
    let capsule = need_capsule.then(|| core.session.machine.capsule.clone());
    let lineup_wall = store.as_ref().map(|s| project_lineup_wall(core, s));
    let voice_drawer = if need_voice_drawer {
        core.last_patched_drawer_open = core.workbench.drawer_open;
        Some(project_voice_drawer(core))
    } else {
        None
    };
    let plat_slice = store
        .as_ref()
        .map(|s| s.platforms.as_slice())
        .or(platforms.as_deref());
    let settings =
        need_settings.then(|| project_settings_with_license(core, plat_slice.unwrap(), false));
    let onboarding = need_onboarding.then(|| project_onboarding(core, plat_slice.unwrap()));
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
