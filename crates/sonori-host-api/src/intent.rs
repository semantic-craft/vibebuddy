use crate::state::{DrawerComboField, DrawerTabId, LineupLifecycleFilter, StatusFilterId};
use serde::{Deserialize, Serialize};
use sonori_contract::{
    IngestEvent, OnboardingStep, PlaybackTransition, SettingsTabId, ShellShortcut, ShellWindowId,
    SpeakerIdentity, SummaryProvider, UserIntent, VoiceProvider,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "intent",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WorkbenchUiIntent {
    SelectLineupPlatform {
        platform_id: Option<String>,
    },
    SetLineupLifecycleFilter {
        filter: LineupLifecycleFilter,
    },
    SetLineupSearchQuery {
        query: String,
    },
    SelectLineupSpeaker {
        speaker: Option<SpeakerIdentity>,
    },
    CloseVoiceDrawer,
    SelectDrawerTab {
        tab: DrawerTabId,
    },
    ToggleDrawerComboField {
        field: DrawerComboField,
    },
    SetDrawerVoiceSearch {
        query: String,
    },
    ClearSearchFocus,
    WindowBecameKey {
        window: ShellWindowId,
    },
    OpenSettingsTo {
        tab: SettingsTabId,
        #[serde(default)]
        platform_id: Option<String>,
    },
    OpenLineupTo {
        #[serde(default)]
        platform_id: Option<String>,
    },
    InspectSettingsPlatform {
        platform_id: Option<String>,
    },
    SelectStatusFilter {
        filter: StatusFilterId,
    },
    AdvanceOnboardingStep {
        step: OnboardingStep,
    },
    ToggleMenuPanel,
    TriggerShortcut {
        shortcut: ShellShortcut,
    },
    ApplicationReopen {
        has_visible_windows: bool,
    },
    IngestReport {
        event: Box<IngestEvent>,
    },
    PlaybackTransition {
        transition: PlaybackTransition,
    },
    DismissCapsule {
        #[serde(default)]
        generation: Option<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HostIntentEnvelope {
    Contract(UserIntent),
    Workbench(WorkbenchUiIntent),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CredentialAction {
    SaveVoiceKey {
        provider: VoiceProvider,
        secret: String,
    },
    DeleteVoiceKey {
        provider: VoiceProvider,
    },
    SaveSummaryKey {
        provider: SummaryProvider,
        secret: String,
    },
    DeleteSummaryKey {
        provider: SummaryProvider,
    },
    RefreshCredentials,
}
