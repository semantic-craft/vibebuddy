use serde::{Deserialize, Serialize};
use std::fmt;

pub const SONORI_BUILD_NUMBER: &str = "39";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SemanticVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemanticVersion {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let s = trimmed.strip_prefix('v').or_else(|| trimmed.strip_prefix('V')).unwrap_or(trimmed);
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("invalid semantic version '{}': expected 3 segments", raw));
        }
        for (idx, p) in parts.iter().enumerate() {
            if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) {
                return Err(format!("invalid semantic version '{}': segment {} is not purely numeric", raw, idx));
            }
        }
        let major = parts[0].parse::<u32>().map_err(|e| e.to_string())?;
        let minor = parts[1].parse::<u32>().map_err(|e| e.to_string())?;
        let patch = parts[2].parse::<u32>().map_err(|e| e.to_string())?;
        Ok(Self { major, minor, patch })
    }
}

impl fmt::Display for SemanticVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl PartialOrd for SemanticVersion {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemanticVersion {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
    }
}

impl Serialize for SemanticVersion {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for SemanticVersion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallChannel {
    DeveloperIdRelease,
    LocalDevelopment,
    AdHocOrPreview,
    IsolatedQa,
}

impl InstallChannel {
    pub fn title(&self) -> &'static str {
        match self {
            Self::DeveloperIdRelease => "Developer ID 公证发行版",
            Self::LocalDevelopment => "Apple Development 本地开发构建",
            Self::AdHocOrPreview => "未安装预览构建",
            Self::IsolatedQa => "隔离验收实例",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum InstallEligibility {
    Eligible {
        channel: InstallChannel,
        install_path: String,
    },
    IneligibleIsolatedQa,
    IneligibleUninstalledLocation {
        current_path: String,
    },
    IneligibleDualDailyInstall {
        current_path: String,
        conflicting_path: String,
    },
    IneligibleLocalDevelopmentSignature {
        install_path: String,
    },
    IneligibleAdHocSignature {
        install_path: String,
    },
    IneligibleReadOnlyVolume {
        install_path: String,
    },
}

impl InstallEligibility {
    pub fn is_in_app_install_eligible(&self) -> bool {
        matches!(self, Self::Eligible { .. })
    }

    pub fn allows_network_check(&self) -> bool {
        !matches!(self, Self::IneligibleIsolatedQa)
    }

    pub fn status_label(&self) -> &'static str {
        match self {
            Self::Eligible { .. } => "支持应用内更新",
            Self::IneligibleIsolatedQa => "隔离验收模式",
            Self::IneligibleUninstalledLocation { .. } => "未安装在标准位置",
            Self::IneligibleDualDailyInstall { .. } => "存在冲突的日常安装",
            Self::IneligibleLocalDevelopmentSignature { .. } => "本地开发签名",
            Self::IneligibleAdHocSignature { .. } => "非公证发行签名",
            Self::IneligibleReadOnlyVolume { .. } => "当前安装目录只读或无写入权限",
        }
    }

    pub fn detail_explanation(&self) -> String {
        match self {
            Self::Eligible { install_path, .. } => {
                format!("当前安装位于 {}，具备应用内自动替换与钥匙串静默继承资格。", install_path)
            }
            Self::IneligibleIsolatedQa => {
                "当前正在隔离验收实例中运行，已禁用所有自动联网与应用内原地替换。".to_string()
            }
            Self::IneligibleUninstalledLocation { current_path } => {
                format!(
                    "当前正在临时或预览路径运行（{}）。原地自动替换仅允许安装在 /Applications 或 ~/Applications 下的发行版本。",
                    current_path
                )
            }
            Self::IneligibleDualDailyInstall { current_path, conflicting_path } => {
                format!(
                    "检测到多处日常安装：当前运行于 {}，但同时存在 {}。为防止 LaunchServices 注册紊乱，请先清理多余副本。",
                    current_path, conflicting_path
                )
            }
            Self::IneligibleLocalDevelopmentSignature { install_path } => {
                format!(
                    "当前安装（{}）为 Apple Development 本地开发签名。若直接替换为 Developer ID 发行版，macOS 安全子系统会使钥匙串访问权限失效并频繁弹窗。请使用 build-app.sh 或手动重装。",
                    install_path
                )
            }
            Self::IneligibleAdHocSignature { install_path } => {
                format!(
                    "当前安装（{}）非 Developer ID 签名。为保障系统安全与钥匙串凭据稳定，已禁止自动原地替换。",
                    install_path
                )
            }
            Self::IneligibleReadOnlyVolume { install_path } => {
                format!(
                    "当前安装（{}）位于只读宗卷或当前用户无写入权限的目录中，已禁用原地自动替换。请手动下载安装包更新。",
                    install_path
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub byte_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate {
        checked_at_secs: i64,
        latest_version: String,
    },
    UpdateAvailable {
        checked_at_secs: i64,
        target_version: String,
        published_at: Option<String>,
        release_notes: String,
        release_url: String,
        archive_asset: ReleaseAssetInfo,
        checksum_asset: ReleaseAssetInfo,
    },
    Downloading {
        target_version: String,
    },
    Verifying {
        target_version: String,
    },
    ReadyToInstall {
        target_version: String,
        staged_bundle_path: String,
        release_notes: String,
        release_url: String,
    },
    Installing {
        target_version: String,
    },
    Failed {
        message: String,
        retryable: bool,
        occurred_at_secs: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSnapshotState {
    pub auto_check_enabled: bool,
    pub eligibility: InstallEligibility,
    pub channel: InstallChannel,
    pub current_version: String,
    pub current_build: String,
    pub current_architecture: String,
    pub bundle_path: String,
    pub phase: UpdatePhase,
    pub last_checked_secs: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutSettingsSnapshot {
    pub app_name: String,
    pub tagline: String,
    pub copyright: String,
    pub version: String,
    pub build: String,
    pub architecture: String,
    pub minimum_system_version: String,
    pub repo_url: String,
    pub releases_url: String,
    pub license_spdx: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license_text: Option<String>,
    pub update: UpdateSnapshotState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_ordering() {
        let v1 = SemanticVersion::parse("0.17.0").expect("valid 0.17.0");
        let v2 = SemanticVersion::parse("v0.18.0").expect("valid v0.18.0");
        let v3 = SemanticVersion::parse("V0.18.1").expect("valid V0.18.1");
        assert!(v1 < v2);
        assert!(v2 < v3);
        assert_eq!(v2.to_string(), "0.18.0");

        assert!(SemanticVersion::parse("0.18.0-beta").is_err());
        assert!(SemanticVersion::parse("0.18").is_err());
        assert!(SemanticVersion::parse("0.18.0.1").is_err());
    }

    #[test]
    fn eligibility_and_phase_serde() {
        let elig = InstallEligibility::Eligible {
            channel: InstallChannel::DeveloperIdRelease,
            install_path: "/Applications/Sonori.app".to_string(),
        };
        assert!(elig.is_in_app_install_eligible());
        assert!(elig.allows_network_check());

        let json = serde_json::to_string(&elig).expect("serialize elig");
        assert!(json.contains("\"status\":\"eligible\""));
        assert!(json.contains("\"installPath\":\"/Applications/Sonori.app\""));

        let de: InstallEligibility = serde_json::from_str(&json).expect("deserialize elig");
        assert_eq!(elig, de);

        let phase = UpdatePhase::UpToDate {
            checked_at_secs: 100,
            latest_version: "0.18.0".to_string(),
        };
        let p_json = serde_json::to_string(&phase).expect("serialize phase");
        assert!(p_json.contains("\"phase\":\"upToDate\""));
        let p_de: UpdatePhase = serde_json::from_str(&p_json).expect("deserialize phase");
        assert_eq!(phase, p_de);
    }
}
