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

#[derive(Debug, Clone)]
pub struct HookInstaller {
    pub home: PathBuf,
    pub grok_home: PathBuf,
}

impl HookInstaller {
    pub const STANDARD_EVENTS: [&'static str; 2] = ["UserPromptSubmit", "Stop"];
    pub const ANTIGRAVITY_EVENTS: [&'static str; 2] = ["PreInvocation", "Stop"];
    pub const ANTIGRAVITY_GROUP: &'static str = "sonori";

    pub fn new(home: impl Into<PathBuf>, grok_home: Option<PathBuf>) -> Self {
        let home_path = home.into();
        let grok = grok_home.unwrap_or_else(|| home_path.join(".grok"));
        Self {
            home: home_path,
            grok_home: grok,
        }
    }

    pub fn script_path(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/Sonori/bin/sonori-hook.sh")
    }

    pub fn token_path(&self) -> PathBuf {
        self.home
            .join("Library/Application Support/Sonori/hook-token")
    }

    pub fn config_path_for_active(&self, platform: PlatformId) -> Option<PathBuf> {
        match platform {
            PlatformId::ClaudeCode => Some(self.home.join(".claude/settings.json")),
            PlatformId::Codex => Some(self.home.join(".codex/hooks.json")),
            PlatformId::Antigravity => Some(self.home.join(".gemini/config/hooks.json")),
            PlatformId::GrokBuild => Some(self.grok_home.join("hooks/sonori.json")),
            PlatformId::ZCode => Some(self.home.join(".zcode/cli/config.json")),
            _ => None,
        }
    }


    pub fn quoted_command(&self, platform_slug: &str) -> String {
        let escaped = self
            .script_path()
            .to_string_lossy()
            .replace('\'', "'\"'\"'");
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

    pub fn hook_entry(&self, platform: PlatformId, event: &str) -> Value {
        if platform == PlatformId::Antigravity {
            serde_json::json!({
                "type": "command",
                "command": self.command_for_event(platform, event),
                "timeout": 10
            })
        } else if platform == PlatformId::ZCode {
            serde_json::json!({
                "type": "process",
                "command": self.script_path().to_string_lossy(),
                "args": [platform.as_str()],
                "timeoutMs": 10000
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
        if platform == PlatformId::ZCode {
            let is_proc = obj.get("type").and_then(Value::as_str) == Some("process");
            let cmd_ok = obj.get("command").and_then(Value::as_str)
                == Some(self.script_path().to_string_lossy().as_ref());
            let args_ok = obj
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.len() == 1 && a[0].as_str() == Some(platform.as_str()))
                .unwrap_or(false);
            is_proc && cmd_ok && args_ok
        } else {
            obj.get("type").and_then(Value::as_str) == Some("command")
                && obj.get("command").and_then(Value::as_str)
                    == Some(&self.command_for_event(platform, event))
        }
    }


    fn owns_group(&self, platform: PlatformId, group: &Value, event: &str) -> bool {
        if platform == PlatformId::Antigravity {
            return self.is_entry(platform, group, event);
        }
        group
            .as_object()
            .and_then(|g| g.get("hooks"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .any(|h| self.is_entry(platform, h, event))
            })
            .unwrap_or(false)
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
        let Some(hooks_obj) = obj.get(container_key).and_then(Value::as_object) else {
            return Vec::new();
        };
        let events_obj = if platform == PlatformId::ZCode {
            let Some(ev) = hooks_obj.get("events").and_then(Value::as_object) else {
                return Vec::new();
            };
            ev
        } else {
            hooks_obj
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
        !installed.is_empty() && installed.len() < events.len()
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
        self.write_forwarder_script(forwarder_script)?;

        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let mut hooks_map = root_obj
            .get(container_key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut changed = false;

        if platform == PlatformId::ZCode {
            if hooks_map.get("enabled").and_then(Value::as_bool) == Some(false) {
                return Err(HookInstallError::SwitchedOff);
            }
            if !hooks_map.contains_key("enabled") {
                hooks_map.insert("enabled".to_string(), Value::Bool(true));
                changed = true;
            }
        }

        let mut events_map = if platform == PlatformId::ZCode {
            hooks_map
                .get("events")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        } else {
            hooks_map.clone()
        };

        for &event in Self::events_for_platform(platform) {
            let groups = events_map
                .get(event)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            let already_owns = groups
                .iter()
                .any(|g| self.owns_group(platform, g, event));
            if already_owns {
                if groups.is_empty() {
                    events_map.remove(event);
                } else {
                    events_map.insert(event.to_string(), Value::Array(groups));
                }
                continue;
            }

            let mut updated = groups;
            let entry = self.hook_entry(platform, event);
            if platform == PlatformId::Antigravity {
                updated.push(entry);
            } else {
                updated.push(serde_json::json!({ "hooks": [entry] }));
            }
            events_map.insert(event.to_string(), Value::Array(updated));
            changed = true;
        }
        if !changed {
            return Ok(());
        }

        if platform == PlatformId::ZCode {
            hooks_map.insert("events".to_string(), Value::Object(events_map));
            root_obj.insert(container_key.to_string(), Value::Object(hooks_map));
        } else {
            root_obj.insert(container_key.to_string(), Value::Object(events_map));
        }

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
        let container_key = if platform == PlatformId::Antigravity {
            Self::ANTIGRAVITY_GROUP
        } else {
            "hooks"
        };
        let Some(mut hooks_map) = root_obj.get(container_key).and_then(Value::as_object).cloned()
        else {
            return Ok(());
        };
        let mut events_map = if platform == PlatformId::ZCode {
            hooks_map
                .get("events")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        } else {
            hooks_map.clone()
        };

        let mut changed = false;
        for &event in Self::events_for_platform(platform) {
            let Some(groups) = events_map.get(event).and_then(Value::as_array) else {
                continue;
            };
            if !groups.iter().any(|g| self.owns_group(platform, g, event)) {
                continue;
            }
            let kept: Vec<Value> = if platform == PlatformId::Antigravity {
                groups
                    .iter()
                    .filter(|g| !self.is_entry(platform, g, event))
                    .cloned()
                    .collect()
            } else {
                groups
                    .iter()
                    .filter_map(|group| {
                        let Some(mut gobj) = group.as_object().cloned() else {
                            return Some(group.clone());
                        };
                        if !self.owns_group(platform, group, event) {
                            return Some(group.clone());
                        }
                        let rest: Vec<Value> = gobj
                            .get("hooks")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter(|h| !self.is_entry(platform, h, event))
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
            };
            if kept.is_empty() {
                events_map.remove(event);
            } else {
                events_map.insert(event.to_string(), Value::Array(kept));
            }
            changed = true;
        }

        if !changed {
            return Ok(());
        }

        if platform == PlatformId::ZCode {
            if events_map.is_empty() {
                hooks_map.remove("events");
            } else {
                hooks_map.insert("events".to_string(), Value::Object(events_map));
            }
            if hooks_map.is_empty() {
                root_obj.remove(container_key);
            } else {
                root_obj.insert(container_key.to_string(), Value::Object(hooks_map));
            }
        } else if events_map.is_empty()
            || (platform == PlatformId::Antigravity
                && events_map.keys().all(|k| k == "enabled"))
        {
            root_obj.remove(container_key);
        } else {
            root_obj.insert(container_key.to_string(), Value::Object(events_map));
        }

        self.write_json_checked(&path, &root_obj, Some(&orig))
    }


    fn check_no_symlinks(&self, target: &Path) -> Result<(), HookInstallError> {
        let base = if target.starts_with(&self.grok_home) && !target.starts_with(&self.home) {
            &self.grok_home
        } else {
            &self.home
        };
        if has_symlink_component(base, target)
            || has_symlink_component(&self.home, &self.script_path())
        {
            return Err(HookInstallError::Symlink);
        }
        Ok(())
    }

    fn read_json_file(&self, path: &Path) -> Result<(Map<String, Value>, Option<Vec<u8>>), HookInstallError> {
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
