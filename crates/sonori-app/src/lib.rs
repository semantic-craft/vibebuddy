use serde::{Deserialize, Serialize};
use serde_json::Value;
use sonori_audio::{
    base64_encode, build_provider_request, decode_audio_to_pcm24k_mono, parse_provider_response,
    wrap_pcm16_as_wav, ContinuousPcmQueue, ProviderSynthesisConfig, ProviderWireResponse,
};
use sonori_contract::{
    canonical_platforms, ActivationPolicy, AxIdentifier, CoreReducer, CredentialReadStatus,
    DomainCommand, DomainEffect, GenerationId, HostTransition, IngestEvent, OnboardingStep,
    PlatformLink, PlaybackPhase, PlaybackTransition, ProviderAction, ProviderConnectionState,
    QuietMode, SettingsPanelId, ShellShortcut, ShellWindowId, SpeakerIdentity, SpeakerProfile,
    SpeechErrorCode, UserIntent, VoiceProvider, VoiceSource,
};
use sonori_domain::{
    is_platform_enabled, normalize_source_id, platform_awaits_opt_in, set_platform_enabled,
    CoreState, DomainSettings,
};
use sonori_ingest::{HookEndpoint, HookInstaller, PlatformId};
use sonori_macos_sys::{
    AppKitHostBridge, AvSpeechEngine, CredentialSlot, CredentialVault, HostShellMachine,
    InMemoryKeychainBackend, MacosAudioPlayer, MacosHttpClient, MacosRuntimeProbe,
    NativeEventLoopBridge, SystemSpeechBackend, SystemVoiceParams, VerificationSession,
};
use sonori_ui::brand::MenuBarState;
use sonori_ui::lineup_wall::{
    bind_lineup_wall_keys, LineupActionCallback, LineupWallAction, LineupWallSnapshot,
    LineupWindowController,
};
use sonori_ui::menu_panel::{
    bind_menu_panel_keys, CapsulePanelModel, CapsuleWindowController, MenuActionCallback,
    MenuBarPanelSnapshot, MenuBarPopupController, MenuPanelAction, NowPlayingDisplay,
    RecentReportItem, TrayMount,
};
use sonori_ui::onboarding_view::{
    bind_onboarding_view_keys, OnboardingActionCallback, OnboardingViewAction,
    OnboardingViewSnapshot, OnboardingWindowController,
};
use sonori_ui::settings_view::{
    bind_settings_view_keys, SettingsActionCallback, SettingsTab, SettingsViewAction,
    SettingsViewSnapshot, SettingsViewState, SettingsWindowController, StatusFilterPill,
};
use sonori_ui::theme::Theme;
use sonori_ui::voice_drawer::VoicePickerModel;
use sonori_ui::{
    LineupPreviewFixture, LineupSpeakerCandidate, MutedSpeakerEntry, OnboardingBannerMode,
    OnboardingInteraction, PanelStatusInput, PlatformDetailState, PlatformSpeakerRowSpec,
    SettingsInteraction, UiShellProjection,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ALL_VOICE_PROVIDERS: [VoiceProvider; 9] = [
    VoiceProvider::EdgeTTS,
    VoiceProvider::Openai,
    VoiceProvider::Qwen,
    VoiceProvider::Doubao,
    VoiceProvider::Gemini,
    VoiceProvider::Grok,
    VoiceProvider::Minimax,
    VoiceProvider::Mimo,
    VoiceProvider::Deepseek,
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CliArgs {
    pub version_json: bool,
    pub ui_smoke_test: bool,
    pub lineup_preview: bool,
    pub onboarding_preview: bool,
    pub hook_preview: bool,
    pub hook_pipeline_fixture: bool,
    pub installation_check: bool,
    pub open_settings: bool,
    pub open_menu_panel: bool,
    pub open_lineup: bool,
    pub open_lineup_after_secs: Option<f64>,
    pub menu_bar_capture: bool,
    pub qa_lifetime_seconds: Option<u64>,
    pub data_directory: Option<PathBuf>,
    pub hook_port: Option<u16>,
    pub hook_token_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeHoldPolicy {
    pub max_hold: Duration,
    pub orphan_grace: Duration,
}

impl CliArgs {
    pub fn parse_from<I, S>(iter: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let raw: Vec<String> = iter.into_iter().map(Into::into).collect();
        let mut args = Self::default();
        let mut idx = 0;
        while idx < raw.len() {
            match raw[idx].as_str() {
                "--version-json" => args.version_json = true,
                "--ui-smoke-test" => args.ui_smoke_test = true,
                "--lineup-preview" => args.lineup_preview = true,
                "--onboarding-preview" => args.onboarding_preview = true,
                "--hook-preview" => args.hook_preview = true,
                "--hook-pipeline-fixture" => args.hook_pipeline_fixture = true,
                "--installation-check" => args.installation_check = true,
                "--open-settings" => args.open_settings = true,
                "--open-menu-panel" => args.open_menu_panel = true,
                "--open-lineup" => args.open_lineup = true,
                "--menu-bar-capture" => args.menu_bar_capture = true,
                "--open-lineup-after" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --open-lineup-after".to_string())?;
                    args.open_lineup_after_secs = Some(
                        val.parse::<f64>()
                            .map_err(|e| format!("invalid --open-lineup-after: {e}"))?,
                    );
                }
                "--qa-lifetime-seconds" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --qa-lifetime-seconds".to_string())?;
                    args.qa_lifetime_seconds = Some(
                        val.parse::<u64>()
                            .map_err(|e| format!("invalid --qa-lifetime-seconds: {e}"))?,
                    );
                }
                "--data-directory" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --data-directory".to_string())?;
                    args.data_directory = Some(PathBuf::from(val));
                }
                "--hook-port" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --hook-port".to_string())?;
                    args.hook_port = Some(
                        val.parse::<u16>()
                            .map_err(|e| format!("invalid --hook-port: {e}"))?,
                    );
                }
                "--hook-token-file" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --hook-token-file".to_string())?;
                    args.hook_token_file = Some(PathBuf::from(val));
                }
                _ => {}
            }
            idx += 1;
        }
        Ok(args)
    }

    pub fn is_isolated(&self) -> bool {
        self.ui_smoke_test || self.installation_check
    }

    pub fn hold_duration(&self) -> Option<Duration> {
        let is_preview = self.lineup_preview || self.onboarding_preview || self.hook_preview;
        match self.qa_lifetime_seconds {
            Some(0) => None,
            Some(secs) => Some(Duration::from_secs(secs)),
            None if is_preview => Some(Duration::from_secs(30 * 60)),
            None => None,
        }
    }

    pub fn runtime_hold_policy(&self) -> Option<RuntimeHoldPolicy> {
        let nominal = self.hold_duration()?;
        let max_hold = if self.ui_smoke_test
            && nominal == Duration::from_secs(30 * 60)
            && std::env::var_os("SONORI_QA_HOLD_FULL").is_none()
        {
            Duration::from_millis(3500)
        } else {
            nominal
        };
        Some(RuntimeHoldPolicy {
            max_hold,
            orphan_grace: Duration::from_secs(5),
        })
    }
}

pub struct SwiftV5StateBootstrap;

