use sonori_contract::VoiceProvider;
use sonori_domain::{CoreState, DomainSettings};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct StateBootstrap;

impl StateBootstrap {
    pub fn default_resident_state_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/Application Support/VibeBuddy/state.json"))
    }

    pub fn legacy_resident_state_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/Application Support/Sonori/state.json"))
    }

    pub fn migrate_legacy_state_if_needed(
        target_path: &Path,
        legacy_path: &Path,
    ) -> Result<bool, String> {
        if target_path.exists() || !legacy_path.is_file() {
            return Ok(false);
        }
        let bytes = fs::read(legacy_path)
            .map_err(|e| format!("failed to read legacy {}: {e}", legacy_path.display()))?;
        if let Some(parent) = target_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
            }
        }
        let tmp = target_path.with_extension("json.tmp");
        let mut f = File::create(&tmp)
            .map_err(|e| format!("failed to create {}: {e}", tmp.display()))?;
        f.write_all(&bytes)
            .map_err(|e| format!("failed to write {}: {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("failed to sync {}: {e}", tmp.display()))?;
        fs::rename(&tmp, target_path).map_err(|e| {
            format!(
                "failed to rename {} -> {}: {e}",
                tmp.display(),
                target_path.display()
            )
        })?;
        Ok(true)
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
        match voice_id.as_str() {
            "stella" => "海星（女声）".to_string(),
            "tide" => "暗潮（男声）".to_string(),
            "zh-CN-XiaoxiaoNeural" => "晓晓".to_string(),
            "zh-CN-YunxiNeural" => "云希".to_string(),
            "zh-CN-YunjianNeural" => "云健".to_string(),
            "zh-CN-XiaoyiNeural" => "晓伊".to_string(),
            "zh-CN-liaoning-XiaobeiNeural" => "晓北（东北）".to_string(),
            "zh-TW-HsiaoChenNeural" => "曉臻（台灣）".to_string(),
            "zh-HK-HiuMaanNeural" => "曉曼（粵語）".to_string(),
            "en-US-AvaMultilingualNeural" => "Ava Multilingual".to_string(),
            "en-US-AndrewMultilingualNeural" => "Andrew Multilingual".to_string(),
            "ja-JP-NanamiNeural" => "七海 Nanami".to_string(),
            "marin" => "Marin".to_string(),
            "alloy" | "openai-alloy" => "Alloy".to_string(),
            "nova" => "Nova".to_string(),
            "shimmer" => "Shimmer".to_string(),
            "echo" => "Echo".to_string(),
            "onyx" => "Onyx".to_string(),
            "coral" => "Coral".to_string(),
            "sage" => "Sage".to_string(),
            "ash" => "Ash".to_string(),
            "ballad" => "Ballad".to_string(),
            "fable" => "Fable".to_string(),
            "verse" => "Verse".to_string(),
            "Cherry" | "cherry" | "qwen-cherry" => "芊悦 Cherry".to_string(),
            "Ethan" | "ethan" | "qwen-ethan" => "晨煦 Ethan".to_string(),
            "Serena" | "serena" => "苏瑶 Serena".to_string(),
            "Chelsie" | "chelsie" => "千雪 Chelsie".to_string(),
            "female-shaonv" => "少女".to_string(),
            "female-yujie" => "御姐".to_string(),
            "male-qn-qingse" => "青涩青年".to_string(),
            "male-qn-jingying" => "精英青年".to_string(),
            "Kore" | "kore" => "Kore".to_string(),
            "Puck" | "puck" => "Puck".to_string(),
            "Aoede" | "aoede" => "Aoede".to_string(),
            "Charon" | "charon" => "Charon".to_string(),
            "Fenrir" | "fenrir" => "Fenrir".to_string(),
            "Eve" | "eve" | "grok-eve" => "Eve".to_string(),
            "Ara" | "ara" => "Ara".to_string(),
            "Rex" | "rex" => "Rex".to_string(),
            "Sal" | "sal" => "Sal".to_string(),
            "zh_female_vv_uranus_bigtts" | "doubao-vv" => "灿灿".to_string(),
            "zh_female_shuangkuaisisi_moon_bigtts" => "爽快思思".to_string(),
            "zh_male_wennuanahu_moon_bigtts" => "温暖阿虎".to_string(),
            "Ting-Ting" | "system-tingting" => "婷婷 (macOS)".to_string(),
            "Meijia" => "美佳 (macOS)".to_string(),
            "Sin-ji" => "善怡 (macOS)".to_string(),
            other => other.to_string(),
        }
    }

    pub fn apply_json_str(raw_json: &str, core: &mut CoreState) -> Result<(), String> {
        let settings: DomainSettings =
            serde_json::from_str(raw_json).map_err(|e| format!("invalid state.json: {e}"))?;
        core.settings = settings.sanitized();
        Ok(())
    }

    pub fn load_from_path_if_exists(path: &Path, core: &mut CoreState) -> Result<bool, String> {
        if !path.is_file() {
            return Ok(false);
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::apply_json_str(&raw, core)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_legacy_state_copies_atomically_only_when_target_missing() {
        let root = std::env::temp_dir().join(format!(
            "vibebuddy-state-migration-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let legacy = root.join("Sonori/state.json");
        let target = root.join("VibeBuddy/state.json");

        // No-op when legacy does not exist.
        assert_eq!(
            StateBootstrap::migrate_legacy_state_if_needed(&target, &legacy),
            Ok(false)
        );
        assert!(!target.exists());

        // Copies atomically when legacy exists and target does not.
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let legacy_json = r#"{"schemaVersion":3,"playback":{"automaticSpeech":false}}"#;
        fs::write(&legacy, legacy_json).unwrap();
        assert_eq!(
            StateBootstrap::migrate_legacy_state_if_needed(&target, &legacy),
            Ok(true)
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), legacy_json);
        assert!(legacy.is_file(), "legacy state must remain intact for rollback");

        // No-op when target already exists (does not overwrite newer VibeBuddy state).
        let newer_json = r#"{"schemaVersion":3,"playback":{"automaticSpeech":true}}"#;
        fs::write(&target, newer_json).unwrap();
        assert_eq!(
            StateBootstrap::migrate_legacy_state_if_needed(&target, &legacy),
            Ok(false)
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), newer_json);

        let _ = fs::remove_dir_all(&root);
    }
}
