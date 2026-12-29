use super::StepSnapshot;
use crate::intent::{HostIntentEnvelope, WorkbenchUiIntent};
use sonori_contract::{
    canonical_platforms_slice, ShellShortcut, ShellWindowId, SpeakerIdentity, SpeakerPolicy,
    UserIntent,
};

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
        pre: &StepSnapshot,
        envelope: &HostIntentEnvelope,
    ) -> Self {
        let mut p = Self::default();
        match envelope {
            HostIntentEnvelope::Contract(intent) => p.fill_user_intent(pre, intent),
            HostIntentEnvelope::Workbench(ui) => p.fill_workbench_intent(pre, ui),
        }
        p
    }

    fn mark_pause(&mut self, pre: &StepSnapshot) {
        self.menu_bar = true;
        self.now_playing = true;
        // Pausing requeues Playing reports without changing the queue length.
        self.recent_deliveries = pre.queued_len > 0;
        self.onboarding = true;
    }

    fn mark_silenced_playback(&mut self, pre: &StepSnapshot) {
        self.now_playing = pre.queued_len > 0 || pre.has_failure;
        self.recent_deliveries = self.now_playing;
        self.lineup_wall = pre.queued_len > 0;
    }

    fn mark_quiet_toggle(&mut self, pre: &StepSnapshot) {
        self.menu_bar = true;
        self.onboarding = true;
        self.mark_silenced_playback(pre);
        if pre.bulletin_shows_entries {
            self.bulletin = true;
        }
    }

    fn mark_speaker_config(&mut self, pre: &StepSnapshot, speaker: &SpeakerIdentity) {
        self.probed_speaker = Some(speaker.clone());
        self.lineup_wall = true;
        self.voice_drawer = true;
        self.onboarding = true;
        if pre.reports_len > 0 {
            self.now_playing = true;
        }
    }

    fn fill_user_intent(&mut self, pre: &StepSnapshot, intent: &UserIntent) {
        match intent {
            UserIntent::ToggleQuiet { .. } => self.mark_quiet_toggle(pre),
            UserIntent::SetPaused { .. } | UserIntent::TogglePause => self.mark_pause(pre),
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
                if !speaker.is_project_speaker()
                    || canonical_platforms_slice()
                        .iter()
                        .any(|p| p.id == speaker.source && p.speaker_policy == SpeakerPolicy::Platform)
                {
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
            | UserIntent::PreviewSpeaker { .. }
            | UserIntent::TriggerVoiceProviderAction { .. }
            | UserIntent::PreviewPersona { .. }
            | UserIntent::SendTestMobileBroadcast => {}
            UserIntent::SelectSummaryProvider { .. } | UserIntent::SelectSummaryForm { .. } => {
                self.settings = true;
                self.voice_drawer = true;
            }
            UserIntent::SelectSettingsTab { .. }
            | UserIntent::SetLaunchAtLogin { .. }
            | UserIntent::SetShowTopCapsule { .. }
            | UserIntent::SetAutomaticSpeech { .. }
            | UserIntent::SetQuietHours { .. }
            | UserIntent::SetAnnouncesTurnFinish { .. }
            | UserIntent::SetPrefixMode { .. }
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
                self.mark_silenced_playback(pre);
                self.onboarding = pre.queued_len > 0;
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
        pre: &StepSnapshot,
        ui: &WorkbenchUiIntent,
    ) {
        match ui {
            WorkbenchUiIntent::SelectLineupPlatform { .. }
            | WorkbenchUiIntent::SetLineupLifecycleFilter { .. }
            | WorkbenchUiIntent::SetLineupSearchQuery { .. }
            | WorkbenchUiIntent::ClearSearchFocus => {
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
            WorkbenchUiIntent::OpenSettingsTo { .. } => {
                self.settings = true;
                self.explicit_open = Some(ShellWindowId::Settings);
            }
            WorkbenchUiIntent::OpenLineupTo { .. } => {
                self.lineup_wall = true;
                self.explicit_open = Some(ShellWindowId::Lineup);
            }
            WorkbenchUiIntent::InspectSettingsPlatform { .. }
            | WorkbenchUiIntent::SelectStatusFilter { .. } => {
                self.settings = true;
            }
            WorkbenchUiIntent::AdvanceOnboardingStep { .. } => {
                self.onboarding = true;
            }
            WorkbenchUiIntent::ToggleMenuPanel
            | WorkbenchUiIntent::WindowBecameKey { .. }
            | WorkbenchUiIntent::ApplicationReopen { .. }
            | WorkbenchUiIntent::DismissCapsule { .. } => {}
            WorkbenchUiIntent::TriggerShortcut { shortcut } => match shortcut {
                ShellShortcut::Search | ShellShortcut::LineupToggle => {}
                ShellShortcut::SettingsOpen => {
                    self.explicit_open = Some(ShellWindowId::Settings);
                }
                ShellShortcut::PlaybackTogglePause => self.mark_pause(pre),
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
                if event.is_opening {
                    return;
                }
                self.probed_speaker = Some(event.agent.clone());
                self.menu_bar = true;
                self.now_playing = true;
                self.recent_deliveries = true;
                self.bulletin = true;
                self.lineup_wall = true;
                self.voice_drawer = true;
                self.onboarding = true;
                if pre.settings_visible() {
                    self.settings = true;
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
