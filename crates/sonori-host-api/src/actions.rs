use crate::state::{
    DrawerComboField, DrawerTabId, HostRuntimeCore, LineupLifecycleFilter, StatusFilterId,
};
use serde::{Deserialize, Serialize};
use sonori_app::RuntimeCommand;
use sonori_contract::{
    CoreReducer, DomainCommand, HostTransition, IngestEvent, OnboardingStep, PlaybackTransition,
    ProviderConnectionState, QuietMode, SettingsTabId, ShellShortcut, ShellWindowId,
    SpeakerIdentity, SummaryProvider, UserIntent, VoiceProvider,
};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "intent", rename_all = "camelCase", rename_all_fields = "camelCase")]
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
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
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

fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn apply_host_intent(core: &mut HostRuntimeCore, envelope: HostIntentEnvelope) {
    let pre = crate::snapshot_patch::PreStepSnapshot::capture(core);
    let plan = crate::snapshot_patch::IntentDirtyPlan::for_envelope(core, &pre, &envelope);
    match envelope {
        HostIntentEnvelope::Contract(intent) => {
            sync_user_intent_to_workbench(core, &intent);
            if matches!(intent, UserIntent::PreviewAnnouncementSample) {
                if let Some(speaker) = core.workbench.selected_speaker.clone() {
                    let sample_text = sonori_contract::BroadcastStyle::from_persisted_opt(
                        core.session.core.settings.resolve_persona_id(&speaker).as_deref(),
                    )
                    .preview_sample()
                    .to_string();
                    core.session.audition_speaker(&speaker, sample_text);
                } else {
                    core.session.apply_user_intent(intent);
                }
            } else {
                core.session.apply_user_intent(intent);
            }
        }
        HostIntentEnvelope::Workbench(ui_intent) => {
            apply_workbench_ui_intent(core, ui_intent);
        }
    }
    let drained = core.session.drain_runtime_events_summary();
    core.sync_summary_connection_state();
    core.revision = core.revision.saturating_add(1);
    crate::snapshot_patch::apply_step_revisions(core, &pre, Some(plan), drained);
    core.write_hook_preview_status();
}

fn sync_user_intent_to_workbench(core: &mut HostRuntimeCore, intent: &UserIntent) {
    match intent {
        UserIntent::SelectSettingsTab { tab } => {
            core.session
                .machine
                .step(HostTransition::SelectSettingsTab { tab: *tab });
        }
        UserIntent::CompleteOnboarding => {
            core.workbench.onboarding_step = OnboardingStep::Report;
        }
        _ => {}
    }
}