impl SwiftV5StateBootstrap {
    pub fn default_resident_state_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Sonori")
                .join("state.json"),
        )
    }

    pub fn format_provider_voice_token(provider_raw: Option<&str>, voice_id: &str) -> String {
        let trimmed_voice = voice_id.trim();
        if trimmed_voice.contains(':') {
            return trimmed_voice.to_string();
        }
        let Some(p) = provider_raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return trimmed_voice.to_string();
        };
        let p_lower = p.to_ascii_lowercase();
        if matches!(p_lower.as_str(), "system" | "edge" | "edgetts" | "edge-tts") {
            trimmed_voice.to_string()
        } else {
            format!("{p_lower}:{trimmed_voice}")
        }
    }

    pub fn parse_provider_slug(slug: &str) -> Option<VoiceProvider> {
        match slug.trim().to_ascii_lowercase().as_str() {
            "edge" | "edgetts" | "edge-tts" => Some(VoiceProvider::EdgeTTS),
            "openai" => Some(VoiceProvider::Openai),
            "qwen" | "dashscope" => Some(VoiceProvider::Qwen),
            "doubao" | "volcengine" => Some(VoiceProvider::Doubao),
            "gemini" | "google" => Some(VoiceProvider::Gemini),
            "grok" | "xai" => Some(VoiceProvider::Grok),
            "minimax" => Some(VoiceProvider::Minimax),
            "mimo" | "xiaomi" => Some(VoiceProvider::Mimo),
            "deepseek" => Some(VoiceProvider::Deepseek),
            _ => None,
        }
    }

    pub fn split_voice_token(token: &str) -> (Option<VoiceProvider>, String) {
        let trimmed = token.trim();
        if let Some((prefix, rest)) = trimmed.split_once(':') {
            if prefix.trim().eq_ignore_ascii_case("system") {
                return (None, rest.trim().to_string());
            }
            if let Some(provider) = Self::parse_provider_slug(prefix) {
                return (Some(provider), rest.trim().to_string());
            }
        }
        if trimmed.contains("Neural") {
            return (Some(VoiceProvider::EdgeTTS), trimmed.to_string());
        }
        if matches!(
            trimmed,
            "alloy"
                | "ash"
                | "ballad"
                | "coral"
                | "echo"
                | "fable"
                | "marin"
                | "nova"
                | "onyx"
                | "sage"
                | "shimmer"
                | "verse"
        ) {
            return (Some(VoiceProvider::Openai), trimmed.to_string());
        }
        if trimmed.starts_with("female-") || trimmed.starts_with("male-") {
            return (Some(VoiceProvider::Minimax), trimmed.to_string());
        }
        (None, trimmed.to_string())
    }

    pub fn voice_display_name_for_token(token: &str) -> String {
        let (_, voice_id) = Self::split_voice_token(token);
        for (vid, name, _, _, _) in VoicePickerModel::canonical_catalog() {
            if vid.eq_ignore_ascii_case(&voice_id) || vid.eq_ignore_ascii_case(token.trim()) {
                return name;
            }
        }
        match voice_id.as_str() {
            "zh-CN-XiaoxiaoNeural" => "晓晓".to_string(),
            "zh-CN-YunxiNeural" => "云希".to_string(),
            "marin" => "Marin".to_string(),
            "alloy" | "openai-alloy" => "Alloy".to_string(),
            "Cherry" | "cherry" | "qwen-cherry" => "芊悦 Cherry".to_string(),
            "Ethan" | "ethan" | "qwen-ethan" => "晨煦 Ethan".to_string(),
            "female-shaonv" => "少女".to_string(),
            "Kore" | "kore" => "Kore".to_string(),
            "Eve" | "eve" | "grok-eve" => "Eve".to_string(),
            "zh_female_vv_uranus_bigtts" | "doubao-vv" => "灿灿".to_string(),
            "Ting-Ting" | "system-tingting" => "婷婷 (macOS)".to_string(),
            other => other.to_string(),
        }
    }

    pub fn ensure_lineup_populated(
        core: &CoreState,
        shell: &mut UiShellProjection,
        agents_json: Option<&Vec<Value>>,
    ) {
        let platforms = canonical_platforms();
        let mut enabled_platforms = BTreeSet::new();
        for p in &platforms {
            let link = if !is_platform_enabled(p, &core.settings.preferences) {
                if platform_awaits_opt_in(p, &core.settings.preferences) {
                    PlatformLink::AwaitingOptIn
                } else {
                    PlatformLink::TurnedOff
                }
            } else {
                enabled_platforms.insert(p.id.clone());
                let prev = shell
                    .settings_state
                    .sources
                    .platform_links
                    .get(&p.id)
                    .copied();
                match prev {
                    Some(
                        PlatformLink::HookInstalled
                        | PlatformLink::HookReceived { .. }
                        | PlatformLink::External
                        | PlatformLink::Watching
                        | PlatformLink::AwaitingPlugin,
                    ) => prev.unwrap(),
                    _ if matches!(
                        p.id.as_str(),
                        "codex" | "deepseek-harness" | "grok-bot" | "herdr"
                    ) =>
                    {
                        PlatformLink::Watching
                    }
                    _ if p.id == "cindy" => PlatformLink::AwaitingPlugin,
                    _ => PlatformLink::HookInstalled,
                }
            };
            shell
                .settings_state
                .sources
                .platform_links
                .insert(p.id.clone(), link);
        }
        if enabled_platforms.is_empty() {
            enabled_platforms.insert("codex".to_string());
        }

        if shell.lineup_preview.is_some() && agents_json.is_none() && core.settings.speakers.is_empty() {
            return;
        }

        let mut agent_meta: BTreeMap<SpeakerIdentity, (Option<String>, bool)> = BTreeMap::new();
        if let Some(arr) = agents_json {
            for agent_val in arr {
                let Some(aobj) = agent_val.as_object() else {
                    continue;
                };
                let identity = if let Some(id_obj) = aobj.get("id").and_then(Value::as_object) {
                    let src = id_obj.get("source").and_then(Value::as_str).unwrap_or("");
                    let sid = id_obj
                        .get("sessionID")
                        .or_else(|| id_obj.get("sessionId"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if src.is_empty() || sid.is_empty() {
                        None
                    } else {
                        Some(SpeakerIdentity {
                            source: normalize_source_id(src),
                            session_id: sid.to_string(),
                        })
                    }
                } else {
                    let src = aobj.get("source").and_then(Value::as_str).unwrap_or("");
                    let sid = aobj
                        .get("sessionID")
                        .or_else(|| aobj.get("sessionId"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if src.is_empty() || sid.is_empty() {
                        None
                    } else {
                        Some(SpeakerIdentity {
                            source: normalize_source_id(src),
                            session_id: sid.to_string(),
                        })
                    }
                };
                let Some(spk) = identity else {
                    continue;
                };
                let name = aobj
                    .get("displayName")
                    .or_else(|| aobj.get("title"))
                    .or_else(|| aobj.get("nickname"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                let active = aobj.get("ended").and_then(Value::as_bool) != Some(true);
                agent_meta.insert(spk, (name, active));
            }
        }

        let mut candidates = Vec::new();
        for p in &platforms {
            let plat_spk = SpeakerIdentity::platform_speaker(&p.id);
            let res = core.settings.resolve_voice(&plat_spk, "zh-CN-XiaoxiaoNeural");
            let voice_display_name = Self::voice_display_name_for_token(&res.voice_id);
            let is_muted = shell
                .settings_state
                .general
                .muted_projects
                .iter()
                .any(|m| m.identity == plat_spk);
            candidates.push(LineupSpeakerCandidate {
                identity: plat_spk.clone(),
                display_name: p.name.clone(),
                voice_display_name,
                voice_source: VoiceSource::PlatformDefault,
                followed_speaker_display_name: None,
                is_pinned: core.settings.pinned_speakers.contains(&plat_spk),
                is_active_session: true,
                is_merged_into_project_or_platform: false,
                is_muted,
                is_manual: !shell.settings_state.general.automatic_speech,
                is_speaking: false,
                is_paused: core.ephemeral.is_paused,
                opening_prefix: None,
            });
        }

        for spk in core.settings.speakers.keys() {
            if spk.is_platform_speaker() {
                continue;
            }
            let res = core.settings.resolve_voice(spk, "zh-CN-XiaoxiaoNeural");
            let voice_display_name = Self::voice_display_name_for_token(&res.voice_id);
            let (meta_name, meta_active) = agent_meta.get(spk).cloned().unwrap_or((None, true));
            let display_name = meta_name.unwrap_or_else(|| {
                spk.session_id
                    .strip_prefix("project:")
                    .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
                    .unwrap_or(&spk.session_id)
                    .to_string()
            });
            let plat_name = platforms
                .iter()
                .find(|p| p.id == spk.source)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| spk.source.clone());
            let followed_speaker_display_name = match &res.source {
                VoiceSource::Own => None,
                VoiceSource::PlatformDefault | VoiceSource::Speaker(_) => Some(plat_name),
            };
            let is_muted = shell
                .settings_state
                .general
                .muted_projects
                .iter()
                .any(|m| &m.identity == spk);
            candidates.push(LineupSpeakerCandidate {
                identity: spk.clone(),
                display_name,
                voice_display_name,
                voice_source: res.source,
                followed_speaker_display_name,
                is_pinned: core.settings.pinned_speakers.contains(spk),
                is_active_session: meta_active,
                is_merged_into_project_or_platform: false,
                is_muted,
                is_manual: !shell.settings_state.general.automatic_speech,
                is_speaking: false,
                is_paused: core.ephemeral.is_paused,
                opening_prefix: None,
            });
        }

        shell.lineup_preview = Some(LineupPreviewFixture {
            enabled_platforms,
            global_persona_id: shell
                .settings_state
                .personas
                .global_persona_id
                .clone()
                .unwrap_or_else(|| "sajiao".to_string()),
            candidates,
        });
    }

    pub fn apply_json_str(
        raw_json: &str,
        core: &mut CoreState,
        shell: &mut UiShellProjection,
    ) -> Result<(), String> {
        let val: Value =
            serde_json::from_str(raw_json).map_err(|e| format!("invalid state.json: {e}"))?;
        let Some(obj) = val.as_object() else {
            return Err("state.json root must be a JSON object".to_string());
        };

        if let Ok(domain_settings) = serde_json::from_value::<DomainSettings>(val.clone()) {
            if obj.contains_key("platformDefaults") || obj.contains_key("platformVoicesUnified") {
                core.settings = domain_settings.sanitized();
            }
        }

        if let Some(paused) = obj.get("paused").and_then(Value::as_bool) {
            core.ephemeral.is_paused = paused;
        }
        if let Some(auto) = obj
            .get("automatic")
            .or_else(|| obj.get("automaticSpeech"))
            .and_then(Value::as_bool)
        {
            shell.settings_state.general.automatic_speech = auto;
        }
        if let Some(capsule) = obj.get("showTopCapsule").and_then(Value::as_bool) {
            shell.settings_state.general.show_top_capsule = capsule;
        }
        if let Some(menu_bar) = obj.get("showMenuBar").and_then(Value::as_bool) {
            shell.settings_state.general.hide_menu_bar = !menu_bar;
        }
        if let Some(hide_mb) = obj.get("hideMenuBar").and_then(Value::as_bool) {
            shell.settings_state.general.hide_menu_bar = hide_mb;
        }
        if let Some(login) = obj.get("launchAtLogin").and_then(Value::as_bool) {
            shell.settings_state.general.launch_at_login = login;
        }
        if let Some(start) = obj.get("announcesTurnStart").and_then(Value::as_bool) {
            shell.settings_state.general.announces_turn_start = start;
        }
        if let Some(finish) = obj.get("announcesTurnFinish").and_then(Value::as_bool) {
            shell.settings_state.general.announces_turn_finish = finish;
        }
        if let Some(intro) = obj.get("introducesSessions").and_then(Value::as_bool) {
            shell.settings_state.general.introduces_sessions = intro;
        }

        if let Some(sp) = obj.get("sourcePreferences").and_then(Value::as_object) {
            if let Some(enabled_arr) = sp.get("hookEnabledSources").and_then(Value::as_array) {
                for item in enabled_arr.iter().filter_map(Value::as_str) {
                    set_platform_enabled(item, true, &mut core.settings.preferences);
                }
            }
            if let Some(disabled_arr) = sp.get("hookDisabledSources").and_then(Value::as_array) {
                for item in disabled_arr.iter().filter_map(Value::as_str) {
                    set_platform_enabled(item, false, &mut core.settings.preferences);
                }
            }
            if let Some(defaults_map) = sp.get("defaults").and_then(Value::as_object) {
                for (platform_raw, entry) in defaults_map {
                    let norm_plat = normalize_source_id(platform_raw);
                    if let Some(voice_obj) = entry
                        .as_object()
                        .and_then(|e| e.get("voice"))
                        .and_then(Value::as_object)
                    {
                        let provider_str = voice_obj.get("provider").and_then(Value::as_str);
                        let voice_id_str = voice_obj
                            .get("voiceID")
                            .or_else(|| voice_obj.get("voiceId"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if !voice_id_str.trim().is_empty() {
                            let token =
                                Self::format_provider_voice_token(provider_str, voice_id_str);
                            core.settings
                                .platform_defaults
                                .insert(norm_plat.clone(), token);
                        }
                    } else if let Some(voice_str) = entry.as_str() {
                        if !voice_str.trim().is_empty() {
                            core.settings
                                .platform_defaults
                                .insert(norm_plat.clone(), voice_str.trim().to_string());
                        }
                    }
                }
            }
        }

        if let Some(agents_arr) = obj.get("agents").and_then(Value::as_array) {
            for agent_val in agents_arr {
                let Some(aobj) = agent_val.as_object() else {
                    continue;
                };
                let identity = if let Some(id_obj) = aobj.get("id").and_then(Value::as_object) {
                    let src = id_obj.get("source").and_then(Value::as_str).unwrap_or("");
                    let sid = id_obj
                        .get("sessionID")
                        .or_else(|| id_obj.get("sessionId"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if src.is_empty() || sid.is_empty() {
                        None
                    } else {
                        Some(SpeakerIdentity {
                            source: normalize_source_id(src),
                            session_id: sid.to_string(),
                        })
                    }
                } else {
                    let src = aobj.get("source").and_then(Value::as_str).unwrap_or("");
                    let sid = aobj
                        .get("sessionID")
                        .or_else(|| aobj.get("sessionId"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if src.is_empty() || sid.is_empty() {
                        None
                    } else {
                        Some(SpeakerIdentity {
                            source: normalize_source_id(src),
                            session_id: sid.to_string(),
                        })
                    }
                };
                let Some(spk) = identity else {
                    continue;
                };

                let mut profile = SpeakerProfile::new(spk.clone());
                if let Some(overrides) = aobj.get("overridesDefaults").and_then(Value::as_bool) {
                    profile.overrides_defaults = overrides;
                }
                if let Some(custom_v) = aobj.get("customVoice").and_then(Value::as_str) {
                    if !custom_v.trim().is_empty() {
                        profile.custom_voice = Some(custom_v.trim().to_string());
                        profile.overrides_defaults = true;
                    }
                } else if let Some(vobj) = aobj.get("voice").and_then(Value::as_object) {
                    let p_str = vobj.get("provider").and_then(Value::as_str);
                    let vid = vobj
                        .get("voiceID")
                        .or_else(|| vobj.get("voiceId"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !vid.trim().is_empty() && profile.overrides_defaults {
                        profile.custom_voice = Some(Self::format_provider_voice_token(p_str, vid));
                    }
                }

                if aobj.get("isPinned").and_then(Value::as_bool) == Some(true) {
                    core.settings.pinned_speakers.insert(spk.clone());
                }
                if aobj.get("isMuted").and_then(Value::as_bool) == Some(true) {
                    let display_name = aobj
                        .get("displayName")
                        .or_else(|| aobj.get("title"))
                        .and_then(Value::as_str)
                        .unwrap_or(&spk.session_id)
                        .to_string();
                    if !shell
                        .settings_state
                        .general
                        .muted_projects
                        .iter()
                        .any(|m| m.identity == spk)
                    {
                        shell
                            .settings_state
                            .general
                            .muted_projects
                            .push(MutedSpeakerEntry {
                                identity: spk.clone(),
                                display_name,
                            });
                    }
                }

                core.settings.speakers.insert(spk, profile);
            }
        }

        if let Some(verified) = obj.get("verifiedConnections") {
            let mut mark_connected = |slug: &str| {
                if let Some(p) = Self::parse_provider_slug(slug) {
                    shell.settings_state.voices.provider_states.insert(
                        p,
                        ProviderConnectionState::Verified {
                            env_managed: false,
                        },
                    );
                }
            };
            if let Some(arr) = verified.as_array() {
                for item in arr.iter().filter_map(Value::as_str) {
                    mark_connected(item);
                }
            } else if let Some(map) = verified.as_object() {
                for (k, v) in map {
                    if v.as_bool().unwrap_or(true) || v.is_object() || v.is_string() {
                        mark_connected(k);
                    }
                }
            }
        }

        Self::ensure_lineup_populated(core, shell, obj.get("agents").and_then(Value::as_array));

        Ok(())
    }

    pub fn load_from_path_if_exists(
        path: &Path,
        core: &mut CoreState,
        shell: &mut UiShellProjection,
    ) -> Result<bool, String> {
        if !path.is_file() {
            return Ok(false);
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::apply_json_str(&raw, core, shell)?;
        Ok(true)
    }

    pub fn save_domain_settings_atomically(
        path: &Path,
        settings: &DomainSettings,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
            }
        }
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
        let mut f = File::create(&tmp)
            .map_err(|e| format!("failed to create {}: {e}", tmp.display()))?;
        f.write_all(&bytes)
            .map_err(|e| format!("failed to write {}: {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("failed to sync {}: {e}", tmp.display()))?;
        fs::rename(&tmp, path)
            .map_err(|e| format!("failed to rename {} -> {}: {e}", tmp.display(), path.display()))
    }
}

#[derive(Debug, Clone)]
pub enum RuntimeCommand {
    SaveProviderSecret {
        provider: VoiceProvider,
        secret: String,
    },
    DeleteProviderSecret {
        provider: VoiceProvider,
    },
    RefreshCredentials,
    SynthesizeAndPlay {
        report_id: String,
        speaker: SpeakerIdentity,
        provider: Option<VoiceProvider>,
        voice_id: String,
        text: String,
        rate: f32,
        volume: f32,
        generation: GenerationId,
    },
    AuditionVoice {
        speaker: SpeakerIdentity,
        provider: Option<VoiceProvider>,
        voice_id: String,
        text: String,
    },
    StopPlayback,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    HookIngest(Vec<IngestEvent>),
    CredentialStatusUpdated {
        provider: VoiceProvider,
        connected: bool,
        error: Option<String>,
    },
    PlaybackTransition(PlaybackTransition),
}

pub struct AsyncResidentRuntimeConfig {
    pub is_isolated: bool,
    pub hook_port: Option<u16>,
    pub hook_token_file: Option<PathBuf>,
    pub data_directory: Option<PathBuf>,
    pub preview_mode: bool,
    pub source_preferences: sonori_contract::SourcePreferences,
}

pub struct AsyncResidentRuntime {
    shutdown: Arc<AtomicBool>,
    cred_tx: mpsc::Sender<RuntimeCommand>,
    audio_tx: mpsc::Sender<RuntimeCommand>,
    event_rx: mpsc::Receiver<RuntimeEvent>,
    bound_hook_port: Option<u16>,
    is_isolated: bool,
    data_directory: Option<PathBuf>,
    workers: Vec<JoinHandle<()>>,
}

impl AsyncResidentRuntime {
    pub fn start(config: AsyncResidentRuntimeConfig) -> Self {
        let shutdown = Arc::new(AtomicBool::new(false));
        let (event_tx, event_rx) = mpsc::channel::<RuntimeEvent>();
        let (cred_tx, cred_rx) = mpsc::channel::<RuntimeCommand>();
        let (audio_tx, audio_rx) = mpsc::channel::<RuntimeCommand>();
        let key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>> =
            Arc::new(Mutex::new(BTreeMap::new()));

        let mut workers = Vec::new();
        let mut bound_hook_port = None;

        let target_port = config
            .hook_port
            .or_else(|| if !config.is_isolated { Some(9876) } else { None });
        if let Some(port) = target_port {
            if let Ok(listener) = HookEndpoint::bind_loopback(port) {
                bound_hook_port = listener.local_addr().ok().map(|a| a.port());
                let _ = listener.set_nonblocking(true);
                let hook_shutdown = Arc::clone(&shutdown);
                let hook_event_tx = event_tx.clone();
                let token_path = config
                    .hook_token_file
                    .clone()
                    .or_else(|| config.data_directory.as_ref().map(|d| d.join("hook-token")))
                    .or_else(|| {
                        if !config.is_isolated {
                            std::env::var_os("HOME").map(|h| {
                                PathBuf::from(h)
                                    .join("Library")
                                    .join("Application Support")
                                    .join("Sonori")
                                    .join("hook-token")
                            })
                        } else {
                            None
                        }
                    });
                let preview_mode = config.preview_mode;
                let prefs = config.source_preferences.clone();
                if let Ok(handle) = thread::Builder::new()
                    .name("sonori-hook-worker".to_string())
                    .spawn(move || {
                        let mut tokens = Vec::new();
                        if let Some(tp) = &token_path {
                            if let Ok(raw) = fs::read_to_string(tp) {
                                let trimmed = raw.trim();
                                if !trimmed.is_empty() {
                                    tokens.push(trimmed.to_string());
                                }
                            }
                        }
                        if tokens.is_empty() {
                            tokens.push("sonori-local-token".to_string());
                        }
                        let endpoint = HookEndpoint {
                            tokens,
                            preview_mode,
                            ..Default::default()
                        };
                        let mut known_ids = BTreeSet::new();

                        while !hook_shutdown.load(Ordering::SeqCst) {
                            match listener.accept() {
                                Ok((mut stream, _)) => {
                                    let _ = stream.set_nonblocking(false);
                                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                                    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                                    let now_secs = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .unwrap_or_default()
                                        .as_secs() as i64;
                                    if let Ok((_, events)) = endpoint.handle_stream(
                                        &mut stream,
                                        &prefs,
                                        &mut known_ids,
                                        now_secs,
                                    ) {
                                        if !events.is_empty() {
                                            let _ =
                                                hook_event_tx.send(RuntimeEvent::HookIngest(events));
                                        }
                                    }
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    thread::sleep(Duration::from_millis(25));
                                }
                                Err(_) => {
                                    thread::sleep(Duration::from_millis(25));
                                }
                            }
                        }
                    })
                {
                    workers.push(handle);
                }
            }
        }

        let cred_shutdown = Arc::clone(&shutdown);
        let cred_event_tx = event_tx.clone();
        let cred_cache = Arc::clone(&key_cache);
        let is_isolated = config.is_isolated;
        if let Ok(handle) = thread::Builder::new()
            .name("sonori-credential-worker".to_string())
            .spawn(move || {
                let vault = if is_isolated {
                    CredentialVault::with_memory_backend(
                        InMemoryKeychainBackend::new(),
                        Duration::from_millis(250),
                    )
                } else {
                    CredentialVault::new_for_current_process()
                };

                let refresh_all = |vault: &CredentialVault,
                                   cache: &Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
                                   tx: &mpsc::Sender<RuntimeEvent>| {
                    for p in ALL_VOICE_PROVIDERS {
                        if !p.requires_api_key() {
                            continue;
                        }
                        if let CredentialReadStatus::Loaded(secret) =
                            vault.read(&CredentialSlot::Voice(p))
                        {
                            if !secret.trim().is_empty() {
                                cache.lock().unwrap().insert(p, secret);
                                let _ = tx.send(RuntimeEvent::CredentialStatusUpdated {
                                    provider: p,
                                    connected: true,
                                    error: None,
                                });
                            }
                        }
                    }
                };

                if !is_isolated {
                    refresh_all(&vault, &cred_cache, &cred_event_tx);
                }

                while !cred_shutdown.load(Ordering::SeqCst) {
                    match cred_rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(RuntimeCommand::SaveProviderSecret { provider, secret }) => {
                            match vault.save_voice_key(provider, &secret) {
                                Ok(()) => {
                                    cred_cache.lock().unwrap().insert(provider, secret);
                                    let _ = cred_event_tx.send(
                                        RuntimeEvent::CredentialStatusUpdated {
                                            provider,
                                            connected: true,
                                            error: None,
                                        },
                                    );
                                }
                                Err(err) => {
                                    let _ = cred_event_tx.send(
                                        RuntimeEvent::CredentialStatusUpdated {
                                            provider,
                                            connected: false,
                                            error: Some(format!("{err:?}")),
                                        },
                                    );
                                }
                            }
                        }
                        Ok(RuntimeCommand::DeleteProviderSecret { provider }) => {
                            let _ = vault.delete_voice_key(provider);
                            cred_cache.lock().unwrap().remove(&provider);
                            let _ = cred_event_tx.send(RuntimeEvent::CredentialStatusUpdated {
                                provider,
                                connected: false,
                                error: None,
                            });
                        }
                        Ok(RuntimeCommand::RefreshCredentials) => {
                            refresh_all(&vault, &cred_cache, &cred_event_tx);
                        }
                        Ok(RuntimeCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break;
                        }
                        _ => {}
                    }
                }
            })
        {
            workers.push(handle);
        }

        let audio_shutdown = Arc::clone(&shutdown);
        let audio_event_tx = event_tx;
        let audio_cache = Arc::clone(&key_cache);
        let audio_isolated = config.is_isolated;
        if let Ok(handle) = thread::Builder::new()
            .name("sonori-audio-worker".to_string())
            .spawn(move || {
                let mut pcm_queue = ContinuousPcmQueue::new(GenerationId(0));
                let mut av_engine = AvSpeechEngine::new();

                while !audio_shutdown.load(Ordering::SeqCst) {
                    match audio_rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(RuntimeCommand::SynthesizeAndPlay {
                            report_id,
                            speaker: _,
                            provider,
                            voice_id,
                            text,
                            rate,
                            volume,
                            generation,
                        }) => {
                            pcm_queue.advance_generation(generation);
                            let _ = audio_event_tx.send(RuntimeEvent::PlaybackTransition(
                                PlaybackTransition::Started {
                                    report_id: report_id.clone(),
                                    generation,
                                },
                            ));

                            let api_key = provider
                                .and_then(|p| audio_cache.lock().unwrap().get(&p).cloned());
                            let synth_res = Self::execute_synthesis_job(
                                &mut pcm_queue,
                                &mut av_engine,
                                provider,
                                &voice_id,
                                &text,
                                rate,
                                volume,
                                generation,
                                api_key.as_deref(),
                                audio_isolated,
                            );

                            match synth_res {
                                Ok(()) => {
                                    let _ = audio_event_tx.send(RuntimeEvent::PlaybackTransition(
                                        PlaybackTransition::Finished {
                                            report_id,
                                            generation,
                                        },
                                    ));
                                }
                                Err(reason) => {
                                    let _ = audio_event_tx.send(RuntimeEvent::PlaybackTransition(
                                        PlaybackTransition::Failed {
                                            report_id,
                                            generation,
                                            reason_code: reason,
                                        },
                                    ));
                                }
                            }
                        }
                        Ok(RuntimeCommand::AuditionVoice {
                            speaker: _,
                            provider,
                            voice_id,
                            text,
                        }) => {
                            let gen = GenerationId(pcm_queue.current_generation.0.saturating_add(1));
                            pcm_queue.advance_generation(gen);
                            let api_key = provider
                                .and_then(|p| audio_cache.lock().unwrap().get(&p).cloned());
                            let _ = Self::execute_synthesis_job(
                                &mut pcm_queue,
                                &mut av_engine,
                                provider,
                                &voice_id,
                                &text,
                                1.0,
                                1.0,
                                gen,
                                api_key.as_deref(),
                                audio_isolated,
                            );
                        }
                        Ok(RuntimeCommand::StopPlayback) => {
                            let next_gen =
                                GenerationId(pcm_queue.current_generation.0.saturating_add(1));
                            pcm_queue.advance_generation(next_gen);
                            av_engine.stop_immediately();
                        }
                        Ok(RuntimeCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break;
                        }
                        _ => {}
                    }
                }
            })
        {
            workers.push(handle);
        }

        Self {
            shutdown,
            cred_tx,
            audio_tx,
            event_rx,
            bound_hook_port,
            is_isolated: config.is_isolated,
            data_directory: config.data_directory,
            workers,
        }
    }

    pub fn is_isolated(&self) -> bool {
        self.is_isolated
    }

    pub fn data_directory(&self) -> Option<&Path> {
        self.data_directory.as_deref()
    }

    fn execute_synthesis_job(
        pcm_queue: &mut ContinuousPcmQueue,
        av_engine: &mut AvSpeechEngine,
        provider: Option<VoiceProvider>,
        voice_id: &str,
        text: &str,
        rate: f32,
        volume: f32,
        generation: GenerationId,
        api_key: Option<&str>,
        is_isolated: bool,
    ) -> Result<(), String> {
        if let Some(prov) = provider {
            if !is_isolated && prov.requires_api_key() {
                if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
                    let cfg = ProviderSynthesisConfig {
                        provider: prov,
                        voice_id: voice_id.to_string(),
                        text: text.chars().take(180).collect(),
                        api_key: Some(key.to_string()),
                        target_language: "zh-CN".to_string(),
                        catalog_voice_language: Some("zh-CN".to_string()),
                        model: None,
                        instructions: None,
                        speed: rate.clamp(0.5, 2.0),
                        pitch_steps: 0,
                        volume_percent: (volume.clamp(0.0, 2.0) * 100.0).round() as u8,
                        qwen_endpoint: None,
                        request_id: Some(format!("gen-{}", generation.0)),
                        edge_now_unix_secs: None,
                        edge_clock_skew_secs: None,
                    };
                    if let Ok(spec) = build_provider_request(&cfg) {
                        if spec.transport_protocol == "https" {
                            let headers_vec: Vec<(String, String)> = spec
                                .headers
                                .iter()
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect();
                            let body_bytes = spec
                                .body_json
                                .as_ref()
                                .and_then(|j| serde_json::to_vec(j).ok())
                                .unwrap_or_default();
                            if let Ok((status, resp_headers, raw_body)) = MacosHttpClient::execute(
                                &spec.url,
                                &spec.method,
                                &headers_vec,
                                &body_bytes,
                                15.0,
                            ) {
                                let wire_resp = ProviderWireResponse {
                                    http_status: status,
                                    date_header: resp_headers.get("date").cloned(),
                                    body_text: String::from_utf8(raw_body.clone()).ok(),
                                    body_base64: Some(base64_encode(&raw_body)),
                                    ws_text_events: Vec::new(),
                                    ws_binary_frames_base64: Vec::new(),
                                };
                                if let Ok(audio_bytes) = parse_provider_response(prov, &wire_resp) {
                                    if let Ok(samples) =
                                        decode_audio_to_pcm24k_mono(prov, &audio_bytes)
                                    {
                                        let _ = pcm_queue.append_pcm_chunk(generation, &samples);
                                    }
                                    let playable = if audio_bytes.starts_with(b"RIFF")
                                        || audio_bytes.starts_with(b"ID3")
                                        || audio_bytes.starts_with(&[0xFF, 0xFB])
                                        || audio_bytes.starts_with(&[0xFF, 0xF3])
                                        || audio_bytes.starts_with(&[0xFF, 0xF2])
                                    {
                                        audio_bytes
                                    } else if let Ok(samples) =
                                        decode_audio_to_pcm24k_mono(prov, &audio_bytes)
                                    {
                                        wrap_pcm16_as_wav(&samples, 24_000)
                                    } else {
                                        audio_bytes
                                    };
                                    let _ = MacosAudioPlayer::play_audio_bytes(
                                        &playable,
                                        volume,
                                        Duration::from_secs(20),
                                    );
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }

        let vol_pct = (volume.clamp(0.0, 2.0) * 100.0).round() as u8;
        let sys_params = SystemVoiceParams::build(text, voice_id, rate, 0, vol_pct)?;
        let samples = av_engine.speak(&sys_params, generation)?;
        let _ = pcm_queue.append_pcm_chunk(generation, &samples);
        if !is_isolated {
            let _ = av_engine.speak_live(&sys_params);
        }
        Ok(())
    }

    pub fn bound_hook_port(&self) -> Option<u16> {
        self.bound_hook_port
    }

    pub fn dispatch(&self, cmd: RuntimeCommand) {
        match &cmd {
            RuntimeCommand::SaveProviderSecret { .. }
            | RuntimeCommand::DeleteProviderSecret { .. }
            | RuntimeCommand::RefreshCredentials => {
                let _ = self.cred_tx.send(cmd);
            }
            RuntimeCommand::SynthesizeAndPlay { .. }
            | RuntimeCommand::AuditionVoice { .. }
            | RuntimeCommand::StopPlayback => {
                let _ = self.audio_tx.send(cmd);
            }
            RuntimeCommand::Shutdown => {
                self.shutdown.store(true, Ordering::SeqCst);
                let _ = self.cred_tx.send(RuntimeCommand::Shutdown);
                let _ = self.audio_tx.send(RuntimeCommand::Shutdown);
            }
        }
    }

    pub fn drain_events(&self) -> Vec<RuntimeEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = self.cred_tx.send(RuntimeCommand::Shutdown);
        let _ = self.audio_tx.send(RuntimeCommand::Shutdown);
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }

    pub fn verify_non_blocking_probe() -> bool {
        let mut rt = Self::start(AsyncResidentRuntimeConfig {
            is_isolated: true,
            hook_port: None,
            hook_token_file: None,
            data_directory: None,
            preview_mode: true,
            source_preferences: sonori_contract::SourcePreferences::default(),
        });
        rt.dispatch(RuntimeCommand::SaveProviderSecret {
            provider: VoiceProvider::Openai,
            secret: "sk-smoke-probe".to_string(),
        });
        rt.dispatch(RuntimeCommand::SynthesizeAndPlay {
            report_id: "probe-r1".to_string(),
            speaker: SpeakerIdentity::platform_speaker("codex"),
            provider: None,
            voice_id: "zh-CN-XiaoxiaoNeural".to_string(),
            text: "异步运行时自检通过。".to_string(),
            rate: 1.0,
            volume: 1.0,
            generation: GenerationId(1),
        });
        let start = Instant::now();
        let mut saw_cred = false;
        let mut saw_finished = false;
        while start.elapsed() < Duration::from_millis(500) && (!saw_cred || !saw_finished) {
            for ev in rt.drain_events() {
                match ev {
                    RuntimeEvent::CredentialStatusUpdated {
                        provider: VoiceProvider::Openai,
                        connected: true,
                        ..
                    } => {
                        saw_cred = true;
                    }
                    RuntimeEvent::PlaybackTransition(PlaybackTransition::Finished {
                        report_id,
                        ..
                    }) if report_id == "probe-r1" => {
                        saw_finished = true;
                    }
                    _ => {}
                }
            }
            if !saw_cred || !saw_finished {
                thread::sleep(Duration::from_millis(5));
            }
        }
        rt.shutdown();
        saw_cred && saw_finished
    }
}

impl Drop for AsyncResidentRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmokeReport {
    #[serde(rename = "processID")]
    pub process_id: u32,
    #[serde(rename = "verificationDomain")]
    pub verification_domain: String,
    pub checks: BTreeMap<String, String>,
    #[serde(rename = "skipReasons")]
    pub skip_reasons: BTreeMap<String, String>,
    pub observations: BTreeMap<String, serde_json::Value>,
}

pub struct SmokeRunner;

impl SmokeRunner {
    pub fn execute(pid: u32, verification_domain: &str) -> SmokeReport {
        let mut machine = HostShellMachine::default();
        let mut ui = UiShellProjection::default();
        let state = CoreState::default();
        let snap = state.snapshot();
        let probe = MacosRuntimeProbe::verify_appkit_runtime();
        let runtime_ok = probe.is_healthy();

        let mut checks = BTreeMap::new();
        let mut record = |name: &str, passed: bool| {
            checks.insert(
                name.to_string(),
                if passed && runtime_ok {
                    "passed"
                } else {
                    "failed"
                }
                .to_string(),
            );
        };

        record(
            "launchAccessory",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );
        record("launchNoShellWindows", machine.visible_windows.is_empty());
        record("menuBarRegistered", machine.status_item_registered);

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        record(
            "bothWindowsOpen",
            machine.visible_windows.contains(&ShellWindowId::Lineup)
                && machine.visible_windows.contains(&ShellWindowId::Settings),
        );
        record(
            "windowsRegular",
            machine.activation_policy() == ActivationPolicy::Regular,
        );

        let active_key_before_capsule = machine.key_window;
        record(
            "capsuleObservedActiveShellKey",
            active_key_before_capsule == Some(ShellWindowId::Settings),
        );
        machine.step(HostTransition::ShowCapsule {
            speaker_title: "Stub".to_string(),
            text: "检查已聚焦窗口".to_string(),
        });
        record(
            "capsulePreservesActiveShellKey",
            machine.key_window == active_key_before_capsule,
        );
        machine.step(HostTransition::HideCapsule);

        let menu_items = ui.project_main_menu(machine.is_paused);
        let has_cmd = |title: &str, key: &str, cmd: bool, shift: bool| {
            menu_items.iter().any(|item| {
                item.title == title
                    && item.key_equivalent == key
                    && item.command_modifier == cmd
                    && item.shift_modifier == shift
                    && item.enabled
            })
        };
        let has_global_escape = menu_items.iter().any(|item| {
            item.title == "关闭声音侧栏"
                && item.key_equivalent == "\u{1b}"
                && !item.command_modifier
                && !item.shift_modifier
        });
        record("searchCommandF", has_cmd("搜索", "f", true, false));
        record("noGlobalDrawerEscapeCommand", !has_global_escape);
        record("lineupCommandL", has_cmd("阵容…", "l", true, false));
        record("settingsCommandComma", has_cmd("设置…", ",", true, false));
        record(
            "playbackPauseShortcut",
            has_cmd(
                if machine.is_paused { "继续" } else { "暂停" },
                " ",
                true,
                true,
            ),
        );
        record(
            "playbackSkipShortcut",
            has_cmd("跳过", "\u{f703}", true, true),
        );
        record("playbackQuietShortcut", has_cmd("勿扰", "d", true, true));

        let paused_before = machine.is_paused;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackTogglePause,
        });
        let paused_changed = machine.is_paused != paused_before;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackTogglePause,
        });
        record(
            "pauseShortcutChangesState",
            paused_changed && machine.is_paused == paused_before,
        );

        let quiet_before = machine.manual_dnd;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackQuiet,
        });
        let quiet_changed = machine.manual_dnd != quiet_before;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackQuiet,
        });
        record(
            "quietShortcutChangesState",
            quiet_changed && machine.manual_dnd == quiet_before,
        );

        let skips_before = machine.skip_count;
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::PlaybackSkip,
        });
        record("skipShortcutHandled", machine.skip_count > skips_before);

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::Search,
        });
        record("searchShortcutFocusesText", machine.is_search_focused);

        let lineup_chrome = ui.project_lineup_window(&snap);
        let settings_chrome = ui.project_settings_window(&snap);
        record(
            "shellToolbarsUnified",
            lineup_chrome.unified_toolbar && settings_chrome.unified_toolbar,
        );
        record("settingsZoomDisabled", settings_chrome.zoom_disabled);

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::Voices,
        });
        ui.active_settings_panel = machine.active_settings_panel;
        record(
            "settingsPanelTitle",
            machine.settings_window_title() == SettingsPanelId::Voices.title(),
        );

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::Sources,
        });
        ui.active_settings_panel = machine.active_settings_panel;
        record(
            "sourceSettingsPanelTitle",
            machine.settings_window_title() == SettingsPanelId::Sources.title(),
        );

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::Voices,
        });
        ui.active_settings_panel = machine.active_settings_panel;
        let voices_chrome = ui.project_settings_window(&snap);
        let voices_ids = voices_chrome.ax_root.collect_identifiers();
        record(
            "summaryPanelTitle",
            voices_chrome.title == SettingsPanelId::Voices.title(),
        );
        record(
            "summaryConnectionControl",
            voices_ids.contains(AxIdentifier::SUMMARY_CONNECT),
        );

        let lineup_ids = lineup_chrome.ax_root.collect_identifiers();
        record(
            "lineupNewGroupToolbar",
            lineup_ids.contains(AxIdentifier::LINEUP_NEW_GROUP),
        );

        let panel_ids = ui.project_menu_bar_panel(&snap).collect_identifiers();
        let required_panel: BTreeSet<String> = [
            AxIdentifier::PANEL_PAUSE,
            AxIdentifier::PANEL_SKIP,
            AxIdentifier::PANEL_QUIET,
            AxIdentifier::PANEL_QUIT,
        ]
        .into_iter()
        .map(String::from)
        .collect();
        record(
            "menuPanelPlaybackControls",
            required_panel.is_subset(&panel_ids),
        );

        machine.step(HostTransition::CloseAllWindows);
        record(
            "closeAllAccessory",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );
        record("closeAllMenuBarRetained", machine.status_item_registered);

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        machine.step(HostTransition::CloseWindow {
            window: ShellWindowId::Lineup,
        });
        record(
            "reopenOneClosedKeepsDock",
            machine.activation_policy() == ActivationPolicy::Regular
                && machine.visible_windows.contains(&ShellWindowId::Settings),
        );

        machine.step(HostTransition::CloseWindow {
            window: ShellWindowId::Settings,
        });
        record(
            "reopenAllClosedHidesDock",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );
        record("reopenMenuBarRetained", machine.status_item_registered);

        machine.step(HostTransition::ApplicationReopen {
            has_visible_windows: false,
        });
        record(
            "applicationReopenShowsLineup",
            machine.visible_windows.contains(&ShellWindowId::Lineup),
        );

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        record(
            "settingsPanelRemembered",
            machine.settings_window_title() == SettingsPanelId::Voices.title(),
        );

        machine.step(HostTransition::SetShowMenuBar { show: false });
        machine.step(HostTransition::CloseAllWindows);
        record(
            "hiddenMenuBarKeepsDock",
            machine.activation_policy() == ActivationPolicy::Regular,
        );

        machine.step(HostTransition::SetShowMenuBar { show: true });
        record(
            "restoredMenuBarHidesDock",
            machine.activation_policy() == ActivationPolicy::Accessory,
        );

        machine.step(HostTransition::SelectSettingsPanel {
            panel: SettingsPanelId::General,
        });
        let key_before = machine.key_window;
        let frontmost_before = machine.frontmost_pid;
        machine.step(HostTransition::ShowCapsule {
            speaker_title: "Stub".to_string(),
            text: "隔离回报".to_string(),
        });
        record("capsulePreservesKeyWindow", machine.key_window == key_before);
        record(
            "capsulePreservesForeground",
            machine.frontmost_pid == frontmost_before,
        );
        record(
            "capsuleCannotBecomeKey",
            !machine.capsule.can_become_key() && !machine.capsule.can_become_main(),
        );

        machine.step(HostTransition::SetManualDoNotDisturb { enabled: true });
        record("doNotDisturbHidesCapsule", !machine.capsule.is_visible);
        machine.step(HostTransition::SetManualDoNotDisturb { enabled: false });

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        let first_lineup_id = machine.window_instance_id(ShellWindowId::Lineup);
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        record(
            "previewReusesLineupWindow",
            first_lineup_id.is_some()
                && machine.window_instance_id(ShellWindowId::Lineup) == first_lineup_id
                && machine.visible_windows.contains(&ShellWindowId::Lineup),
        );

        let mut observations = BTreeMap::new();
        observations.insert(
            "sourceSettingsTitle".to_string(),
            serde_json::Value::String(SettingsPanelId::Sources.title().to_string()),
        );
        observations.insert(
            "appkitRuntimeHealthy".to_string(),
            serde_json::Value::Bool(runtime_ok),
        );

        ui.active_settings_panel = SettingsPanelId::General;
        let general_ids = ui.project_settings_window(&snap).ax_root.collect_identifiers();
        ui.active_settings_panel = SettingsPanelId::Personas;
        let personas_ids = ui.project_settings_window(&snap).ax_root.collect_identifiers();
        let mut detail = PlatformDetailState::new("codex");
        let detail_spk = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/fixture/sonori".to_string(),
        };
        detail.speakers.push(PlatformSpeakerRowSpec {
            identity: detail_spk.clone(),
            display_name: "sonori".to_string(),
            voice_display_name: "晓晓".to_string(),
            voice_source: VoiceSource::Speaker(SpeakerIdentity::platform_speaker("codex")),
            followed_speaker_display_name: Some("Codex".to_string()),
            overridden_fields: BTreeSet::new(),
            is_muted: false,
            is_manual: false,
            is_speaking: false,
            is_paused: false,
        });
        ui.step_settings(SettingsInteraction::OpenPlatformDetail(detail));
        ui.step_settings(SettingsInteraction::OpenPlatformSpeakerSheet(detail_spk));
        let detail_ids = ui.project_settings_window(&snap).ax_root.collect_identifiers();

        ui.onboarding_wizard.banner_mode = OnboardingBannerMode::UiSmokeTest;
        let onboarding_s1_ids = ui.project_onboarding_window().ax_root.collect_identifiers();
        ui.step_onboarding(OnboardingInteraction::AdvanceFromSources);
        let onboarding_s2_ids = ui.project_onboarding_window().ax_root.collect_identifiers();

        let all_four_panels_ok = general_ids.contains(AxIdentifier::LOGIN_ITEM_TOGGLE)
            && voices_ids.contains(AxIdentifier::SUMMARY_CONNECT)
            && personas_ids.contains(AxIdentifier::PERSONA_SETTINGS)
            && detail_ids.contains(AxIdentifier::PLATFORMS_BACK);
        let shared_drawer_ok = detail_ids.contains("lineupVoiceDrawer")
            && detail_ids.contains(AxIdentifier::COMBO_VOICE);
        let onboarding_ok = onboarding_s1_ids.contains(AxIdentifier::ONBOARDING_CAUTION_BANNER)
            && onboarding_s1_ids.contains(AxIdentifier::ONBOARDING_NEXT_VOICE)
            && onboarding_s2_ids.contains(AxIdentifier::ONBOARDING_PREVIEW_VOICE);

        let mut settings_state = SettingsViewState::default();
        let mut six_tabs_ok = SettingsTab::ALL.len() == 6;
        for tab in SettingsTab::ALL {
            let _ = ui.apply_settings_view_action(
                &mut settings_state,
                SettingsViewAction::SelectTab(tab),
            );
            let projected = SettingsViewSnapshot::project_from_shell(
                &ui,
                &snap,
                settings_state.active_tab,
                settings_state.status_filter,
                settings_state.secret_modal.clone(),
            );
            six_tabs_ok = six_tabs_ok && projected.active_tab == tab;
        }
        let _ = ui.apply_settings_view_action(
            &mut settings_state,
            SettingsViewAction::OpenPlatformDefaultVoiceDrawer("codex".to_string()),
        );
        let plat_snap = SettingsViewSnapshot::project_from_shell(
            &ui,
            &snap,
            settings_state.active_tab,
            StatusFilterPill::All,
            None,
        );
        six_tabs_ok = six_tabs_ok
            && plat_snap.shared_voice_drawer.is_some()
            && plat_snap.status_overview.memory_24h_metrics.len() == 3;

        let ob_snap = OnboardingViewSnapshot::project_from_shell(&ui, false);
        let onboarding_view_ok = ob_snap.step_index == 1
            && OnboardingViewSnapshot::WINDOW_WIDTH_PT == 720.0
            && OnboardingViewSnapshot::WINDOW_HEIGHT_PT == 620.0;

        let async_runtime_ok = AsyncResidentRuntime::verify_non_blocking_probe();

        observations.insert(
            "settingsAllFourPanelsVerified".to_string(),
            serde_json::Value::Bool(all_four_panels_ok),
        );
        observations.insert(
            "platformDetailSharedDrawerVerified".to_string(),
            serde_json::Value::Bool(shared_drawer_ok),
        );
        observations.insert(
            "onboardingWizardVerified".to_string(),
            serde_json::Value::Bool(onboarding_ok),
        );
        observations.insert(
            "settingsSixTabsVerified".to_string(),
            serde_json::Value::Bool(six_tabs_ok),
        );
        observations.insert(
            "onboardingViewSnapshotVerified".to_string(),
            serde_json::Value::Bool(onboarding_view_ok),
        );
        observations.insert(
            "asyncRuntimeNonBlockingVerified".to_string(),
            serde_json::Value::Bool(async_runtime_ok),
        );

        SmokeReport {
            process_id: pid,
            verification_domain: verification_domain.to_string(),
            checks,
            skip_reasons: BTreeMap::new(),
            observations,
        }
    }

    pub fn write_report_atomically(temp_root: &Path, report: &SmokeReport) -> Result<PathBuf, String> {
        let filename = format!("sonori-m1-smoke-{}.json", report.process_id);
        let final_path = temp_root.join(&filename);
        let tmp_path = temp_root.join(format!("{filename}.tmp"));
        let bytes = serde_json::to_vec_pretty(report).map_err(|e| e.to_string())?;
        let mut f = File::create(&tmp_path)
            .map_err(|e| format!("failed to create {}: {e}", tmp_path.display()))?;
        f.write_all(&bytes)
            .map_err(|e| format!("failed to write {}: {e}", tmp_path.display()))?;
        f.sync_all()
            .map_err(|e| format!("failed to sync {}: {e}", tmp_path.display()))?;
        fs::rename(&tmp_path, &final_path).map_err(|e| {
            format!(
                "failed to rename {} -> {}: {e}",
                tmp_path.display(),
                final_path.display()
            )
        })?;
        if let Some(override_os) = std::env::var_os("SONORI_SMOKE_REPORT_PATH") {
            let override_path = PathBuf::from(override_os);
            if !override_path.as_os_str().is_empty() && override_path != final_path {
                if let Some(parent) = override_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                let override_tmp = override_path.with_extension("json.tmp");
                if let Ok(mut of) = File::create(&override_tmp) {
                    if of.write_all(&bytes).is_ok() && of.sync_all().is_ok() {
                        let _ = fs::rename(&override_tmp, &override_path);
                    }
                }
            }
        }
        Ok(final_path)
    }
}

