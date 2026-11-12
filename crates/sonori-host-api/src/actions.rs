use crate::state::{
    DrawerComboField, DrawerTabId, HostRuntimeCore, LineupLifecycleFilter, SettingsTabId,
    StatusFilterId,
};
use serde::{Deserialize, Serialize};
use sonori_app::RuntimeCommand;
use sonori_contract::{
    CoreReducer, DomainCommand, HostTransition, IngestEvent, OnboardingStep, PlaybackTransition,
    ProviderConnectionState, QuietMode, QuickPresetId, SettingsPanelId, ShellShortcut,
    SpeakerIdentity, SummaryForm, SummaryProvider, UserIntent, VoiceProvider,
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
    SetCustomDeliveryCue {
        speaker: SpeakerIdentity,
        cue: String,
    },
    SelectReadingShape {
        speaker: SpeakerIdentity,
        shape: SummaryForm,
    },
    SelectSettingsTab {
        tab: SettingsTabId,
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
        event: IngestEvent,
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
    match envelope {
        HostIntentEnvelope::Contract(intent) => {
            sync_user_intent_to_workbench(core, &intent);
            core.session.apply_user_intent(intent);
        }
        HostIntentEnvelope::Workbench(ui_intent) => {
            apply_workbench_ui_intent(core, ui_intent);
        }
    }
    let _ = core.session.drain_runtime_events();
    core.sync_summary_connection_state();
    core.revision = core.revision.saturating_add(1);
    core.write_hook_preview_status();
}

fn sync_user_intent_to_workbench(core: &mut HostRuntimeCore, intent: &UserIntent) {
    match intent {
        UserIntent::SetPaused { paused } => {
            core.session.machine.is_paused = *paused;
        }
        UserIntent::TogglePause => {
            let next = !core.session.core.ephemeral.is_paused;
            core.session.machine.is_paused = next;
        }
        UserIntent::ToggleQuiet { enabled } => {
            core.session
                .machine
                .step(HostTransition::SetManualDoNotDisturb { enabled: *enabled });
            core.workbench.quiet_mode = if *enabled {
                QuietMode::Manual
            } else {
                QuietMode::Off
            };
        }
        UserIntent::SelectSettingsPanel { panel } => {
            core.session
                .machine
                .step(HostTransition::SelectSettingsPanel { panel: *panel });
            core.workbench.active_settings_tab = match panel {
                SettingsPanelId::General => SettingsTabId::General,
                SettingsPanelId::Voices => SettingsTabId::Voices,
                SettingsPanelId::Personas => SettingsTabId::Personas,
                SettingsPanelId::Sources => SettingsTabId::Platforms,
            };
        }
        UserIntent::SetLaunchAtLogin { enabled } => {
            core.workbench.launch_at_login = *enabled;
        }
        UserIntent::SetShowTopCapsule { enabled } => {
            core.workbench.show_top_capsule = *enabled;
            if !*enabled {
                core.session.machine.step(HostTransition::HideCapsule);
            }
        }
        UserIntent::SetShowMenuBar { show } => {
            core.session
                .machine
                .step(HostTransition::SetShowMenuBar { show: *show });
            core.session.sync_activation_policy();
        }
        UserIntent::SetAutomaticSpeech { enabled } => {
            core.workbench.automatic_speech = *enabled;
        }
        UserIntent::SetQuietHours {
            enabled,
            start_hour,
            end_hour,
        } => {
            core.workbench.quiet_hours_enabled = *enabled;
            core.workbench.quiet_hours_start = *start_hour;
            core.workbench.quiet_hours_end = *end_hour;
        }
        UserIntent::SetAnnouncesTurnStart { .. } => {
            core.workbench.announces_turn_start = false;
        }
        UserIntent::SetAnnouncesTurnFinish { enabled } => {
            core.workbench.announces_turn_finish = *enabled;
        }
        UserIntent::SetPrefixMode {
            mode,
            custom_prefix,
        } => {
            core.workbench.prefix_mode = *mode;
            core.workbench.custom_prefix = custom_prefix.clone();
        }
        UserIntent::SetIntroducesSessions { .. } => {
            core.workbench.introduces_sessions = false;
        }
        UserIntent::SelectSummaryProvider { provider } => {
            core.workbench.summary_provider = *provider;
            core.session.summary_provider = *provider;
            core.session.core.settings.summary_provider = Some(*provider);
        }
        UserIntent::SelectSummaryForm { form } => {
            core.workbench.summary_form = *form;
            core.session.summary_form = *form;
            core.session.core.settings.summary_form = Some(*form);
        }
        UserIntent::SetGlobalPersona { persona_id } => {
            core.workbench.global_persona_id = persona_id.clone();
        }
        UserIntent::CompleteOnboarding => {
            core.workbench.onboarding_completed = true;
            core.workbench.onboarding_step = OnboardingStep::Report;
        }
        UserIntent::DeferOnboarding => {
            core.workbench.onboarding_deferred = true;
        }
        UserIntent::ApplyQuickPreset { speaker, preset } => {
            let entry = core
                .workbench
                .speaker_configs
                .entry(speaker.clone())
                .or_default();
            if *preset == QuickPresetId::ShapeAction {
                entry.reading_shape = SummaryForm::Short;
            } else {
                entry.persona_id = Some(preset.slug().to_string());
                entry.delivery_id = Some(preset.slug().to_string());
            }
        }
        UserIntent::SetSpeakerRate {
            speaker,
            rate_milli,
        } => {
            core.workbench
                .speaker_configs
                .entry(speaker.clone())
                .or_default()
                .rate_milli = (*rate_milli).clamp(500, 2000);
        }
        UserIntent::SetSpeakerVolume {
            speaker,
            volume_milli,
        } => {
            core.workbench
                .speaker_configs
                .entry(speaker.clone())
                .or_default()
                .volume_milli = (*volume_milli).clamp(0, 2000);
        }
        UserIntent::SetSpeakerMuted { speaker, muted } => {
            core.workbench
                .speaker_configs
                .entry(speaker.clone())
                .or_default()
                .muted = *muted;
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
        WorkbenchUiIntent::SetCustomDeliveryCue { speaker, cue } => {
            core.workbench
                .speaker_configs
                .entry(speaker)
                .or_default()
                .custom_delivery_cue = cue;
        }
        WorkbenchUiIntent::SelectReadingShape { speaker, shape } => {
            core.workbench
                .speaker_configs
                .entry(speaker)
                .or_default()
                .reading_shape = shape;
        }
        WorkbenchUiIntent::SelectSettingsTab { tab } => {
            core.workbench.active_settings_tab = tab;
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
                let next = !(core.session.machine.manual_dnd
                    || !matches!(core.workbench.quiet_mode, QuietMode::Off));
                let intent = UserIntent::ToggleQuiet { enabled: next };
                sync_user_intent_to_workbench(core, &intent);
                core.session.apply_user_intent(intent);
            }
            _ => {
                core.session
                    .machine
                    .step(HostTransition::TriggerShortcut { shortcut });
                core.session.sync_activation_policy();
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
            core.session.sync_activation_policy();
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
    let mut wait_for_worker = false;
    match action {
        CredentialAction::SaveVoiceKey { provider, secret } => {
            let trimmed = secret.trim().to_string();
            if trimmed.is_empty() {
                return Err("voice key cannot be empty".to_string());
            }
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
            wait_for_worker = true;
        }
        CredentialAction::DeleteVoiceKey { provider } => {
            core.session
                .provider_states
                .insert(provider, ProviderConnectionState::NotConnected);
            core.session
                .runtime
                .dispatch(RuntimeCommand::DeleteProviderSecret { provider });
            wait_for_worker = true;
        }
        CredentialAction::SaveSummaryKey { provider, secret } => {
            let trimmed = secret.trim().to_string();
            if trimmed.is_empty() {
                return Err("summary key cannot be empty".to_string());
            }
            core.workbench.summary_provider = provider;
            core.session.summary_provider = provider;
            core.session.core.settings.summary_provider = Some(provider);
            if let Some(path) = &core.session.state_json_path {
                let _ = sonori_app::StateBootstrap::save_domain_settings_atomically(
                    path,
                    &core.session.core.settings,
                );
            }
            core.workbench.summary_connected = true;
            let voice_slot = match provider {
                SummaryProvider::Gemini => VoiceProvider::Gemini,
                SummaryProvider::Qwen => VoiceProvider::Qwen,
                SummaryProvider::Openai => VoiceProvider::Openai,
                SummaryProvider::Deepseek => VoiceProvider::Deepseek,
                SummaryProvider::Grok => VoiceProvider::Grok,
            };
            core.session
                .runtime
                .dispatch(RuntimeCommand::SaveProviderSecret {
                    provider: voice_slot,
                    secret: trimmed,
                });
            wait_for_worker = true;
        }
        CredentialAction::DeleteSummaryKey { provider } => {
            if core.workbench.summary_provider == provider {
                core.workbench.summary_connected = false;
            }
            let voice_slot = match provider {
                SummaryProvider::Gemini => VoiceProvider::Gemini,
                SummaryProvider::Qwen => VoiceProvider::Qwen,
                SummaryProvider::Openai => VoiceProvider::Openai,
                SummaryProvider::Deepseek => VoiceProvider::Deepseek,
                SummaryProvider::Grok => VoiceProvider::Grok,
            };
            core.session
                .runtime
                .dispatch(RuntimeCommand::DeleteProviderSecret {
                    provider: voice_slot,
                });
            wait_for_worker = true;
        }
        CredentialAction::RefreshCredentials => {
            core.session
                .runtime
                .dispatch(RuntimeCommand::RefreshCredentials);
        }
    }
    if wait_for_worker {
        for _ in 0..20 {
            if core.session.drain_runtime_events() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    } else {
        let _ = core.session.drain_runtime_events();
    }
    core.sync_summary_connection_state();
    core.revision = core.revision.saturating_add(1);
    Ok(())
}