fn apply_workbench_ui_intent(core: &mut HostRuntimeCore, intent: WorkbenchUiIntent) {
    match intent {
        WorkbenchUiIntent::SelectLineupPlatform { platform_id } => {
            core.workbench.selected_lineup_platform = platform_id;
        }
        WorkbenchUiIntent::SetLineupLifecycleFilter { filter } => {
            core.workbench.lineup_lifecycle_filter = filter;
        }
        WorkbenchUiIntent::SetLineupSearchQuery { query } => {
            core.workbench.lineup_search_query = query;
        }
        WorkbenchUiIntent::SelectLineupSpeaker { speaker } => {
            core.workbench.drawer_open = speaker.is_some();
            core.workbench.selected_speaker = speaker;
        }
        WorkbenchUiIntent::CloseVoiceDrawer => {
            core.workbench.drawer_open = false;
        }
        WorkbenchUiIntent::SelectDrawerTab { tab } => {
            core.workbench.active_drawer_tab = tab;
        }
        WorkbenchUiIntent::ToggleDrawerComboField { field } => {
            if core.workbench.expanded_combo_field == Some(field) {
                core.workbench.expanded_combo_field = None;
            } else {
                core.workbench.expanded_combo_field = Some(field);
            }
        }
        WorkbenchUiIntent::SetDrawerVoiceSearch { query } => {
            core.workbench.drawer_voice_search = query;
        }
        WorkbenchUiIntent::ClearSearchFocus => {
            core.session.machine.is_search_focused = false;
        }
        WorkbenchUiIntent::WindowBecameKey { window } => {
            if core.session.machine.visible_windows.contains(&window) {
                core.session.machine.key_window = Some(window);
            }
        }
        WorkbenchUiIntent::OpenSettingsTo { tab, platform_id } => {
            core.session
                .machine
                .step(HostTransition::SelectSettingsTab { tab });
            core.workbench.inspected_platform_id = platform_id;
            core.session.machine.step(HostTransition::OpenWindow {
                window: ShellWindowId::Settings,
            });
        }
        WorkbenchUiIntent::OpenLineupTo { platform_id } => {
            core.workbench.selected_lineup_platform = platform_id;
            core.session.machine.step(HostTransition::OpenWindow {
                window: ShellWindowId::Lineup,
            });
        }
        WorkbenchUiIntent::InspectSettingsPlatform { platform_id } => {
            core.workbench.inspected_platform_id = platform_id;
        }
        WorkbenchUiIntent::SelectStatusFilter { filter } => {
            core.workbench.status_filter = filter;
        }
        WorkbenchUiIntent::AdvanceOnboardingStep { step } => {
            core.workbench.onboarding_step = step;
        }
        WorkbenchUiIntent::ToggleMenuPanel => {
            core.session.machine.toggle_menu_panel();
        }
        WorkbenchUiIntent::TriggerShortcut { shortcut } => match shortcut {
            ShellShortcut::PlaybackTogglePause => {
                let intent = UserIntent::TogglePause;
                sync_user_intent_to_workbench(core, &intent);
                core.session.apply_user_intent(intent);
            }
            ShellShortcut::PlaybackSkip => {
                core.session
                    .machine
                    .step(HostTransition::TriggerShortcut { shortcut });
                let intent = UserIntent::SkipPlayback;
                sync_user_intent_to_workbench(core, &intent);
                core.session.apply_user_intent(intent);
            }
            ShellShortcut::PlaybackQuiet => {
                let next = matches!(core.session.core.ephemeral.quiet_mode, QuietMode::Off);
                let intent = UserIntent::ToggleQuiet { enabled: next };
                sync_user_intent_to_workbench(core, &intent);
                core.session.apply_user_intent(intent);
            }
            _ => {
                core.session
                    .machine
                    .step(HostTransition::TriggerShortcut { shortcut });
                }
        },
        WorkbenchUiIntent::ApplicationReopen {
            has_visible_windows,
        } => {
            core.session
                .machine
                .step(HostTransition::ApplicationReopen {
                    has_visible_windows,
                });
        }
        WorkbenchUiIntent::IngestReport { event } => {
            if event.is_opening {
                return;
            }
            let now_secs = if event.received_at_secs > 0 {
                event.received_at_secs
            } else {
                current_unix_secs()
            };
            let effects = core
                .session
                .core
                .apply(DomainCommand::Ingest(event), now_secs);
            core.session.apply_domain_effects(effects);
        }
        WorkbenchUiIntent::PlaybackTransition { transition } => {
            let now_secs = current_unix_secs();
            let effects = core
                .session
                .core
                .apply(DomainCommand::Playback(transition), now_secs);
            core.session.apply_domain_effects(effects);
        }
        WorkbenchUiIntent::DismissCapsule { generation } => {
            core.session.machine.capsule.dismiss_for_generation(generation);
        }
    }
}