static TERMINATE_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_termination_signal(_sig: std::ffi::c_int) {
    TERMINATE_REQUESTED.store(true, Ordering::SeqCst);
}

unsafe extern "C" {
    fn signal(
        sig: std::ffi::c_int,
        handler: extern "C" fn(std::ffi::c_int),
    ) -> usize;
    fn getppid() -> i32;
    fn pthread_main_np() -> std::ffi::c_int;
}

const SIGINT: std::ffi::c_int = 2;
const SIGTERM: std::ffi::c_int = 15;

struct LiveHostSession {
    core: CoreState,
    shell: UiShellProjection,
    machine: HostShellMachine,
    settings_view_state: SettingsViewState,
    copied_onboarding_prompt: bool,
    lineup_ctrl: LineupWindowController,
    settings_ctrl: SettingsWindowController,
    onboarding_ctrl: OnboardingWindowController,
    popup_ctrl: MenuBarPopupController,
    capsule_ctrl: CapsuleWindowController,
    tray: Option<TrayMount>,
    runtime: AsyncResidentRuntime,
    state_json_path: Option<PathBuf>,
}

impl LiveHostSession {
    pub fn default_voice_for_provider(provider: VoiceProvider) -> &'static str {
        match provider {
            VoiceProvider::EdgeTTS => "zh-CN-XiaoxiaoNeural",
            VoiceProvider::Openai => "marin",
            VoiceProvider::Minimax => "female-shaonv",
            VoiceProvider::Qwen => "Cherry",
            VoiceProvider::Doubao => "zh_female_vv_uranus_bigtts",
            VoiceProvider::Gemini => "Kore",
            VoiceProvider::Grok => "Eve",
            VoiceProvider::Mimo => "mimo_default",
            VoiceProvider::Deepseek => "zh-CN-XiaoxiaoNeural",
        }
    }

    fn resolve_speaker_voice(&self, speaker: &SpeakerIdentity) -> (Option<VoiceProvider>, String) {
        let resolution = self
            .core
            .settings
            .resolve_voice(speaker, "zh-CN-XiaoxiaoNeural");
        SwiftV5StateBootstrap::split_voice_token(&resolution.voice_id)
    }

    fn safe_hook_home_dir(&self) -> Option<PathBuf> {
        if self.runtime.is_isolated() {
            self.runtime.data_directory().map(Path::to_path_buf)
        } else {
            self.runtime
                .data_directory()
                .map(Path::to_path_buf)
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        }
    }

    fn speaker_display_name(&self, speaker: &SpeakerIdentity) -> String {
        if let Some(fixture) = &self.shell.lineup_preview {
            if let Some(cand) = fixture.candidates.iter().find(|c| &c.identity == speaker) {
                return cand.display_name.clone();
            }
        }
        if speaker.is_platform_speaker() {
            return canonical_platforms()
                .into_iter()
                .find(|p| p.id == speaker.source)
                .map(|p| p.name)
                .unwrap_or_else(|| speaker.source.clone());
        }
        speaker
            .session_id
            .strip_prefix("project:")
            .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
            .unwrap_or(&speaker.session_id)
            .to_string()
    }

    fn build_menu_now_playing_and_recent(&self) -> (Option<NowPlayingDisplay>, Vec<RecentReportItem>) {
        let snap = self.core.snapshot();
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let platforms = canonical_platforms();

        let now_playing = match &snap.playback_phase {
            PlaybackPhase::Speaking { report_id, .. } => {
                let matched_report = self
                    .core
                    .ephemeral
                    .reports
                    .iter()
                    .find(|r| &r.report_id == report_id);
                let speaker = matched_report
                    .map(|r| r.agent.clone())
                    .unwrap_or_else(|| SpeakerIdentity::platform_speaker("codex"));
                let text = matched_report
                    .map(|r| r.body_text.clone())
                    .unwrap_or_else(|| "正在播报最新回报…".to_string());
                let res = self
                    .core
                    .settings
                    .resolve_voice(&speaker, "zh-CN-XiaoxiaoNeural");
                let voice_name = SwiftV5StateBootstrap::voice_display_name_for_token(&res.voice_id);
                let persona_name = self
                    .shell
                    .settings_state
                    .personas
                    .global_persona_id
                    .as_deref()
                    .and_then(|pid| {
                        self.shell
                            .settings_state
                            .personas
                            .personas
                            .iter()
                            .find(|p| p.id == pid)
                            .map(|p| p.name.clone())
                    });
                Some(NowPlayingDisplay {
                    report_id: report_id.clone(),
                    speaker_display_name: self.speaker_display_name(&speaker),
                    speaker,
                    persona_name,
                    voice_name,
                    text,
                })
            }
            _ => None,
        };

        let recent_reports: Vec<RecentReportItem> = self
            .core
            .ephemeral
            .reports
            .iter()
            .rev()
            .take(3)
            .map(|ev| {
                let speaker_display_name = self.speaker_display_name(&ev.agent);
                let platform_display_name = platforms
                    .iter()
                    .find(|p| p.id == ev.agent.source)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| ev.agent.source.clone());
                let first_line = ev
                    .body_text
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or(&ev.body_text)
                    .trim();
                let title: String = first_line.chars().take(48).collect();
                let elapsed = (now_secs - ev.received_at_secs).max(0);
                let relative_time_label = if elapsed < 60 {
                    "刚刚".to_string()
                } else if elapsed < 3600 {
                    format!("{} 分钟前", elapsed / 60)
                } else {
                    format!("{} 小时前", elapsed / 3600)
                };
                RecentReportItem {
                    report_id: ev.report_id.clone(),
                    speaker: ev.agent.clone(),
                    speaker_display_name,
                    platform_display_name,
                    title,
                    full_text: ev.body_text.clone(),
                    relative_time_label,
                }
            })
            .collect();

        (now_playing, recent_reports)
    }

    fn sync_activation_policy(&mut self, _cx: &mut gpui_kit::App) {
        let any_regular_window_open = self.lineup_ctrl.is_open()
            || self.settings_ctrl.is_open()
            || self.onboarding_ctrl.is_open();
        let target = if any_regular_window_open {
            ActivationPolicy::Regular
        } else {
            ActivationPolicy::Accessory
        };
        let _ = AppKitHostBridge::apply_activation_policy(target);
    }

    fn build_panel_status_input(&self) -> PanelStatusInput {
        let snap = self.core.snapshot();
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        PanelStatusInput {
            reading: matches!(snap.playback_phase, PlaybackPhase::Speaking { .. }),
            phase: snap.playback_phase,
            playing_voice_label: None,
            failure_message: None,
            failure_report_id: None,
            is_paused: self.core.ephemeral.is_paused,
            pending: snap.pending_queue_count,
            quiet: if self.machine.manual_dnd {
                QuietMode::Manual
            } else {
                QuietMode::Off
            },
            quiet_until_hour: None,
            now_secs,
        }
    }

    fn apply_domain_effects(&mut self, effects: Vec<DomainEffect>, cx: &mut gpui_kit::App) {
        for effect in effects {
            match effect {
                DomainEffect::SynthesizeAndSpeak {
                    report_id,
                    speaker,
                    text,
                    generation,
                } => {
                    let (provider, voice_id) = self.resolve_speaker_voice(&speaker);
                    self.runtime.dispatch(RuntimeCommand::SynthesizeAndPlay {
                        report_id,
                        speaker: speaker.clone(),
                        provider,
                        voice_id,
                        text: text.clone(),
                        rate: 1.0,
                        volume: 1.0,
                        generation,
                    });
                    if self.shell.settings_state.general.show_top_capsule {
                        let model = CapsulePanelModel::from_state(
                            true,
                            speaker.session_id.clone(),
                            &text,
                            speaker.source.clone(),
                            None,
                            generation,
                        );
                        let _ = self.capsule_ctrl.show_for_4_seconds(
                            model,
                            self.machine.manual_dnd,
                            cx,
                        );
                    }
                }
                DomainEffect::SpeakFailureNotice {
                    report_id,
                    speaker,
                    reason,
                } => {
                    self.runtime.dispatch(RuntimeCommand::SynthesizeAndPlay {
                        report_id,
                        speaker,
                        provider: None,
                        voice_id: "Ting-Ting".to_string(),
                        text: format!("播报失败：{:?}", reason),
                        rate: 1.0,
                        volume: 1.0,
                        generation: GenerationId(self.core.ephemeral.generation),
                    });
                }
                DomainEffect::PersistSettingsOnly => {
                    if let Some(path) = &self.state_json_path {
                        let _ = SwiftV5StateBootstrap::save_domain_settings_atomically(
                            path,
                            &self.core.settings,
                        );
                    }
                }
            }
        }
    }

    fn apply_user_intents(
        &mut self,
        intents: Vec<UserIntent>,
        host_transitions: Vec<HostTransition>,
        handle: &Rc<RefCell<Self>>,
        cx: &mut gpui_kit::App,
    ) {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        for intent in intents {
            match &intent {
                UserIntent::TriggerVoiceProviderAction {
                    provider,
                    action: ProviderAction::Test | ProviderAction::Retest,
                } => {
                    self.runtime.dispatch(RuntimeCommand::AuditionVoice {
                        speaker: SpeakerIdentity::platform_speaker("codex"),
                        provider: Some(*provider),
                        voice_id: Self::default_voice_for_provider(*provider).to_string(),
                        text: "你好，这是 Sonori 服务商连接测试。".to_string(),
                    });
                }
                UserIntent::PreviewAnnouncementSample => {
                    let (speaker, token) = if self.onboarding_ctrl.is_open()
                        || self.shell.onboarding_wizard.step == OnboardingStep::Voice
                    {
                        (
                            self.shell.onboarding_wizard.effective_preview_speaker(),
                            self.shell.onboarding_wizard.selected_voice_id.clone(),
                        )
                    } else if let Some((drawer_state, _)) = &self.shell.voice_drawer {
                        (
                            drawer_state.speaker.clone(),
                            self.shell.voice_drawer_extras.selected_voice_id.clone(),
                        )
                    } else if let Some(spk) = &self.shell.lineup_extras.previewing_speaker {
                        let res = self
                            .core
                            .settings
                            .resolve_voice(spk, "zh-CN-XiaoxiaoNeural");
                        (spk.clone(), res.voice_id)
                    } else {
                        let spk = SpeakerIdentity::platform_speaker("codex");
                        let res = self
                            .core
                            .settings
                            .resolve_voice(&spk, "zh-CN-XiaoxiaoNeural");
                        (spk, res.voice_id)
                    };
                    let (provider, voice_id) = SwiftV5StateBootstrap::split_voice_token(&token);
                    self.runtime.dispatch(RuntimeCommand::AuditionVoice {
                        speaker,
                        provider,
                        voice_id,
                        text: "Codex 已完成当前任务，测试全部通过。".to_string(),
                    });
                }
                UserIntent::PreviewPersona { persona_id } => {
                    let speaker = SpeakerIdentity::platform_speaker("codex");
                    let (provider, voice_id) = self.resolve_speaker_voice(&speaker);
                    let sample_text = match persona_id.as_str() {
                        "sajiao" => "主人，人家已经乖乖把所有测试都跑完啦，快夸夸我嘛！",
                        "serious" => "报告：当前代码改动已完成并通过全部自动化检查。",
                        "coquettish" => "任务搞定啦，全部测试都顺顺利利通过啰！",
                        "sultry" => "慢慢把你的任务都处理好了，来听听结果吧。",
                        "huola" => "三下五除二给你整明白了，干脆利落，直接验收吧！",
                        _ => "已完成当前任务，测试全部通过。",
                    };
                    self.runtime.dispatch(RuntimeCommand::AuditionVoice {
                        speaker,
                        provider,
                        voice_id,
                        text: sample_text.to_string(),
                    });
                }
                UserIntent::InstallPlatformHook { platform_id } => {
                    self.shell
                        .settings_state
                        .sources
                        .platform_links
                        .insert(platform_id.clone(), PlatformLink::HookInstalled);
                    if let Some(pid) = PlatformId::from_slug(platform_id) {
                        if let Some(safe_home) = self.safe_hook_home_dir() {
                            let installer = HookInstaller::new(safe_home, None);
                            let _ = installer.install(pid, b"#!/bin/sh\nexit 0\n");
                        }
                    }
                }
                UserIntent::UninstallPlatformHook { platform_id } => {
                    self.shell
                        .settings_state
                        .sources
                        .platform_links
                        .insert(platform_id.clone(), PlatformLink::Unlinked);
                    if let Some(pid) = PlatformId::from_slug(platform_id) {
                        if let Some(safe_home) = self.safe_hook_home_dir() {
                            let installer = HookInstaller::new(safe_home, None);
                            let _ = installer.uninstall(pid);
                        }
                    }
                }
                UserIntent::SetPlatformEnabled {
                    platform_id,
                    enabled,
                } => {
                    let link = if *enabled {
                        if matches!(
                            platform_id.as_str(),
                            "codex" | "deepseek-harness" | "grok-bot" | "herdr"
                        ) {
                            PlatformLink::Watching
                        } else if platform_id == "cindy" {
                            PlatformLink::AwaitingPlugin
                        } else {
                            PlatformLink::HookInstalled
                        }
                    } else {
                        PlatformLink::TurnedOff
                    };
                    self.shell
                        .settings_state
                        .sources
                        .platform_links
                        .insert(platform_id.clone(), link);
                }
                UserIntent::SkipPlayback => {
                    self.runtime.dispatch(RuntimeCommand::StopPlayback);
                }
                UserIntent::OpenWindow {
                    window: ShellWindowId::Onboarding,
                } => {
                    self.open_onboarding(handle, cx);
                }
                _ => {}
            }
            let effects = self.core.apply(DomainCommand::Intent(intent), now_secs);
            self.apply_domain_effects(effects, cx);
        }

        for ht in host_transitions {
            match &ht {
                HostTransition::OpenWindow {
                    window: ShellWindowId::Lineup,
                } => {
                    self.open_lineup(handle, cx);
                }
                HostTransition::OpenWindow {
                    window: ShellWindowId::Settings,
                } => {
                    self.open_settings(handle, cx);
                }
                HostTransition::OpenWindow {
                    window: ShellWindowId::Onboarding,
                } => {
                    self.open_onboarding(handle, cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::Lineup,
                } => {
                    self.lineup_ctrl.close(cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::Settings,
                } => {
                    self.settings_ctrl.close(cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::Onboarding,
                } => {
                    self.onboarding_ctrl.close(cx);
                }
                HostTransition::CloseWindow {
                    window: ShellWindowId::MenuPanelPreview,
                } => {
                    self.popup_ctrl.dismiss(cx);
                }
                _ => {}
            }
            self.machine.step(ht);
        }
        self.sync_all_views(cx);
    }

    fn open_lineup(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let status_input = self.build_panel_status_input();
        let wall_snap = LineupWallSnapshot::project_from_shell(&self.shell, &status_input);
        let h = Rc::clone(handle);
        let cb: LineupActionCallback = Rc::new(move |action: LineupWallAction, _window, cx| {
            let mut this = h.borrow_mut();
            let outcome = this.shell.apply_lineup_wall_action(action);
            this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
        });
        let _ = self.lineup_ctrl.open_or_focus(wall_snap, Some(cb), cx);
        self.machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        self.sync_activation_policy(cx);
        cx.activate(true);
    }

    fn open_settings(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let snap = self.core.snapshot();
        let settings_snap = SettingsViewSnapshot::project_from_shell(
            &self.shell,
            &snap,
            self.settings_view_state.active_tab,
            self.settings_view_state.status_filter,
            self.settings_view_state.secret_modal.clone(),
        );
        let h = Rc::clone(handle);
        let cb: SettingsActionCallback = Rc::new(move |action: SettingsViewAction, _window, cx| {
            let mut this = h.borrow_mut();
            match &action {
                SettingsViewAction::SubmitProviderSecret { provider, secret } => {
                    this.runtime.dispatch(RuntimeCommand::SaveProviderSecret {
                        provider: *provider,
                        secret: secret.clone(),
                    });
                }
                SettingsViewAction::DeleteProviderSecret(provider) => {
                    this.runtime
                        .dispatch(RuntimeCommand::DeleteProviderSecret { provider: *provider });
                }
                _ => {}
            }
            let mut state = this.settings_view_state.clone();
            let outcome = this.shell.apply_settings_view_action(&mut state, action);
            this.settings_view_state = state;
            this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
        });
        let _ = self.settings_ctrl.open_or_focus(settings_snap, Some(cb), cx);
        self.machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Settings,
        });
        self.sync_activation_policy(cx);
        cx.activate(true);
    }

    fn open_onboarding(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let ob_snap =
            OnboardingViewSnapshot::project_from_shell(&self.shell, self.copied_onboarding_prompt);
        let h = Rc::clone(handle);
        let cb: OnboardingActionCallback =
            Rc::new(move |action: OnboardingViewAction, _window, cx| {
                let mut this = h.borrow_mut();
                if matches!(action, OnboardingViewAction::CopyVerificationPrompt) {
                    this.copied_onboarding_prompt = true;
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                        sonori_ui::OnboardingWizard::TEST_PROMPT_SNIPPET.to_string(),
                    ));
                }
                let outcome = this.shell.apply_onboarding_view_action(action);
                this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
            });
        let _ = self.onboarding_ctrl.open_or_focus(ob_snap, Some(cb), cx);
        self.machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Onboarding,
        });
        self.sync_activation_policy(cx);
        cx.activate(true);
    }

    fn toggle_menu_popup(&mut self, handle: &Rc<RefCell<Self>>, cx: &mut gpui_kit::App) {
        let status_input = self.build_panel_status_input();
        let (now_playing, recent_reports) = self.build_menu_now_playing_and_recent();
        let panel_snap = MenuBarPanelSnapshot::from_shell(
            &self.shell,
            &status_input,
            now_playing,
            recent_reports,
            false,
            None,
        );
        let h = Rc::clone(handle);
        let cb: MenuActionCallback = Rc::new(move |action: MenuPanelAction, _window, cx| {
            let mut this = h.borrow_mut();
            let toggled_dnd = matches!(action, MenuPanelAction::ToggleManualDoNotDisturb);
            let (_, recent_for_action) = this.build_menu_now_playing_and_recent();
            let outcome = this.shell.apply_menu_panel_action(action, &recent_for_action);
            if let Some(text) = &outcome.clipboard_text {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.clone()));
            }
            if toggled_dnd {
                let next_dnd = !this.machine.manual_dnd;
                this.machine
                    .step(HostTransition::SetManualDoNotDisturb { enabled: next_dnd });
            }
            if outcome.request_app_quit {
                TERMINATE_REQUESTED.store(true, Ordering::SeqCst);
            }
            this.apply_user_intents(outcome.intents, outcome.host_transitions, &h, cx);
        });
        let _ = self.popup_ctrl.toggle(panel_snap, None, Some(cb), cx);
    }

    fn sync_all_views(&mut self, cx: &mut gpui_kit::App) {
        self.sync_activation_policy(cx);
        let snap = self.core.snapshot();
        let status_input = self.build_panel_status_input();
        if self.lineup_ctrl.is_open() {
            let wall_snap = LineupWallSnapshot::project_from_shell(&self.shell, &status_input);
            self.lineup_ctrl.sync_snapshot(wall_snap, cx);
        }
        if self.settings_ctrl.is_open() {
            let settings_snap = SettingsViewSnapshot::project_from_shell(
                &self.shell,
                &snap,
                self.settings_view_state.active_tab,
                self.settings_view_state.status_filter,
                self.settings_view_state.secret_modal.clone(),
            );
            self.settings_ctrl.sync_snapshot(settings_snap, cx);
        }
        if self.onboarding_ctrl.is_open() {
            let ob_snap = OnboardingViewSnapshot::project_from_shell(
                &self.shell,
                self.copied_onboarding_prompt,
            );
            self.onboarding_ctrl.sync_snapshot(ob_snap, cx);
        }
        if self.popup_ctrl.is_open() {
            let (now_playing, recent_reports) = self.build_menu_now_playing_and_recent();
            let panel_snap = MenuBarPanelSnapshot::from_shell(
                &self.shell,
                &status_input,
                now_playing,
                recent_reports,
                false,
                None,
            );
            self.popup_ctrl.sync_snapshot(panel_snap, cx);
        }
        if let Some(tray) = &mut self.tray {
            let is_speaking = matches!(snap.playback_phase, PlaybackPhase::Speaking { .. });
            let has_pending = snap.pending_queue_count > 0;
            let menu_state = MenuBarState::resolve(
                self.machine.manual_dnd,
                is_speaking,
                has_pending,
                self.core.ephemeral.is_paused,
            );
            let _ = tray.sync(
                menu_state,
                snap.pending_queue_count,
                !self.shell.settings_state.general.hide_menu_bar,
                cx,
            );
        }
    }

    fn close_all(&mut self, cx: &mut gpui_kit::App) {
        self.lineup_ctrl.close(cx);
        self.settings_ctrl.close(cx);
        self.onboarding_ctrl.close(cx);
        self.popup_ctrl.dismiss(cx);
        self.capsule_ctrl.hide(cx);
        self.tray = None;
        self.runtime.shutdown();
    }
}

