use crate::projection::{build_style_groups, effective_platform_link, DEFAULT_SYSTEM_VOICE};
use crate::snapshot::StyleGroupSnapshot;
use crate::snapshot_bulletin::{project_bulletin_settings, BulletinSettingsSnapshot};
use crate::state::{BrandTileSpec, HostRuntimeCore, SettingsTabId, StatusFilterId};
use serde::{Deserialize, Serialize};
use sonori_app::LiveHostSession;
use sonori_contract::{
    canonical_platforms, OnboardingHookState, OnboardingStep, PlatformLink, PlatformSnapshotEntry,
    PrefixMode, ProviderAction, ProviderConnectionState, RetentionLimits, SpeakerIdentity,
    SpeakerPolicy, SummaryForm, SummaryProvider, VoiceProvider,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSidebarItemSnapshot {
    pub id: SettingsTabId,
    pub title: String,
    pub sf_symbol: String,
    pub is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralSettingsSnapshot {
    pub automatic_speech: bool,
    pub show_top_capsule: bool,
    pub launch_at_login: bool,
    pub show_menu_bar: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformDetailSettingSnapshot {
    pub id: String,
    pub name: String,
    pub brand_tile: BrandTileSpec,
    pub enabled: bool,
    pub requires_opt_in: bool,
    pub awaits_opt_in: bool,
    pub speaker_policy: SpeakerPolicy,
    pub default_voice_id: String,
    pub link: PlatformLink,
    pub link_label: String,
    pub is_inspected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformsSettingsSnapshot {
    pub inspected_platform_id: Option<String>,
    pub items: Vec<PlatformDetailSettingSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRowSnapshot {
    pub provider: VoiceProvider,
    pub slug: String,
    pub brand_tile: BrandTileSpec,
    pub requires_api_key: bool,
    pub connection_state: ProviderConnectionState,
    pub status_text: String,
    pub primary_action: Option<ProviderAction>,
    pub has_stored_key: bool,
    pub shows_overflow_menu: bool,
    pub default_voice_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicesSettingsSnapshot {
    pub providers: Vec<ProviderRowSnapshot>,
    pub summary_provider: SummaryProvider,
    pub summary_form: SummaryForm,
    pub summary_connected: bool,
    pub summary_status_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonasSettingsSnapshot {
    pub global_persona_id: Option<String>,
    pub style_groups: Vec<StyleGroupSnapshot>,
    pub style_prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnounceSettingsSnapshot {
    pub announces_turn_start: bool,
    pub announces_turn_finish: bool,
    pub prefix_mode: PrefixMode,
    pub custom_prefix: String,
    pub introduces_sessions: bool,
    pub quiet_hours_enabled: bool,
    pub quiet_hours_start: u8,
    pub quiet_hours_end: u8,
    pub bulletin: BulletinSettingsSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformEvidenceRowSnapshot {
    pub platform_id: String,
    pub platform_name: String,
    pub enabled: bool,
    pub link: PlatformLink,
    pub received_reports: usize,
    pub health_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusSettingsSnapshot {
    pub active_filter: StatusFilterId,
    pub retained_reports_count: usize,
    pub max_sessions_limit: usize,
    pub max_reports_per_session: usize,
    pub bound_hook_port: Option<u16>,
    pub platform_evidence: Vec<PlatformEvidenceRowSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettingsSnapshot {
    pub window_title: String,
    pub active_tab: SettingsTabId,
    pub sidebar_items: Vec<SettingsSidebarItemSnapshot>,
    pub general: GeneralSettingsSnapshot,
    pub platforms: PlatformsSettingsSnapshot,
    pub voices: VoicesSettingsSnapshot,
    pub personas: PersonasSettingsSnapshot,
    pub announce: AnnounceSettingsSnapshot,
    pub status: StatusSettingsSnapshot,
    pub about: sonori_contract::AboutSettingsSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingSourceRowSnapshot {
    pub platform_id: String,
    pub platform_name: String,
    pub brand_tile: BrandTileSpec,
    pub enabled: bool,
    pub hook_state: OnboardingHookState,
    pub hook_state_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingSnapshot {
    pub window_title: String,
    pub current_step: OnboardingStep,
    pub step_title: String,
    pub steps: Vec<OnboardingStep>,
    pub is_completed: bool,
    pub is_deferred: bool,
    pub preview_speaker: SpeakerIdentity,
    pub selected_voice_id: String,
    pub sources: Vec<OnboardingSourceRowSnapshot>,
    pub has_ready_source: bool,
    pub has_received_report: bool,
}

pub(crate) fn project_settings(
    core: &HostRuntimeCore,
    platforms: &[PlatformSnapshotEntry],
) -> ShellSettingsSnapshot {
    project_settings_with_license(core, platforms, true)
}

pub(crate) fn project_settings_with_license(
    core: &HostRuntimeCore,
    platforms: &[PlatformSnapshotEntry],
    include_license: bool,
) -> ShellSettingsSnapshot {
    let active_tab = core.workbench.active_settings_tab;
    let sidebar_items = SettingsTabId::ALL
        .iter()
        .map(|&tab| SettingsSidebarItemSnapshot {
            id: tab,
            title: tab.title().to_string(),
            sf_symbol: tab.sf_symbol().to_string(),
            is_selected: tab == active_tab,
        })
        .collect();

    let canonical = canonical_platforms();
    let platform_items = platforms
        .iter()
        .map(|p| {
            let desc = canonical.iter().find(|c| c.id == p.id);
            let (link, link_label, _) = effective_platform_link(&core.session, p);
            PlatformDetailSettingSnapshot {
                id: p.id.clone(),
                name: p.name.clone(),
                brand_tile: BrandTileSpec::for_platform(&p.id),
                enabled: p.enabled,
                requires_opt_in: desc.map(|d| d.requires_opt_in).unwrap_or(true),
                awaits_opt_in: p.awaits_opt_in,
                speaker_policy: desc.map(|d| d.speaker_policy).unwrap_or(SpeakerPolicy::Project),
                default_voice_id: p.default_voice_id.clone(),
                link,
                link_label,
                is_inspected: core.workbench.inspected_platform_id.as_deref() == Some(&p.id),
            }
        })
        .collect();

    let providers = VoiceProvider::ALL
        .iter()
        .map(|&prov| {
            let st = core
                .session
                .provider_states
                .get(&prov)
                .cloned()
                .unwrap_or(if !prov.requires_api_key() {
                    ProviderConnectionState::Verified { env_managed: false }
                } else {
                    ProviderConnectionState::NotConnected
                });
            ProviderRowSnapshot {
                provider: prov,
                slug: prov.slug().to_string(),
                brand_tile: BrandTileSpec::for_voice_provider(Some(prov)),
                requires_api_key: prov.requires_api_key(),
                status_text: st.status_text().to_string(),
                primary_action: st.primary_action(),
                has_stored_key: st.has_stored_key(),
                shows_overflow_menu: st.shows_overflow_menu(),
                connection_state: st,
                default_voice_id: LiveHostSession::default_voice_for_provider(prov).to_string(),
                last_error: core.session.credential_error(prov).map(str::to_string),
            }
        })
        .collect();

    let platform_evidence = platforms
        .iter()
        .map(|p| {
            let count = core
                .session
                .core
                .ephemeral
                .reports
                .iter()
                .filter(|r| r.agent.source == p.id)
                .count();
            let (link, _, health_status) = effective_platform_link(&core.session, p);
            PlatformEvidenceRowSnapshot {
                platform_id: p.id.clone(),
                platform_name: p.name.clone(),
                enabled: p.enabled,
                link,
                received_reports: count,
                health_status,
            }
        })
        .collect();

    let playback = &core.session.core.settings.playback;
    ShellSettingsSnapshot {
        window_title: active_tab.title().to_string(),
        active_tab,
        sidebar_items,
        general: GeneralSettingsSnapshot {
            automatic_speech: playback.automatic_speech,
            show_top_capsule: playback.show_top_capsule,
            launch_at_login: playback.launch_at_login,
            show_menu_bar: playback.show_menu_bar,
        },
        platforms: PlatformsSettingsSnapshot {
            inspected_platform_id: core.workbench.inspected_platform_id.clone(),
            items: platform_items,
        },
        voices: VoicesSettingsSnapshot {
            providers,
            summary_provider: core.session.core.settings.summary_provider(),
            summary_form: core.session.core.settings.summary_form(),
            summary_connected: core.workbench.summary_connected,
            summary_status_text: if core.workbench.summary_connected {
                "已连接"
            } else {
                "未连接"
            }
            .to_string(),
        },
        personas: PersonasSettingsSnapshot {
            global_persona_id: playback.global_persona_id.clone(),
            style_groups: build_style_groups(playback.global_persona_id.as_deref()),
            style_prompt: core.session.core.settings.bulletin.style_prompt.clone(),
        },
        announce: AnnounceSettingsSnapshot {
            announces_turn_start: playback.announces_turn_start,
            announces_turn_finish: playback.announces_turn_finish,
            prefix_mode: playback.prefix_mode,
            custom_prefix: playback.custom_prefix.clone(),
            introduces_sessions: playback.introduces_sessions,
            quiet_hours_enabled: playback.quiet_hours_enabled,
            quiet_hours_start: playback.quiet_hours_start,
            quiet_hours_end: playback.quiet_hours_end,
            bulletin: project_bulletin_settings(core),
        },
        status: StatusSettingsSnapshot {
            active_filter: core.workbench.status_filter,
            retained_reports_count: core.session.core.ephemeral.reports.len(),
            max_sessions_limit: RetentionLimits::LIVE.sessions,
            max_reports_per_session: RetentionLimits::LIVE.reports_per_session,
            bound_hook_port: core.session.runtime.bound_hook_port(),
            platform_evidence,
            last_error: core.session.last_error.clone(),
        },
        about: sonori_contract::AboutSettingsSnapshot {
            app_name: "Sonori".to_string(),
            tagline: "macOS 智能体播报中枢 · 让每一个 Agent 拥有自己的声音".to_string(),
            copyright: "Copyright © 2026 Xianwei Zhang".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            build: sonori_contract::SONORI_BUILD_NUMBER.to_string(),
            architecture: core.session.update_state.current_architecture.clone(),
            minimum_system_version: "14.0+".to_string(),
            repo_url: "https://github.com/semantic-craft/sonori".to_string(),
            releases_url: "https://github.com/semantic-craft/sonori/releases".to_string(),
            license_spdx: "MIT".to_string(),
            license_text: if include_license {
                include_str!("../../../LICENSE").to_string()
            } else {
                String::new()
            },
            update: core.session.update_state.clone(),
        },
    }
}

pub(crate) fn project_onboarding(
    core: &HostRuntimeCore,
    platforms: &[PlatformSnapshotEntry],
) -> OnboardingSnapshot {
    let preview_speaker = SpeakerIdentity::onboarding_preview();
    let selected_voice_id = core
        .session
        .core
        .resolve_voice(&SpeakerIdentity::platform_speaker("codex"), DEFAULT_SYSTEM_VOICE)
        .voice_id;
    let sources: Vec<OnboardingSourceRowSnapshot> = platforms
        .iter()
        .map(|p| {
            let (link, _, _) = effective_platform_link(&core.session, p);
            let hook_state = match link {
                PlatformLink::Watching | PlatformLink::External => OnboardingHookState::Listener,
                PlatformLink::HookInstalled => OnboardingHookState::Installed,
                PlatformLink::HookReceived { .. } => OnboardingHookState::PluginReceived,
                PlatformLink::AwaitingOptIn | PlatformLink::TurnedOff | PlatformLink::Unlinked => {
                    OnboardingHookState::Missing
                }
            };
            OnboardingSourceRowSnapshot {
                platform_id: p.id.clone(),
                platform_name: p.name.clone(),
                brand_tile: BrandTileSpec::for_platform(&p.id),
                enabled: p.enabled,
                hook_state,
                hook_state_label: hook_state.label().to_string(),
            }
        })
        .collect();
    let has_ready_source = sources.iter().any(|s| s.hook_state.is_ready());
    let has_received_report = !core.session.core.ephemeral.reports.is_empty();

    OnboardingSnapshot {
        window_title: "开始使用 Sonori".to_string(),
        current_step: core.workbench.onboarding_step,
        step_title: core.workbench.onboarding_step.title().to_string(),
        steps: vec![OnboardingStep::Sources, OnboardingStep::Voice, OnboardingStep::Report],
        is_completed: core.session.core.settings.playback.onboarding_completed,
        is_deferred: core.session.core.settings.playback.onboarding_deferred,
        preview_speaker,
        selected_voice_id,
        sources,
        has_ready_source,
        has_received_report,
    }
}
