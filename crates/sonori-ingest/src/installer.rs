use crate::types::{has_symlink_component, PlatformId};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HookInstallError {
    UnreadableSettings,
    Symlink,
    ChangedConcurrently,
    UnsupportedPlatform,
    SwitchedOff,
    IoError,
}

type RawJsonState = (Map<String, Value>, Option<Vec<u8>>);

#[derive(Debug, Clone)]
pub struct HookInstaller {
    pub home: PathBuf,
}

impl HookInstaller {
    pub const STANDARD_EVENTS: [&'static str; 1] = ["Stop"];
    pub const ANTIGRAVITY_EVENTS: [&'static str; 1] = ["Stop"];
    pub const LEGACY_OPENING_EVENTS: [&'static str; 2] = ["UserPromptSubmit", "PreInvocation"];
    pub const ANTIGRAVITY_GROUP: &'static str = "vibebuddy";
    pub const LEGACY_ANTIGRAVITY_GROUP: &'static str = "sonori";

    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    pub fn script_path(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/VibeBuddy/bin/vibebuddy-hook.sh")
    }

    pub fn legacy_script_path(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/Sonori/bin/sonori-hook.sh")
    }

    pub fn token_path(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/VibeBuddy/hook-token")
    }

    pub fn config_path_for_active(&self, platform: PlatformId) -> Option<PathBuf> {
        match platform {
            PlatformId::Codex => Some(self.home.join(".codex/hooks.json")),
            PlatformId::DeepSeekHarness => Some(self.home.join(".dsh/hooks.json")),
            PlatformId::Antigravity => Some(self.home.join(".gemini/config/hooks.json")),
            _ => None,
        }
    }


    pub fn quoted_command(&self, platform_slug: &str) -> String {
        Self::quote_script_command(&self.script_path(), platform_slug)
    }

    pub fn legacy_quoted_command(&self, platform_slug: &str) -> String {
        Self::quote_script_command(&self.legacy_script_path(), platform_slug)
    }

    fn quote_script_command(script: &Path, platform_slug: &str) -> String {
        let escaped = script.to_string_lossy().replace('\'', "'\"'\"'");
        format!("'{escaped}' {platform_slug}")
    }

    pub fn command_for_event(&self, platform: PlatformId, event: &str) -> String {
        let base = self.quoted_command(platform.as_str());
        if platform == PlatformId::Antigravity {
            format!("{base} {event}")
        } else {
            base
        }
    }

    pub fn legacy_command_for_event(&self, platform: PlatformId, event: &str) -> String {
        let base = self.legacy_quoted_command(platform.as_str());
        if platform == PlatformId::Antigravity {
            format!("{base} {event}")
        } else {
            base
        }
    }

    pub fn hook_entry(&self, platform: PlatformId, event: &str) -> Value {
        if platform == PlatformId::Antigravity {
            serde_json::json!({
                "type": "command",
                "command": self.command_for_event(platform, event),
                "timeout": 10
            })
        } else {
            serde_json::json!({
                "type": "command",
                "command": self.command_for_event(platform, event)
            })
        }
    }

    fn events_for_platform(platform: PlatformId) -> &'static [&'static str] {
        if platform == PlatformId::Antigravity {
            &Self::ANTIGRAVITY_EVENTS
        } else {
            &Self::STANDARD_EVENTS
        }
    }

    fn is_entry(&self, platform: PlatformId, val: &Value, event: &str) -> bool {
        let Some(obj) = val.as_object() else {
            return false;
        };
        obj.get("type").and_then(Value::as_str) == Some("command")
            && obj.get("command").and_then(Value::as_str)
                == Some(&self.command_for_event(platform, event))
    }

    fn is_legacy_entry(&self, platform: PlatformId, val: &Value, event: &str) -> bool {
        let Some(obj) = val.as_object() else {
            return false;
        };
        if obj.get("type").and_then(Value::as_str) != Some("command") {
            return false;
        }
        let Some(cmd) = obj.get("command").and_then(Value::as_str) else {
            return false;
        };
        cmd == self.legacy_command_for_event(platform, event)
            || cmd.contains("/Library/Application Support/Sonori/bin/sonori-hook.sh")
    }

    fn matches_entry(
        &self,
        platform: PlatformId,
        val: &Value,
        event: &str,
        include_legacy: bool,
    ) -> bool {
        self.is_entry(platform, val, event)
            || (include_legacy && self.is_legacy_entry(platform, val, event))
    }

    fn owns_group_matching(
        &self,
        platform: PlatformId,
        group: &Value,
        event: &str,
        include_legacy: bool,
    ) -> bool {
        if platform == PlatformId::Antigravity {
            return self.matches_entry(platform, group, event, include_legacy);
        }
        group
            .as_object()
            .and_then(|g| g.get("hooks"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .any(|h| self.matches_entry(platform, h, event, include_legacy))
            })
            .unwrap_or(false)
    }

    fn owns_group(&self, platform: PlatformId, group: &Value, event: &str) -> bool {
        self.owns_group_matching(platform, group, event, false)
    }

    fn owns_legacy_group(&self, platform: PlatformId, group: &Value, event: &str) -> bool {
        if platform == PlatformId::Antigravity {
            return self.is_legacy_entry(platform, group, event);
        }
        group
            .as_object()
            .and_then(|g| g.get("hooks"))
            .and_then(Value::as_array)
            .map(|arr| arr.iter().any(|h| self.is_legacy_entry(platform, h, event)))
            .unwrap_or(false)
    }

    fn has_legacy_installed(&self, platform: PlatformId) -> bool {
        let Some(path) = self.config_path_for_active(platform) else {
            return false;
        };
        let Ok((obj, _)) = self.read_json_file(&path) else {
            return false;
        };
        let container_key = if platform == PlatformId::Antigravity {
            Self::LEGACY_ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let Some(events_obj) = obj.get(container_key).and_then(Value::as_object) else {
            return false;
        };
        Self::events_for_platform(platform)
            .iter()
            .chain(Self::LEGACY_OPENING_EVENTS.iter())
            .any(|&ev| {
                events_obj
                    .get(ev)
                    .and_then(Value::as_array)
                    .map(|groups| groups.iter().any(|g| self.owns_legacy_group(platform, g, ev)))
                    .unwrap_or(false)
            })
    }

    pub fn installed_events(&self, platform: PlatformId) -> Vec<&'static str> {
        let Some(path) = self.config_path_for_active(platform) else {
            return Vec::new();
        };
        let Ok((obj, _)) = self.read_json_file(&path) else {
            return Vec::new();
        };
        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let Some(events_obj) = obj.get(container_key).and_then(Value::as_object) else {
            return Vec::new();
        };
        Self::events_for_platform(platform)
            .iter()
            .copied()
            .filter(|&ev| {
                events_obj
                    .get(ev)
                    .and_then(Value::as_array)
                    .map(|groups| groups.iter().any(|g| self.owns_group(platform, g, ev)))
                    .unwrap_or(false)
            })
            .collect()
    }

    pub fn is_installed(&self, platform: PlatformId) -> bool {
        let events = Self::events_for_platform(platform);
        !events.is_empty() && self.installed_events(platform).len() == events.len()
    }

    pub fn needs_upgrade(&self, platform: PlatformId) -> bool {
        let installed = self.installed_events(platform);
        let events = Self::events_for_platform(platform);
        (!installed.is_empty() && installed.len() < events.len())
            || (installed.is_empty() && self.has_legacy_installed(platform))
    }

    fn strip_legacy_antigravity_group(&self, root_obj: &mut Map<String, Value>) -> bool {
        let Some(mut legacy_map) = root_obj
            .get(Self::LEGACY_ANTIGRAVITY_GROUP)
            .and_then(Value::as_object)
            .cloned()
        else {
            return false;
        };
        let mut changed = false;
        for &event in Self::ANTIGRAVITY_EVENTS
            .iter()
            .chain(Self::LEGACY_OPENING_EVENTS.iter())
        {
            let Some(groups) = legacy_map.get(event).and_then(Value::as_array) else {
                continue;
            };
            if !groups
                .iter()
                .any(|g| self.owns_legacy_group(PlatformId::Antigravity, g, event))
            {
                continue;
            }
            let kept =
                self.remove_legacy_only_from_groups(PlatformId::Antigravity, groups, event);
            if kept.is_empty() {
                legacy_map.remove(event);
            } else {
                legacy_map.insert(event.to_string(), Value::Array(kept));
            }
            changed = true;
        }
        if !changed {
            return false;
        }
        if legacy_map.is_empty() || legacy_map.keys().all(|k| k == "enabled") {
            root_obj.remove(Self::LEGACY_ANTIGRAVITY_GROUP);
        } else {
            root_obj.insert(
                Self::LEGACY_ANTIGRAVITY_GROUP.to_string(),
                Value::Object(legacy_map),
            );
        }
        true
    }

    pub fn install(
        &self,
        platform: PlatformId,
        forwarder_script: &[u8],
    ) -> Result<(), HookInstallError> {
        let path = self
            .config_path_for_active(platform)
            .ok_or(HookInstallError::UnsupportedPlatform)?;
        self.check_no_symlinks(&path)?;
        let (mut root_obj, original_bytes) = self.read_json_file(&path)?;
        self.ensure_token_file()?;
        self.write_forwarder_script(forwarder_script)?;

        let mut changed = false;
        if platform == PlatformId::Antigravity && self.strip_legacy_antigravity_group(&mut root_obj)
        {
            changed = true;
        }

        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let mut events_map = root_obj
            .get(container_key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        for &legacy_event in &Self::LEGACY_OPENING_EVENTS {
            if let Some(groups) = events_map.get(legacy_event).and_then(Value::as_array) {
                if groups
                    .iter()
                    .any(|g| self.owns_group_matching(platform, g, legacy_event, true))
                {
                    let kept =
                        self.remove_owned_from_groups_matching(platform, groups, legacy_event, true);
                    if kept.is_empty() {
                        events_map.remove(legacy_event);
                    } else {
                        events_map.insert(legacy_event.to_string(), Value::Array(kept));
                    }
                    changed = true;
                }
            }
        }

        for &event in Self::events_for_platform(platform) {
            let mut groups = events_map
                .get(event)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            if groups
                .iter()
                .any(|g| self.owns_legacy_group(platform, g, event))
            {
                groups = self.remove_legacy_only_from_groups(platform, &groups, event);
                changed = true;
            }

            let already_owns = groups.iter().any(|g| self.owns_group(platform, g, event));
            if already_owns {
                if groups.is_empty() {
                    events_map.remove(event);
                } else {
                    events_map.insert(event.to_string(), Value::Array(groups));
                }
                continue;
            }

            let entry = self.hook_entry(platform, event);
            if platform == PlatformId::Antigravity {
                groups.push(entry);
            } else {
                groups.push(serde_json::json!({ "hooks": [entry] }));
            }
            events_map.insert(event.to_string(), Value::Array(groups));
            changed = true;
        }
        if !changed {
            return Ok(());
        }

        root_obj.insert(container_key.to_string(), Value::Object(events_map));

        self.write_json_checked(&path, &root_obj, original_bytes.as_deref())
    }

    pub fn uninstall(&self, platform: PlatformId) -> Result<(), HookInstallError> {
        let path = self
            .config_path_for_active(platform)
            .ok_or(HookInstallError::UnsupportedPlatform)?;
        self.check_no_symlinks(&path)?;
        let (mut root_obj, original_bytes) = self.read_json_file(&path)?;
        let Some(orig) = original_bytes else {
            return Ok(());
        };
        let mut changed = false;
        if platform == PlatformId::Antigravity && self.strip_legacy_antigravity_group(&mut root_obj)
        {
            changed = true;
        }

        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        if let Some(mut events_map) = root_obj
            .get(container_key)
            .and_then(Value::as_object)
            .cloned()
        {
            let mut container_changed = false;
            for &event in Self::events_for_platform(platform)
                .iter()
                .chain(Self::LEGACY_OPENING_EVENTS.iter())
            {
                let Some(groups) = events_map.get(event).and_then(Value::as_array) else {
                    continue;
                };
                if !groups
                    .iter()
                    .any(|g| self.owns_group_matching(platform, g, event, true))
                {
                    continue;
                }
                let kept = self.remove_owned_from_groups_matching(platform, groups, event, true);
                if kept.is_empty() {
                    events_map.remove(event);
                } else {
                    events_map.insert(event.to_string(), Value::Array(kept));
                }
                container_changed = true;
            }
            if container_changed {
                if events_map.is_empty()
                    || (platform == PlatformId::Antigravity
                        && events_map.keys().all(|k| k == "enabled"))
                {
                    root_obj.remove(container_key);
                } else {
                    root_obj.insert(container_key.to_string(), Value::Object(events_map));
                }
                changed = true;
            }
        }

        if !changed {
            return Ok(());
        }

        self.write_json_checked(&path, &root_obj, Some(&orig))
    }

    fn remove_legacy_only_from_groups(
        &self,
        platform: PlatformId,
        groups: &[Value],
        event: &str,
    ) -> Vec<Value> {
        if platform == PlatformId::Antigravity {
            groups
                .iter()
                .filter(|g| !self.is_legacy_entry(platform, g, event))
                .cloned()
                .collect()
        } else {
            groups
                .iter()
                .filter_map(|group| {
                    let Some(mut gobj) = group.as_object().cloned() else {
                        return Some(group.clone());
                    };
                    if !self.owns_legacy_group(platform, group, event) {
                        return Some(group.clone());
                    }
                    let rest: Vec<Value> = gobj
                        .get("hooks")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter(|h| !self.is_legacy_entry(platform, h, event))
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    gobj.insert("hooks".to_string(), Value::Array(rest.clone()));
                    let only_hooks_or_matcher =
                        gobj.keys().all(|k| k == "hooks" || k == "matcher");
                    if rest.is_empty() && only_hooks_or_matcher {
                        None
                    } else {
                        Some(Value::Object(gobj))
                    }
                })
                .collect()
        }
    }

    fn remove_owned_from_groups_matching(
        &self,
        platform: PlatformId,
        groups: &[Value],
        event: &str,
        include_legacy: bool,
    ) -> Vec<Value> {
        if platform == PlatformId::Antigravity {
            groups
                .iter()
                .filter(|g| !self.matches_entry(platform, g, event, include_legacy))
                .cloned()
                .collect()
        } else {
            groups
                .iter()
                .filter_map(|group| {
                    let Some(mut gobj) = group.as_object().cloned() else {
                        return Some(group.clone());
                    };
                    if !self.owns_group_matching(platform, group, event, include_legacy) {
                        return Some(group.clone());
                    }
                    let rest: Vec<Value> = gobj
                        .get("hooks")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter(|h| !self.matches_entry(platform, h, event, include_legacy))
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    gobj.insert("hooks".to_string(), Value::Array(rest.clone()));
                    let only_hooks_or_matcher =
                        gobj.keys().all(|k| k == "hooks" || k == "matcher");
                    if rest.is_empty() && only_hooks_or_matcher {
                        None
                    } else {
                        Some(Value::Object(gobj))
                    }
                })
                .collect()
        }
    }


    fn check_no_symlinks(&self, target: &Path) -> Result<(), HookInstallError> {
        if has_symlink_component(&self.home, target)
            || has_symlink_component(&self.home, &self.script_path())
        {
            return Err(HookInstallError::Symlink);
        }
        Ok(())
    }

    fn read_json_file(&self, path: &Path) -> Result<RawJsonState, HookInstallError> {
        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(HookInstallError::Symlink);
            }
        } else {
            return Ok((Map::new(), None));
        }
        let data = fs::read(path).map_err(|_| HookInstallError::UnreadableSettings)?;
        if data.iter().all(|&b| matches!(b, b'\t' | b'\n' | b'\r' | b' ')) {
            return Ok((Map::new(), Some(data)));
        }
        let val: Value =
            serde_json::from_slice(&data).map_err(|_| HookInstallError::UnreadableSettings)?;
        let obj = val
            .as_object()
            .cloned()
            .ok_or(HookInstallError::UnreadableSettings)?;
        Ok((obj, Some(data)))
    }

    fn ensure_token_file(&self) -> Result<(), HookInstallError> {
        let token = self.token_path();
        if has_symlink_component(&self.home, &token) {
            return Err(HookInstallError::Symlink);
        }
        if let Ok(meta) = fs::symlink_metadata(&token) {
            if meta.file_type().is_symlink() {
                return Err(HookInstallError::Symlink);
            }
            if meta.is_file() && meta.len() >= 32 {
                return Ok(());
            }
        }
        let Some(parent) = token.parent() else {
            return Err(HookInstallError::IoError);
        };
        fs::create_dir_all(parent).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|_| HookInstallError::IoError)?;
        use std::io::Read;
        let mut buf = [0u8; 32];
        fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut buf))
            .map_err(|_| HookInstallError::IoError)?;
        let hex: String = buf.iter().map(|b| format!("{b:02x}")).collect();
        fs::write(&token, hex.as_bytes()).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(&token, fs::Permissions::from_mode(0o600))
            .map_err(|_| HookInstallError::IoError)?;
        Ok(())
    }

    fn write_forwarder_script(&self, forwarder: &[u8]) -> Result<(), HookInstallError> {
        let script = self.script_path();
        if has_symlink_component(&self.home, &script) {
            return Err(HookInstallError::Symlink);
        }
        let Some(parent) = script.parent() else {
            return Err(HookInstallError::IoError);
        };
        fs::create_dir_all(parent).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|_| HookInstallError::IoError)?;
        if let Ok(meta) = fs::symlink_metadata(&script) {
            if meta.file_type().is_symlink() {
                return Err(HookInstallError::Symlink);
            }
        }
        let current = fs::read(&script).ok();
        if current.as_deref() != Some(forwarder) {
            fs::write(&script, forwarder).map_err(|_| HookInstallError::IoError)?;
        }
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700))
            .map_err(|_| HookInstallError::IoError)?;
        Ok(())
    }

    fn write_backup(&self, path: &Path, raw: &[u8]) -> Result<PathBuf, HookInstallError> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let bak_name = format!(
            "{}.bak.sonori-{nanos}",
            path.file_name().and_then(|s| s.to_str()).unwrap_or("config")
        );
        let bak_path = path.with_file_name(bak_name);
        fs::write(&bak_path, raw).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(&bak_path, fs::Permissions::from_mode(0o600))
            .map_err(|_| HookInstallError::IoError)?;
        Ok(bak_path)
    }

    fn write_json_checked(
        &self,
        path: &Path,
        obj: &Map<String, Value>,
        original: Option<&[u8]>,
    ) -> Result<(), HookInstallError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|_| HookInstallError::IoError)?;
        }
        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(HookInstallError::Symlink);
            }
        }
        let current = fs::read(path).ok();
        if current.as_deref() != original {
            return Err(HookInstallError::ChangedConcurrently);
        }
        let mut encoded =
            serde_json::to_vec_pretty(&Value::Object(obj.clone())).map_err(|_| HookInstallError::IoError)?;
        encoded.push(b'\n');
        if current.as_deref() == Some(encoded.as_slice()) {
            return Ok(());
        }
        if let Some(orig) = original {
            self.write_backup(path, orig)?;
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_path = path.with_file_name(format!(".sonori-tmp-{nanos}"));
        fs::write(&tmp_path, &encoded).map_err(|_| HookInstallError::IoError)?;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))
            .map_err(|_| HookInstallError::IoError)?;
        let current_after = fs::read(path).ok();
        if current_after.as_deref() != original {
            let _ = fs::remove_file(&tmp_path);
            return Err(HookInstallError::ChangedConcurrently);
        }
        fs::rename(&tmp_path, path).map_err(|_| HookInstallError::IoError)?;
        Ok(())
    }
}