pub struct LifecycleManager;

impl LifecycleManager {
    pub fn run(args: &CliArgs) -> Result<(), String> {
        if args.version_json {
            let state = CoreState::default();
            let snap = state.snapshot();
            let json = serde_json::to_string(&snap).map_err(|e| e.to_string())?;
            println!("{json}");
            return Ok(());
        }

        let temp_root = std::env::temp_dir();
        let pid = std::process::id();

        let mut session = if args.is_isolated() {
            Some(VerificationSession::acquire_and_recover(
                &temp_root,
                pid,
                args.data_directory.as_deref(),
            )?)
        } else {
            None
        };

        if args.onboarding_preview {
            let mut ui = UiShellProjection::default();
            ui.onboarding_wizard.banner_mode = OnboardingBannerMode::UiSmokeTest;
            let _ = ui.project_onboarding_window();
            let _ = NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
        }

        if args.ui_smoke_test && !args.hook_preview {
            let domain = session.as_ref().map(|s| s.domain.as_str()).unwrap_or("");
            let report = SmokeRunner::execute(pid, domain);
            SmokeRunner::write_report_atomically(&temp_root, &report)?;
        }

        let hold_policy = args.runtime_hold_policy();
        let wants_resident =
            !args.is_isolated() && std::env::var_os("SONORI_NO_RESIDENT_LOOP").is_none();

        if hold_policy.is_some() || wants_resident {
            TERMINATE_REQUESTED.store(false, Ordering::SeqCst);
            unsafe {
                signal(SIGTERM, handle_termination_signal);
                signal(SIGINT, handle_termination_signal);
            }
            let is_main_thread = unsafe { pthread_main_np() == 1 };
            let headless_hold = std::env::var_os("SONORI_HEADLESS_HOLD").is_some();

            if is_main_thread && !headless_hold {
                Self::run_gpui_event_loop(args, hold_policy, &mut session)?;
            } else {
                Self::run_headless_hold_loop(args, hold_policy)?;
            }
        }

        if let Some(mut s) = session.take() {
            s.cleanup()?;
        }
        Ok(())
    }