pub fn apply_credential_action(
    core: &mut HostRuntimeCore,
    action: CredentialAction,
) -> Result<(), String> {
    let pre = crate::snapshot_patch::PreStepSnapshot::capture(core);
    match action {
        CredentialAction::SaveVoiceKey { provider, secret } => {
            let trimmed = secret.trim().to_string();
            if trimmed.is_empty() {
                return Err("voice key cannot be empty".to_string());
            }
            core.session.clear_credential_error(provider);
            core.session.provider_states.insert(
                provider,
                ProviderConnectionState::Verified { env_managed: false },
            );
            core.session
                .runtime
                .dispatch(RuntimeCommand::SaveProviderSecret {
                    provider,
                    secret: trimmed,
                });
        }
        CredentialAction::DeleteVoiceKey { provider } => {
            core.session.clear_credential_error(provider);
            core.session
                .provider_states
                .insert(provider, ProviderConnectionState::NotConnected);
            core.session
                .runtime
                .dispatch(RuntimeCommand::DeleteProviderSecret { provider });
        }
        CredentialAction::SaveSummaryKey { provider, secret } => {
            let trimmed = secret.trim().to_string();
            if trimmed.is_empty() {
                return Err("summary key cannot be empty".to_string());
            }
            core.session.apply_user_intent(UserIntent::SelectSummaryProvider { provider });
            core.workbench.summary_connected = true;
            let voice_slot = sonori_audio::summary_provider_voice_slot(provider);
            core.session.clear_credential_error(voice_slot);
            core.session.provider_states.insert(
                voice_slot,
                ProviderConnectionState::Verified { env_managed: false },
            );
            core.session
                .runtime
                .dispatch(RuntimeCommand::SaveProviderSecret {
                    provider: voice_slot,
                    secret: trimmed,
                });
        }
        CredentialAction::DeleteSummaryKey { provider } => {
            let voice_slot = sonori_audio::summary_provider_voice_slot(provider);
            core.session.clear_credential_error(voice_slot);
            core.session
                .provider_states
                .insert(voice_slot, ProviderConnectionState::NotConnected);
            core.session
                .runtime
                .dispatch(RuntimeCommand::DeleteProviderSecret {
                    provider: voice_slot,
                });
        }
        CredentialAction::RefreshCredentials => {
            core.session
                .runtime
                .dispatch(RuntimeCommand::RefreshCredentials);
        }
    }
    let drained = core.session.drain_runtime_events_summary();
    core.sync_summary_connection_state();
    core.revision = core.revision.saturating_add(1);
    let plan = crate::snapshot_patch::IntentDirtyPlan {
        settings: true,
        voice_drawer: true,
        onboarding: true,
        ..Default::default()
    };
    crate::snapshot_patch::apply_step_revisions(core, &pre, Some(plan), drained);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_app::{EditorialCommand, RuntimeCommand, RuntimeEvent};
    use sonori_contract::DomainEffect;
    use sonori_ingest::WireParseOutcome;
    use std::mem::size_of;

    #[test]
    fn enum_layouts_and_wire_json_roundtrip_stay_compact() {
        assert!(size_of::<DomainCommand>() <= 96, "DomainCommand={}", size_of::<DomainCommand>());
        assert!(size_of::<DomainEffect>() <= 160, "DomainEffect={}", size_of::<DomainEffect>());
        assert!(size_of::<WireParseOutcome>() <= 16, "WireParseOutcome={}", size_of::<WireParseOutcome>());
        assert!(size_of::<EditorialCommand>() <= 96, "EditorialCommand={}", size_of::<EditorialCommand>());
        assert!(size_of::<RuntimeCommand>() <= 128, "RuntimeCommand={}", size_of::<RuntimeCommand>());
        assert!(size_of::<RuntimeEvent>() <= 96, "RuntimeEvent={}", size_of::<RuntimeEvent>());
        assert!(size_of::<WorkbenchUiIntent>() <= 64, "WorkbenchUiIntent={}", size_of::<WorkbenchUiIntent>());
        assert!(size_of::<HostIntentEnvelope>() <= 88, "HostIntentEnvelope={}", size_of::<HostIntentEnvelope>());

        let raw = r#"{"intent":"ingestReport","event":{"reportId":"r1","agent":{"source":"codex","sessionId":"s1"},"isOpening":false,"bodyText":"done","occurredAtSecs":1,"receivedAtSecs":1,"sourceTimeUnknown":false}}"#;
        let parsed: HostIntentEnvelope = serde_json::from_str(raw).expect("deserialize boxed ingestReport");
        assert!(matches!(parsed, HostIntentEnvelope::Workbench(WorkbenchUiIntent::IngestReport { .. })));
        let roundtrip: HostIntentEnvelope =
            serde_json::from_str(&serde_json::to_string(&parsed).unwrap()).unwrap();
        assert_eq!(parsed, roundtrip);
    }
}
