use sonori_contract::{
    canonical_platforms, PlatformLink, SpeakerIdentity, VoiceProvider, VoiceSource,
};
use sonori_domain::{is_platform_enabled, platform_awaits_opt_in, CoreState, DomainSettings};
use sonori_ui::voice_drawer::VoicePickerModel;
use sonori_ui::{LineupPreviewFixture, LineupSpeakerCandidate, UiShellProjection};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct StateBootstrap;

impl StateBootstrap {
    pub fn default_resident_state_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/Application Support/Sonori/state.json"))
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
            "alloy" | "ash" | "ballad" | "coral" | "echo" | "fable" | "marin"
                | "nova" | "onyx" | "sage" | "shimmer" | "verse"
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

    pub fn ensure_lineup_populated(core: &CoreState, shell: &mut UiShellProjection) {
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
                let prev = shell.settings_state.sources.platform_links.get(&p.id).copied();
                match prev {
                    Some(
                        PlatformLink::HookInstalled
                        | PlatformLink::HookReceived { .. }
                        | PlatformLink::External
                        | PlatformLink::Watching
                        | PlatformLink::AwaitingPlugin,
                    ) => prev.unwrap(),
                    _ if matches!(p.id.as_str(), "codex" | "deepseek-harness" | "grok-bot" | "herdr") => {
                        PlatformLink::Watching
                    }
                    _ if p.id == "cindy" => PlatformLink::AwaitingPlugin,
                    _ => PlatformLink::HookInstalled,
                }
            };
            shell.settings_state.sources.platform_links.insert(p.id.clone(), link);
        }
        if enabled_platforms.is_empty() {
            enabled_platforms.insert("codex".to_string());
        }

        if shell.lineup_preview.is_some() && core.settings.speakers.is_empty() {
            return;
        }

        let make_candidate = |identity: SpeakerIdentity,
                              display_name: String,
                              voice_res: sonori_contract::VoiceResolution,
                              followed: Option<String>| {
            let is_muted = shell
                .settings_state
                .general
                .muted_projects
                .iter()
                .any(|m| m.identity == identity);
            LineupSpeakerCandidate {
                voice_display_name: Self::voice_display_name_for_token(&voice_res.voice_id),
                voice_source: voice_res.source,
                followed_speaker_display_name: followed,
                is_pinned: core.settings.pinned_speakers.contains(&identity),
                is_active_session: true,
                is_merged_into_project_or_platform: false,
                is_muted,
                is_manual: !shell.settings_state.general.automatic_speech,
                is_speaking: false,
                is_paused: core.ephemeral.is_paused,
                opening_prefix: None,
                identity,
                display_name,
            }
        };

        let mut candidates = Vec::new();
        for p in &platforms {
            let spk = SpeakerIdentity::platform_speaker(&p.id);
            let res = core.settings.resolve_voice(&spk, "zh-CN-XiaoxiaoNeural");
            candidates.push(make_candidate(spk, p.name.clone(), res, None));
        }

        for spk in core.settings.speakers.keys() {
            if spk.is_platform_speaker() {
                continue;
            }
            let res = core.settings.resolve_voice(spk, "zh-CN-XiaoxiaoNeural");
            let display_name = spk
                .session_id
                .strip_prefix("project:")
                .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
                .unwrap_or(&spk.session_id)
                .to_string();
            let plat_name = platforms
                .iter()
                .find(|p| p.id == spk.source)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| spk.source.clone());
            let followed = match &res.source {
                VoiceSource::Own => None,
                VoiceSource::PlatformDefault | VoiceSource::Speaker(_) => Some(plat_name),
            };
            candidates.push(make_candidate(spk.clone(), display_name, res, followed));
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
        let settings: DomainSettings =
            serde_json::from_str(raw_json).map_err(|e| format!("invalid state.json: {e}"))?;
        core.settings = settings.sanitized();
        Self::ensure_lineup_populated(core, shell);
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