    fn run_headless_hold_loop(
        args: &CliArgs,
        hold_policy: Option<RuntimeHoldPolicy>,
    ) -> Result<(), String> {
        let mut runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
            is_isolated: args.is_isolated(),
            hook_port: args.hook_port,
            hook_token_file: args.hook_token_file.clone(),
            data_directory: args.data_directory.clone(),
            preview_mode: args.hook_preview || args.lineup_preview || args.onboarding_preview,
            source_preferences: sonori_contract::SourcePreferences::default(),
        });

        let launcher_ppid = unsafe { getppid() };
        let start = Instant::now();
        let mut orphan_since: Option<Instant> = None;

        while !TERMINATE_REQUESTED.load(Ordering::SeqCst) {
            let _ = runtime.drain_events();
            if let Some(policy) = hold_policy {
                if start.elapsed() >= policy.max_hold {
                    break;
                }
                let current_ppid = unsafe { getppid() };
                if current_ppid != launcher_ppid {
                    if policy.orphan_grace.is_zero() {
                        break;
                    }
                    let since = orphan_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= policy.orphan_grace {
                        break;
                    }
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        runtime.shutdown();
        Ok(())
    }

    fn run_gpui_event_loop(
        args: &CliArgs,
        hold_policy: Option<RuntimeHoldPolicy>,
        session: &mut Option<VerificationSession>,
    ) -> Result<(), String> {
        let args_cloned = args.clone();
        let shared_session = Arc::new(Mutex::new(session.take()));
        let shared_session_for_loop = Arc::clone(&shared_session);
        let launcher_ppid = unsafe { getppid() };

        gpui_kit::application()
            .with_quit_mode(gpui_kit::QuitMode::Explicit)
            .run(move |cx: &mut gpui_kit::App| {
                unsafe {
                    signal(SIGTERM, handle_termination_signal);
                    signal(SIGINT, handle_termination_signal);
                }
                gpui_kit::init(cx);
                Theme::sync_system_appearance(None, cx);
                bind_menu_panel_keys(cx);
                bind_lineup_wall_keys(cx);
                bind_settings_view_keys(cx);
                bind_onboarding_view_keys(cx);

                let mut core = CoreState::default();
                let mut shell = UiShellProjection::default();
                if args_cloned.lineup_preview {
                    shell.lineup_preview = Some(LineupPreviewFixture::seed());
                }
                if args_cloned.onboarding_preview {
                    shell.onboarding_wizard.banner_mode = OnboardingBannerMode::UiSmokeTest;
                }

                let state_json_path = if let Some(dir) = &args_cloned.data_directory {
                    Some(dir.join("state.json"))
                } else if !args_cloned.is_isolated() {
                    SwiftV5StateBootstrap::default_resident_state_path()
                } else {
                    None
                };
                if let Some(path) = &state_json_path {
                    let _ =
                        SwiftV5StateBootstrap::load_from_path_if_exists(path, &mut core, &mut shell);
                }
                if shell.lineup_preview.is_none() {
                    SwiftV5StateBootstrap::ensure_lineup_populated(&core, &mut shell, None);
                }

                let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
                    is_isolated: args_cloned.is_isolated(),
                    hook_port: args_cloned.hook_port,
                    hook_token_file: args_cloned.hook_token_file.clone(),
                    data_directory: args_cloned.data_directory.clone(),
                    preview_mode: args_cloned.hook_preview
                        || args_cloned.lineup_preview
                        || args_cloned.onboarding_preview,
                    source_preferences: core.settings.preferences.clone(),
                });

                let host_rc = Rc::new(RefCell::new(LiveHostSession {
                    core,
                    shell,
                    machine: HostShellMachine::default(),
                    settings_view_state: SettingsViewState::default(),
                    copied_onboarding_prompt: false,
                    lineup_ctrl: LineupWindowController::new(),
                    settings_ctrl: SettingsWindowController::new(),
                    onboarding_ctrl: OnboardingWindowController::new(),
                    popup_ctrl: MenuBarPopupController::new(),
                    capsule_ctrl: CapsuleWindowController::new(),
                    tray: None,
                    runtime,
                    state_json_path,
                }));

                let host_for_tray = Rc::clone(&host_rc);
                if let Ok(tray) = TrayMount::install(
                    MenuBarState::Quiet,
                    0,
                    true,
                    move |cx| {
                        let h = Rc::clone(&host_for_tray);
                        host_for_tray.borrow_mut().toggle_menu_popup(&h, cx);
                    },
                    cx,
                ) {
                    host_rc.borrow_mut().tray = Some(tray);
                }

                {
                    let h = Rc::clone(&host_rc);
                    let mut guard = host_rc.borrow_mut();
                    if args_cloned.lineup_preview || args_cloned.open_lineup {
                        guard.open_lineup(&h, cx);
                    }
                    if args_cloned.onboarding_preview {
                        guard.open_onboarding(&h, cx);
                    }
                    if args_cloned.open_settings {
                        guard.open_settings(&h, cx);
                    }
                    if args_cloned.open_menu_panel {
                        guard.toggle_menu_popup(&h, cx);
                    }
                }

                let host_for_timer = Rc::clone(&host_rc);
                let session_for_timer = Arc::clone(&shared_session_for_loop);
                let start = Instant::now();
                let open_lineup_after = args_cloned
                    .open_lineup_after_secs
                    .map(|s| Duration::from_secs_f64(s.max(0.0)));

                cx.spawn(async move |cx| {
                    let mut orphan_since: Option<Instant> = None;
                    let mut opened_delayed_lineup = false;

                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(50))
                            .await;

                        let mut should_exit = TERMINATE_REQUESTED.load(Ordering::SeqCst);
                        if let Some(policy) = hold_policy {
                            if start.elapsed() >= policy.max_hold {
                                should_exit = true;
                            }
                            let current_ppid = unsafe { getppid() };
                            if current_ppid != launcher_ppid {
                                if policy.orphan_grace.is_zero() {
                                    should_exit = true;
                                } else {
                                    let since = orphan_since.get_or_insert_with(Instant::now);
                                    if since.elapsed() >= policy.orphan_grace {
                                        should_exit = true;
                                    }
                                }
                            }
                        }

                        let open_delayed_now = if let Some(delay) = open_lineup_after {
                            if !opened_delayed_lineup && start.elapsed() >= delay {
                                opened_delayed_lineup = true;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };

                        let _ = cx.update(|cx| {
                            if should_exit {
                                host_for_timer.borrow_mut().close_all(cx);
                                if let Some(mut s) = session_for_timer.lock().unwrap().take() {
                                    let _ = s.cleanup();
                                }
                                std::process::exit(0);
                            }

                            if open_delayed_now {
                                let h = Rc::clone(&host_for_timer);
                                host_for_timer.borrow_mut().open_lineup(&h, cx);
                            }

                            let events = host_for_timer.borrow().runtime.drain_events();
                            if !events.is_empty() {
                                let mut guard = host_for_timer.borrow_mut();
                                let now_secs = SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_secs() as i64;
                                for ev in events {
                                    match ev {
                                        RuntimeEvent::HookIngest(ingest_events) => {
                                            for ingest in ingest_events {
                                                let effects = guard.core.apply(
                                                    DomainCommand::Ingest(ingest),
                                                    now_secs,
                                                );
                                                guard.apply_domain_effects(effects, cx);
                                            }
                                        }
                                        RuntimeEvent::CredentialStatusUpdated {
                                            provider,
                                            connected,
                                            error,
                                        } => {
                                            let st = if connected {
                                                ProviderConnectionState::Verified {
                                                    env_managed: false,
                                                }
                                            } else if error.is_some() {
                                                ProviderConnectionState::TestFailed {
                                                    reason: SpeechErrorCode::Credentials,
                                                    env_managed: false,
                                                }
                                            } else {
                                                ProviderConnectionState::NotConnected
                                            };
                                            guard
                                                .shell
                                                .settings_state
                                                .voices
                                                .provider_states
                                                .insert(provider, st);
                                        }
                                        RuntimeEvent::PlaybackTransition(tr) => {
                                            let effects = guard
                                                .core
                                                .apply(DomainCommand::Playback(tr), now_secs);
                                            guard.apply_domain_effects(effects, cx);
                                        }
                                    }
                                }
                                guard.sync_all_views(cx);
                            }
                        });
                    }
                })
                .detach();
            });

        if let Some(leftover) = shared_session.lock().unwrap().take() {
            *session = Some(leftover);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct GoldenSmokeFile {
        required_smoke_checks: Vec<String>,
    }

    #[test]
    fn cli_args_parses_all_verification_and_preview_flags() {
        let parsed = CliArgs::parse_from([
            "sonori-rust",
            "--ui-smoke-test",
            "--lineup-preview",
            "--qa-lifetime-seconds",
            "120",
            "--open-settings",
            "--open-menu-panel",
            "--data-directory",
            "/tmp/custom-data",
            "--hook-port",
            "19876",
        ])
        .expect("parse cli args");
        assert!(parsed.ui_smoke_test);
        assert!(parsed.lineup_preview);
        assert!(parsed.open_settings);
        assert!(parsed.open_menu_panel);
        assert_eq!(parsed.qa_lifetime_seconds, Some(120));
        assert_eq!(
            parsed.data_directory.as_deref(),
            Some(Path::new("/tmp/custom-data"))
        );
        assert_eq!(parsed.hook_port, Some(19876));
        assert_eq!(parsed.hold_duration(), Some(Duration::from_secs(120)));

        let one_shot = CliArgs::parse_from(["sonori-rust", "--ui-smoke-test"]).unwrap();
        assert_eq!(one_shot.hold_duration(), None);
        assert_eq!(one_shot.runtime_hold_policy(), None);

        let preview_1800 = CliArgs::parse_from([
            "Sonori",
            "--ui-smoke-test",
            "--lineup-preview",
            "--qa-lifetime-seconds",
            "1800",
        ])
        .unwrap();
        assert_eq!(
            preview_1800.hold_duration(),
            Some(Duration::from_secs(1800))
        );
        let policy = preview_1800.runtime_hold_policy().expect("runtime policy");
        assert_eq!(policy.max_hold, Duration::from_millis(3500));
        assert_eq!(policy.orphan_grace, Duration::from_secs(5));
    }

    #[test]
    fn smoke_runner_passes_all_40_required_golden_checks() {
        let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
        let golden: GoldenSmokeFile = serde_json::from_str(raw).expect("valid golden json");
        let report = SmokeRunner::execute(4242, "SonoriUISmoke-test");
        assert_eq!(golden.required_smoke_checks.len(), 40);
        for check in &golden.required_smoke_checks {
            assert_eq!(
                report.checks.get(check).map(String::as_str),
                Some("passed"),
                "check {check} did not pass"
            );
        }
        assert_eq!(report.checks.len(), golden.required_smoke_checks.len());
        assert_eq!(
            report.observations.get("settingsAllFourPanelsVerified"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            report.observations.get("platformDetailSharedDrawerVerified"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            report.observations.get("onboardingWizardVerified"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            report.observations.get("settingsSixTabsVerified"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            report.observations.get("onboardingViewSnapshotVerified"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            report.observations.get("asyncRuntimeNonBlockingVerified"),
            Some(&serde_json::Value::Bool(true))
        );
    }

    #[test]
    fn swift_v5_state_bootstrap_parses_defaults_agents_and_verified_connections() {
        let sample_v5 = r#"{
            "paused": true,
            "automatic": false,
            "showTopCapsule": false,
            "sourcePreferences": {
                "hookEnabledSources": ["codex", "claude-code", "zcode"],
                "hookDisabledSources": ["herdr"],
                "defaults": {
                    "codex": {
                        "voice": {
                            "provider": "openai",
                            "voiceID": "marin",
                            "language": "zh-CN",
                            "rate": 1.0,
                            "volume": 1.0
                        }
                    },
                    "claude_code": {
                        "voice": {
                            "provider": "minimax",
                            "voiceID": "female-shaonv"
                        }
                    }
                }
            },
            "agents": [
                {
                    "source": "codex",
                    "sessionID": "project:/Users/dev/sonori",
                    "displayName": "sonori",
                    "overridesDefaults": true,
                    "customVoice": "qwen:cherry",
                    "isPinned": true,
                    "isMuted": true
                }
            ],
            "verifiedConnections": ["openai", "minimax"]
        }"#;

        let mut core = CoreState::default();
        let mut shell = UiShellProjection::default();
        SwiftV5StateBootstrap::apply_json_str(sample_v5, &mut core, &mut shell)
            .expect("parse swift v5 state.json");

        assert!(core.ephemeral.is_paused);
        assert!(!shell.settings_state.general.automatic_speech);
        assert!(!shell.settings_state.general.show_top_capsule);
        assert_eq!(
            core.settings.platform_defaults.get("codex").map(String::as_str),
            Some("openai:marin")
        );
        assert_eq!(
            core.settings
                .platform_defaults
                .get("claude-code")
                .map(String::as_str),
            Some("minimax:female-shaonv")
        );

        let proj_spk = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/Users/dev/sonori".to_string(),
        };
        assert!(core.settings.pinned_speakers.contains(&proj_spk));
        assert_eq!(
            core.settings.speakers[&proj_spk].custom_voice.as_deref(),
            Some("qwen:cherry")
        );
        assert_eq!(shell.settings_state.general.muted_projects.len(), 1);
        assert_eq!(
            shell
                .settings_state
                .voices
                .provider_states
                .get(&VoiceProvider::Openai),
            Some(&ProviderConnectionState::Verified {
                env_managed: false
            })
        );
        assert_eq!(
            shell
                .settings_state
                .voices
                .provider_states
                .get(&VoiceProvider::Minimax),
            Some(&ProviderConnectionState::Verified {
                env_managed: false
            })
        );

        let populated = shell
            .lineup_preview
            .as_ref()
            .expect("ensure_lineup_populated populates lineup_preview");
        assert!(populated.enabled_platforms.contains("codex"));
        assert!(populated.enabled_platforms.contains("claude-code"));
        assert!(populated.enabled_platforms.contains("zcode"));
        assert!(!populated.enabled_platforms.contains("herdr"));
        assert!(
            populated
                .candidates
                .iter()
                .any(|c| c.identity == SpeakerIdentity::platform_speaker("codex")
                    && c.voice_display_name == "Marin"),
            "codex platform speaker should reflect Marin default voice"
        );
        assert!(
            populated
                .candidates
                .iter()
                .any(|c| c.identity == proj_spk
                    && c.display_name == "sonori"
                    && c.is_pinned
                    && c.is_muted),
            "project speaker from state.json should appear in lineup candidates"
        );
    }

    #[test]
    fn provider_default_voices_and_lineup_bootstrap_cover_all_providers() {
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::EdgeTTS),
            "zh-CN-XiaoxiaoNeural"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Openai),
            "marin"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Minimax),
            "female-shaonv"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Qwen),
            "Cherry"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Doubao),
            "zh_female_vv_uranus_bigtts"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Gemini),
            "Kore"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Grok),
            "Eve"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Mimo),
            "mimo_default"
        );
        assert_eq!(
            LiveHostSession::default_voice_for_provider(VoiceProvider::Deepseek),
            "zh-CN-XiaoxiaoNeural"
        );

        let core = CoreState::default();
        let mut shell = UiShellProjection::default();
        assert!(shell.lineup_preview.is_none());
        SwiftV5StateBootstrap::ensure_lineup_populated(&core, &mut shell, None);
        let preview = shell.lineup_preview.as_ref().expect("populated from default core");
        assert!(preview.candidates.len() >= 9);
    }

    #[test]
    fn async_resident_runtime_processes_loopback_hook_and_synthesis_off_thread() {
        let tmp_dir =
            std::env::temp_dir().join(format!("sonori-rt-test-{}", std::process::id()));
        fs::create_dir_all(&tmp_dir).unwrap();
        let token_path = tmp_dir.join("hook-token");
        fs::write(&token_path, "test-secret-token\n").unwrap();

        let mut rt = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
            is_isolated: true,
            hook_port: Some(0),
            hook_token_file: Some(token_path),
            data_directory: Some(tmp_dir.clone()),
            preview_mode: true,
            source_preferences: sonori_contract::SourcePreferences::default(),
        });
        let port = rt.bound_hook_port().expect("ephemeral hook port bound");

        let payload = r#"{"hook_event_name":"Stop","session_id":"sess-rt-1","turn_id":"turn-rt-1","cwd":"/Users/dev/sonori","last_assistant_message":"后台运行时收到回报。"}"#.as_bytes();
        let url = format!("http://127.0.0.1:{port}/hook?agent=codex&event=Stop");
        let headers = vec![
            (
                "Authorization".to_string(),
                "Bearer test-secret-token".to_string(),
            ),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        let (status, _, _) =
            MacosHttpClient::execute(&url, "POST", &headers, payload, 3.0).expect("post hook");
        assert_eq!(status, 201);

        let start = Instant::now();
        let mut ingested = Vec::new();
        while start.elapsed() < Duration::from_millis(500) && ingested.is_empty() {
            for ev in rt.drain_events() {
                if let RuntimeEvent::HookIngest(events) = ev {
                    ingested.extend(events);
                }
            }
            if ingested.is_empty() {
                thread::sleep(Duration::from_millis(10));
            }
        }
        assert_eq!(ingested.len(), 1);
        assert_eq!(ingested[0].agent.source, "codex");
        assert_eq!(ingested[0].body_text, "后台运行时收到回报。");

        rt.shutdown();
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn one_shot_and_bounded_hold_lifecycle_clean_up_isolated_session() {
        let test_tmp =
            std::env::temp_dir().join(format!("sonori-lifecycle-test-{}", std::process::id()));
        fs::create_dir_all(&test_tmp).unwrap();

        let prev_tmpdir = std::env::var_os("TMPDIR");
        unsafe {
            std::env::set_var("TMPDIR", &test_tmp);
        }

        let one_shot = CliArgs::parse_from(["sonori-rust", "--ui-smoke-test"]).unwrap();
        LifecycleManager::run(&one_shot).expect("run one-shot smoke lifecycle");

        let smoke_files: Vec<PathBuf> = fs::read_dir(&test_tmp)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("sonori-m1-smoke-") && n.ends_with(".json"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(smoke_files.len(), 1);
        let report_raw = fs::read_to_string(&smoke_files[0]).unwrap();
        let report: SmokeReport = serde_json::from_str(&report_raw).unwrap();
        assert_eq!(report.checks.len(), 40);
        assert!(report.checks.values().all(|v| v == "passed"));

        let leftover_sessions: Vec<PathBuf> = fs::read_dir(&test_tmp)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("SonoriUISmoke-"))
                    .unwrap_or(false)
            })
            .collect();
        assert!(
            leftover_sessions.is_empty(),
            "one-shot smoke must clean up SonoriUISmoke-* directory"
        );

        if let Some(prev) = prev_tmpdir {
            unsafe {
                std::env::set_var("TMPDIR", prev);
            }
        }
        let _ = fs::remove_dir_all(&test_tmp);
    }
}
