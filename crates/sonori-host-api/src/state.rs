use serde::{Deserialize, Serialize};
use sonori_app::{
    AsyncResidentRuntime, AsyncResidentRuntimeConfig, CliArgs, LiveHostSession, SmokeRunner,
    StateBootstrap,
};
use sonori_contract::{
    OnboardingStep, PrefixMode, ProviderConnectionState, QuietMode, ShellWindowId, SpeakerIdentity,
    SpeakerProfile, SummaryForm, SummaryProvider, VoiceProvider,
};
use sonori_domain::CoreState;
use sonori_macos_sys::VerificationSession;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliConfigObject {
    #[serde(default)]
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub argv: Option<Vec<String>>,
    #[serde(default)]
    pub ui_smoke_test: Option<bool>,
    #[serde(default)]
    pub lineup_preview: Option<bool>,
    #[serde(default)]
    pub onboarding_preview: Option<bool>,
    #[serde(default)]
    pub hook_preview: Option<bool>,
    #[serde(default)]
    pub open_settings: Option<bool>,
    #[serde(default)]
    pub open_menu_panel: Option<bool>,
    #[serde(default)]
    pub open_lineup: Option<bool>,
    #[serde(default)]
    pub data_directory: Option<PathBuf>,
    #[serde(default)]
    pub hook_port: Option<u16>,
    #[serde(default)]
    pub hook_token_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum CliConfigEnvelope {
    ArgArray(Vec<String>),
    Object(CliConfigObject),
}

impl CliConfigEnvelope {
    pub fn into_cli_args(self) -> Result<CliArgs, String> {
        match self {
            Self::ArgArray(items) => CliArgs::parse_from(items),
            Self::Object(obj) => {
                let mut cli = if let Some(raw) = obj.args.or(obj.argv) {
                    CliArgs::parse_from(raw)?
                } else {
                    CliArgs::default()
                };
                if let Some(v) = obj.ui_smoke_test { cli.ui_smoke_test = v; }
                if let Some(v) = obj.lineup_preview { cli.lineup_preview = v; }
                if let Some(v) = obj.onboarding_preview { cli.onboarding_preview = v; }
                if let Some(v) = obj.hook_preview { cli.hook_preview = v; }
                if let Some(v) = obj.open_settings { cli.open_settings = v; }
                if let Some(v) = obj.open_menu_panel { cli.open_menu_panel = v; }
                if let Some(v) = obj.open_lineup { cli.open_lineup = v; }
                if let Some(v) = obj.data_directory { cli.data_directory = Some(v); }
                if let Some(v) = obj.hook_port { cli.hook_port = Some(v); }
                if let Some(v) = obj.hook_token_file { cli.hook_token_file = Some(v); }
                Ok(cli)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SuzuBellState {
    Quiet,
    Speaking,
    Pending,
    Paused,
    DoNotDisturb,
    SilentBulletin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawerTabId {
    Voice,
    Announce,
    Sessions,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawerComboField {
    Voice,
    Persona,
    Delivery,
    Shape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsTabId {
    General,
    Platforms,
    Voices,
    Personas,
    Announce,
    Status,
}

impl SettingsTabId {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Platforms,
        Self::Voices,
        Self::Personas,
        Self::Announce,
        Self::Status,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::Platforms => "平台",
            Self::Voices => "声音与摘要",
            Self::Personas => "人设",
            Self::Announce => "播报",
            Self::Status => "状态",
        }
    }

    pub fn sf_symbol(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Platforms => "tray.and.arrow.down",
            Self::Voices => "waveform",
            Self::Personas => "theatermasks",
            Self::Announce => "megaphone",
            Self::Status => "waveform.path.ecg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusFilterId {
    All,
    Inconsistent,
    OverLimit,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineupLifecycleFilter {
    Active,
    Inactive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandTileSpec {
    pub id: String,
    pub label: String,
    pub hex_color: String,
    pub icon_kind: String,
    pub icon_token: String,
}

impl BrandTileSpec {
    pub fn for_platform(platform_id: &str) -> Self {
        let (label, hex_color, icon_kind, icon_token) = match platform_id {
            "cindy" => ("Cindy", "#F70121", "bitmap", "cindy-mark"),
            "deepseek-harness" => ("DeepSeek Harness", "#3B5384", "svgPath", "Paths.deepseek"),
            "codex" => ("Codex", "#23211E", "svgPath", "Paths.openai"),
            "antigravity" => ("Antigravity", "#3B5B7C", "sfSymbol", "sparkles"),
            "grok-bot" => ("Grok Bot", "#397B84", "svgPath", "Paths.grokBot"),
            "herdr" => ("Herdr", "#2E7D6B", "sfSymbol", "rectangle.split.3x1"),
            other => (other, "#6E6A63", "svgPath", "Paths.apple"),
        };
        Self {
            id: platform_id.to_string(),
            label: label.to_string(),
            hex_color: hex_color.to_string(),
            icon_kind: icon_kind.to_string(),
            icon_token: icon_token.to_string(),
        }
    }

    pub fn for_voice_provider(provider: Option<VoiceProvider>) -> Self {
        let (id, label, hex_color, icon_token) = match provider {
            Some(VoiceProvider::Openai) => ("openai", "OpenAI", "#1E7A65", "Paths.openai"),
            Some(VoiceProvider::Minimax) => ("minimax", "MiniMax", "#A83E53", "Paths.minimax"),
            Some(VoiceProvider::Gemini) => ("gemini", "Gemini", "#6E5B8A", "Paths.gemini"),
            Some(VoiceProvider::Grok) => ("grok", "Grok", "#23211E", "Paths.grok"),
            Some(VoiceProvider::Qwen) => ("qwen", "Qwen", "#524DA3", "Paths.qwen"),
            Some(VoiceProvider::Doubao) => ("doubao", "Doubao", "#3D6E85", "Paths.bytedance"),
            Some(VoiceProvider::Deepseek) => ("deepseek", "DeepSeek", "#3B5384", "Paths.deepseek"),
            Some(VoiceProvider::EdgeTTS) => ("edge-tts", "Edge TTS", "#2E7D6B", "Paths.edge"),
            Some(VoiceProvider::Mimo) => ("mimo", "MiMo", "#6E6A63", "Paths.apple"),
            None => ("system", "System", "#6E6A63", "Paths.apple"),
        };
        Self {
            id: id.to_string(),
            label: label.to_string(),
            hex_color: hex_color.to_string(),
            icon_kind: "svgPath".to_string(),
            icon_token: icon_token.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerDeliveryConfig {
    pub rate_milli: u16,
    pub volume_milli: u16,
    pub muted: bool,
    pub persona_id: Option<String>,
    pub delivery_id: Option<String>,
    pub custom_delivery_cue: String,
    pub reading_shape: SummaryForm,
}

impl Default for SpeakerDeliveryConfig {
    fn default() -> Self {
        Self {
            rate_milli: 1000,
            volume_milli: 1000,
            muted: false,
            persona_id: None,
            delivery_id: None,
            custom_delivery_cue: String::new(),
            reading_shape: SummaryForm::Standard,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbenchState {
    pub selected_lineup_platform: Option<String>,
    pub lineup_lifecycle_filter: LineupLifecycleFilter,
    pub lineup_search_query: String,
    pub selected_speaker: Option<SpeakerIdentity>,
    pub drawer_open: bool,
    pub active_drawer_tab: DrawerTabId,
    pub expanded_combo_field: Option<DrawerComboField>,
    pub drawer_voice_search: String,
    pub active_settings_tab: SettingsTabId,
    pub inspected_platform_id: Option<String>,
    pub status_filter: StatusFilterId,
    pub onboarding_step: OnboardingStep,
    pub onboarding_completed: bool,
    pub onboarding_deferred: bool,
    pub launch_at_login: bool,
    pub show_top_capsule: bool,
    pub automatic_speech: bool,
    pub quiet_hours_enabled: bool,
    pub quiet_hours_start: u8,
    pub quiet_hours_end: u8,
    pub announces_turn_start: bool,
    pub announces_turn_finish: bool,
    pub prefix_mode: PrefixMode,
    pub custom_prefix: String,
    pub introduces_sessions: bool,
    pub summary_provider: SummaryProvider,
    pub summary_form: SummaryForm,
    pub summary_connected: bool,
    pub global_persona_id: Option<String>,
    pub quiet_mode: QuietMode,
    pub speaker_configs: BTreeMap<SpeakerIdentity, SpeakerDeliveryConfig>,
}

impl Default for WorkbenchState {
    fn default() -> Self {
        Self {
            selected_lineup_platform: None,
            lineup_lifecycle_filter: LineupLifecycleFilter::Active,
            lineup_search_query: String::new(),
            selected_speaker: None,
            drawer_open: false,
            active_drawer_tab: DrawerTabId::Voice,
            expanded_combo_field: Some(DrawerComboField::Voice),
            drawer_voice_search: String::new(),
            active_settings_tab: SettingsTabId::General,
            inspected_platform_id: None,
            status_filter: StatusFilterId::All,
            onboarding_step: OnboardingStep::Sources,
            onboarding_completed: false,
            onboarding_deferred: false,
            launch_at_login: false,
            show_top_capsule: true,
            automatic_speech: true,
            quiet_hours_enabled: false,
            quiet_hours_start: 23,
            quiet_hours_end: 8,
            announces_turn_start: false,
            announces_turn_finish: true,
            prefix_mode: PrefixMode::PlatformProject,
            custom_prefix: String::new(),
            introduces_sessions: false,
            summary_provider: SummaryProvider::Openai,
            summary_form: SummaryForm::Short,
            summary_connected: false,
            global_persona_id: None,
            quiet_mode: QuietMode::Off,
            speaker_configs: BTreeMap::new(),
        }
    }
}

pub struct HostRuntimeCore {
    pub session: LiveHostSession,
    pub workbench: WorkbenchState,
    pub verification_session: Option<VerificationSession>,
    pub revision: u64,
    pub hook_preview: bool,
    pub data_directory: Option<PathBuf>,
}

impl HostRuntimeCore {
    pub fn from_cli_args(args: CliArgs) -> Result<Self, String> {
        let temp_root = std::env::temp_dir();
        let pid = std::process::id();
        let verification_session = if args.is_isolated() {
            VerificationSession::acquire_and_recover(&temp_root, pid, args.data_directory.as_deref()).ok()
        } else {
            None
        };

        if args.ui_smoke_test && !args.hook_preview {
            let domain = verification_session
                .as_ref()
                .map(|s| s.domain.as_str())
                .unwrap_or("com.sonori.agentvoice.qa");
            let report = SmokeRunner::execute(pid, domain);
            let _ = SmokeRunner::write_report_atomically(&temp_root, &report);
        }

        let mut core = CoreState::default();
        let state_json_path = if let Some(dir) = &args.data_directory {
            Some(dir.join("state.json"))
        } else if !args.is_isolated() {
            StateBootstrap::default_resident_state_path()
        } else {
            None
        };
        if let Some(path) = &state_json_path {
            let _ = StateBootstrap::load_from_path_if_exists(path, &mut core);
        }
        if args.hook_pipeline_fixture {
            let _ = sonori_domain::set_platform_enabled(
                "cindy",
                true,
                &mut core.settings.preferences,
            );
            let _ = sonori_domain::set_platform_enabled(
                "antigravity",
                true,
                &mut core.settings.preferences,
            );
        }

        let mut workbench = WorkbenchState {
            summary_provider: core
                .settings
                .summary_provider
                .unwrap_or(SummaryProvider::Openai),
            summary_form: core.settings.summary_form.unwrap_or(SummaryForm::Short),
            ..WorkbenchState::default()
        };
        if args.lineup_preview {
            let codex_plat = SpeakerIdentity::platform_speaker("codex");
            let codex_proj = SpeakerIdentity {
                source: "codex".to_string(),
                session_id: "project:/Users/dev/sonori".to_string(),
            };
            core.settings.speakers.entry(codex_plat.clone()).or_insert_with(|| SpeakerProfile::new(codex_plat));
            core.settings.speakers.entry(codex_proj.clone()).or_insert_with(|| SpeakerProfile::new(codex_proj.clone()));
            workbench.selected_speaker = Some(codex_proj);
            workbench.drawer_open = true;
        }

        let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
            is_isolated: args.is_isolated(),
            hook_port: args.hook_port,
            hook_token_file: args.hook_token_file.clone(),
            data_directory: args.data_directory.clone(),
            preview_mode: args.hook_preview || args.lineup_preview || args.onboarding_preview,
            source_preferences: core.settings.preferences.clone(),
        });

        let mut session = LiveHostSession::new(core, runtime, state_json_path);
        if args.is_isolated() {
            let ready = ProviderConnectionState::IsolatedReady { env_managed: false };
            session.provider_states.insert(VoiceProvider::EdgeTTS, ready.clone());
            session.provider_states.insert(VoiceProvider::Openai, ready);
            workbench.summary_connected = true;
        }

        if args.lineup_preview || args.open_lineup { session.open_window(ShellWindowId::Lineup); }
        if args.onboarding_preview { session.open_window(ShellWindowId::Onboarding); }
        if args.open_settings { session.open_window(ShellWindowId::Settings); }
        if args.open_menu_panel { session.open_window(ShellWindowId::MenuPanelPreview); }

        let mut host_core = Self {
            session,
            workbench,
            verification_session,
            revision: 1,
            hook_preview: args.hook_preview,
            data_directory: args.data_directory,
        };
        let _ = host_core.session.drain_runtime_events();
        host_core.sync_summary_connection_state();
        host_core.write_hook_preview_status();
        Ok(host_core)
    }

    pub fn sync_summary_connection_state(&mut self) {
        let slot = match self.workbench.summary_provider {
            SummaryProvider::Gemini => VoiceProvider::Gemini,
            SummaryProvider::Qwen => VoiceProvider::Qwen,
            SummaryProvider::Openai => VoiceProvider::Openai,
            SummaryProvider::Deepseek => VoiceProvider::Deepseek,
            SummaryProvider::Grok => VoiceProvider::Grok,
        };
        self.workbench.summary_connected = self
            .session
            .provider_states
            .get(&slot)
            .is_some_and(ProviderConnectionState::has_stored_key)
            || [
                VoiceProvider::Openai,
                VoiceProvider::Gemini,
                VoiceProvider::Grok,
                VoiceProvider::Deepseek,
                VoiceProvider::Qwen,
            ]
            .into_iter()
            .any(|p| {
                matches!(
                    self.session.provider_states.get(&p),
                    Some(
                        ProviderConnectionState::Verified { .. }
                            | ProviderConnectionState::SavedUntested { .. }
                    )
                )
            });
    }

    pub fn poll_and_advance(&mut self) -> u64 {
        if self.session.drain_runtime_events() {
            self.sync_summary_connection_state();
            self.revision = self.revision.saturating_add(1);
            self.write_hook_preview_status();
        }
        self.revision
    }

    pub fn write_hook_preview_status(&self) {
        if !self.hook_preview {
            return;
        }
        let Some(ref dir) = self.data_directory else {
            return;
        };
        let Some(port) = self.session.runtime.bound_hook_port() else {
            return;
        };
        let report_list: Vec<serde_json::Value> = self
            .session
            .core
            .ephemeral
            .reports
            .iter()
            .map(|r| {
                let playback = match self.session.core.ephemeral.report_states.get(&r.report_id) {
                    Some(sonori_contract::ReportPlaybackState::Played) => "played",
                    Some(sonori_contract::ReportPlaybackState::Playing { .. }) => "playing",
                    Some(sonori_contract::ReportPlaybackState::Queued) => "queued",
                    Some(sonori_contract::ReportPlaybackState::Skipped) => "skipped",
                    Some(sonori_contract::ReportPlaybackState::Failed { .. }) => "failed",
                    None => "queued",
                };
                serde_json::json!({
                    "id": r.report_id,
                    "source": r.agent.source,
                    "session": r.agent.session_id,
                    "isOpening": r.is_opening,
                    "text": r.body_text,
                    "playback": playback,
                })
            })
            .collect();
        let status_json = serde_json::json!({
            "processID": std::process::id(),
            "status": format!("listening on 127.0.0.1:{port}"),
            "result": "listener",
            "reports": self.session.core.ephemeral.reports.len(),
            "queue": self.session.core.ephemeral.queued_report_ids.len(),
            "reportList": report_list,
            "sourceMonitoring": false,
            "automaticPlayback": self.workbench.automatic_speech,
        });
        if let Ok(bytes) = serde_json::to_vec_pretty(&status_json) {
            let target = dir.join("hook-preview-status.json");
            let tmp = dir.join("hook-preview-status.json.tmp");
            if std::fs::write(&tmp, &bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &target);
            }
        }
    }
}

pub struct SonoriRuntime {
    pub inner: Mutex<HostRuntimeCore>,
}
