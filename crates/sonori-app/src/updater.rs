#[path = "updater_bundle.rs"]
mod updater_bundle;
pub use updater_bundle::*;

use sonori_contract::{
    InstallChannel, ReleaseAssetInfo, SemanticVersion, UpdatePhase,
    UpdateSnapshotState, SONORI_BUILD_NUMBER,
};
use sonori_macos_sys::MacosHttpClient;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const GITHUB_API_URL: &str = "https://api.github.com/repos/semantic-craft/sonori/releases/latest";
const GITHUB_DOWNLOAD_PREFIX: &str = "https://github.com/semantic-craft/sonori/releases/download/";
const MAX_REDIRECT_HOPS: usize = 5;
const MAX_JSON_BYTES: usize = 512 * 1024;
const MAX_ZIP_BYTES: usize = 200 * 1024 * 1024;

const STATIC_SWAP_SCRIPT: &str = r#"
pid="$1"; dest="$2"; candidate="$3"; stage_dir="$4"; lock_file="$5"
LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
i=0
while [ $i -lt 150 ]; do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
    i=$((i + 1))
done
if kill -0 "$pid" 2>/dev/null; then
    "$LSREGISTER" -u "$candidate" 2>/dev/null || true
    rm -rf "$stage_dir"
    exit 1
fi

/usr/bin/lockf -t 10 "$lock_file" /bin/sh -c '
    dest="$1"; candidate="$2"; stage_dir="$3"
    LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
    prev="$stage_dir/previous.bundle"
    if [ -e "$dest" ]; then
        mv "$dest" "$prev" || {
            "$LSREGISTER" -u "$candidate" 2>/dev/null || true
            rm -rf "$stage_dir"
            exit 1
        }
    fi
    if ! mv "$candidate" "$dest"; then
        if [ -e "$prev" ]; then
            if ! mv "$prev" "$dest"; then
                mv "$prev" "$dest.rollback-failed" 2>/dev/null || true
            fi
        fi
        "$LSREGISTER" -u "$candidate" 2>/dev/null || true
        exit 1
    fi
    "$LSREGISTER" -u "$candidate" 2>/dev/null || true
    "$LSREGISTER" -u "$prev" 2>/dev/null || true
    rm -rf "$stage_dir"
    "$LSREGISTER" -f "$dest" 2>/dev/null || true
' -- "$dest" "$candidate" "$stage_dir" || {
    "$LSREGISTER" -u "$candidate" 2>/dev/null || true
    rm -rf "$stage_dir"
    exit 1
}

/usr/bin/open "$dest"
"#;

struct TempDirGuard {
    path: PathBuf,
    active: bool,
}

impl TempDirGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

pub(crate) fn cleanup_staged_bundle(staged_bundle_path: &Path) {
    for ancestor in staged_bundle_path.ancestors() {
        let is_stage_dir = ancestor
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.starts_with("stage-"))
            .unwrap_or(false);
        if is_stage_dir {
            if let Some(parent) = ancestor.parent() {
                let is_sonori_update_parent = parent
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.starts_with("sonori-update-"))
                    .unwrap_or(false);
                if is_sonori_update_parent {
                    let _ = fs::remove_dir_all(ancestor);
                    let _ = fs::remove_dir(parent);
                    break;
                }
            }
        }
    }
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

pub(crate) fn reap_dead_pid_stages_in(temp_base: &Path) {
    let uid = unsafe { updater_bundle::getuid() };
    let user_tmp = temp_base.join(format!("sonori-update-{}", uid));
    if let Ok(entries) = fs::read_dir(&user_tmp) {
        let current_pid = std::process::id() as i32;
        for entry in entries.flatten() {
            let entry_path = entry.path();
            let file_name = match entry_path.file_name().and_then(|n| n.to_str()) {
                Some(s) => s,
                None => continue,
            };
            if !file_name.starts_with("stage-") {
                continue;
            }
            let mut parts = file_name.split('-');
            let _ = parts.next();
            let pid: i32 = match parts.next().and_then(|p| p.parse().ok()) {
                Some(p) => p,
                None => continue,
            };
            if pid > 0 && pid != current_pid {
                let ret = unsafe { kill(pid, 0) };
                if ret < 0 && std::io::Error::last_os_error().raw_os_error() == Some(3) {
                    let _ = fs::remove_dir_all(&entry_path);
                }
            }
        }
    }
    let _ = fs::remove_dir(&user_tmp);
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_dir_all(&self.path);
            if let Some(parent) = self.path.parent() {
                if parent
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.starts_with("sonori-update-"))
                    .unwrap_or(false)
                {
                    let _ = fs::remove_dir(parent);
                    if let Some(grandparent) = parent.parent() {
                        reap_dead_pid_stages_in(grandparent);
                    }
                }
            }
        }
    }
}

pub trait UpdateTransport: Send + Sync {
    fn fetch(&self, url: &str, accept: &str, max_bytes: usize, should_stop: &dyn Fn() -> bool) -> Result<(u16, Vec<u8>), String>;
}

pub struct SafeHttpsTransport;

impl SafeHttpsTransport {
    pub fn validate_url(url: &str) -> Result<(String, String), String> {
        if !url.starts_with("https://") {
            return Err(format!("不安全的 URL 协议：'{}'，仅允许使用 https://", url));
        }
        if url.contains('#') {
            return Err("URL 包含非法片段字符 '#'".to_string());
        }
        let rest = &url["https://".len()..];
        let end = rest.find('/').or_else(|| rest.find('?')).unwrap_or(rest.len());
        let host_port = &rest[..end];

        if host_port.contains('@') || host_port.contains('#') || host_port.chars().any(|c| c.is_whitespace()) {
            return Err("URL 主机部分包含非法字符（'@'、'#' 或空白字符）".to_string());
        }

        let parts: Vec<&str> = host_port.split(':').collect();
        let raw_host = match parts.len() {
            1 => parts[0],
            2 => {
                if parts[1] != "443" {
                    return Err(format!("不支持的端口 '{}'：仅允许 443 端口", parts[1]));
                }
                parts[0]
            }
            _ => return Err("URL 包含多个端口冒号".to_string()),
        };

        let mut host = raw_host.to_ascii_lowercase();
        if host.ends_with('.') {
            host.pop();
        }

        match host.as_str() {
            "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com" => Ok((host, url.to_string())),
            _ => Err(format!("域名 '{}' 不在 GitHub 官方发行版白名单中", host)),
        }
    }

    pub fn resolve_redirect(current_host: &str, location: &str) -> Result<String, String> {
        let trimmed = location.trim();
        if trimmed.starts_with("//") {
            return Err("禁止协议相对重定向 (//)".to_string());
        }
        let target = if trimmed.starts_with('/') {
            format!("https://{}{}", current_host, trimmed)
        } else if trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            return Err(format!("无效或不安全的重定向地址：'{}'", trimmed));
        };
        Self::validate_url(&target)?;
        Ok(target)
    }
}

impl UpdateTransport for SafeHttpsTransport {
    fn fetch(&self, url: &str, accept: &str, max_bytes: usize, should_stop: &dyn Fn() -> bool) -> Result<(u16, Vec<u8>), String> {
        let mut current_url = url.to_string();
        for _ in 0..=MAX_REDIRECT_HOPS {
            if should_stop() { return Err("更新下载已被取消".to_string()); }
            let (host, _) = Self::validate_url(&current_url)?;
            let headers = [("User-Agent".to_string(), format!("Sonori/{}", env!("CARGO_PKG_VERSION"))), ("Accept".to_string(), accept.to_string())];
            let (status, resp_headers, body) = MacosHttpClient::execute_interruptible(&current_url, "GET", &headers, &[], 20.0, should_stop)?;
            if body.len() > max_bytes { return Err(format!("响应体积 {} 超过上限 {}", body.len(), max_bytes)); }
            if (200..=299).contains(&status) { return Ok((status, body)); }
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = resp_headers.get("location").or_else(|| resp_headers.get("Location")).ok_or_else(|| format!("状态码 {} 缺少重定向 Location 头", status))?;
                current_url = Self::resolve_redirect(&host, location)?;
                continue;
            }
            return Err(format!("HTTP 请求失败，状态码 {}：{}", status, String::from_utf8_lossy(&body)));
        }
        Err("重定向次数过多（超过 5 次）".to_string())
    }
}

pub struct IsolatedStubTransport;

impl UpdateTransport for IsolatedStubTransport {
    fn fetch(&self, _url: &str, _accept: &str, _max_bytes: usize, _should_stop: &dyn Fn() -> bool) -> Result<(u16, Vec<u8>), String> {
        Err("网络请求在隔离验收模式下已禁用".to_string())
    }
}

#[derive(serde::Deserialize)]
struct GhReleaseAsset { name: String, size: u64, browser_download_url: String }

#[derive(serde::Deserialize)]
struct GhReleaseResponse {
    tag_name: String,
    #[serde(default)] draft: bool,
    #[serde(default)] prerelease: bool,
    html_url: String,
    published_at: Option<String>,
    body: Option<String>,
    assets: Vec<GhReleaseAsset>,
}

pub fn parse_latest_release(body: &[u8], current_ver: SemanticVersion, now_secs: i64) -> Result<UpdatePhase, String> {
    let release: GhReleaseResponse = serde_json::from_slice(body).map_err(|e| format!("解析 GitHub 发行版响应失败：{}", e))?;
    if release.draft || release.prerelease { return Err("已跳过草稿或预发布版本".to_string()); }
    let remote_ver = SemanticVersion::parse(&release.tag_name)?;
    if remote_ver <= current_ver {
        return Ok(UpdatePhase::UpToDate { checked_at_secs: now_secs, latest_version: remote_ver.to_string() });
    }

    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
    let zip_candidates = [format!("Sonori-{}-{}-release.zip", remote_ver, arch), format!("Sonori-v{}-{}-release.zip", remote_ver, arch)];
    let archive = release.assets.iter().find(|a| zip_candidates.contains(&a.name)).ok_or_else(|| format!("未找到适用于架构 '{}' 的安装包资源", arch))?;
    let checksum_name = format!("{}.sha256", archive.name);
    let checksum = release.assets.iter().find(|a| a.name == checksum_name).ok_or_else(|| format!("未找到校验文件 '{}'", checksum_name))?;

    if !archive.browser_download_url.starts_with(GITHUB_DOWNLOAD_PREFIX) || !checksum.browser_download_url.starts_with(GITHUB_DOWNLOAD_PREFIX) {
        return Err("下载链接必须以官方 GitHub 发行版路径开头".to_string());
    }

    let mut notes = release.body.unwrap_or_default();
    if notes.len() > 8192 {
        let mut end = 8192;
        while end > 0 && !notes.is_char_boundary(end) {
            end -= 1;
        }
        notes.truncate(end);
    }

    Ok(UpdatePhase::UpdateAvailable {
        checked_at_secs: now_secs,
        target_version: remote_ver.to_string(),
        published_at: release.published_at,
        release_notes: notes,
        release_url: release.html_url,
        archive_asset: ReleaseAssetInfo { name: archive.name.clone(), download_url: archive.browser_download_url.clone(), byte_size: archive.size },
        checksum_asset: ReleaseAssetInfo { name: checksum.name.clone(), download_url: checksum.browser_download_url.clone(), byte_size: checksum.size },
    })
}

pub fn parse_sha256_content(bytes: &[u8]) -> Result<String, String> {
    let token = String::from_utf8_lossy(bytes).split_whitespace().next().ok_or("校验文件内容为空")?.to_string();
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("无效的 SHA-256 校验值：'{}'", token));
    }
    Ok(token.to_ascii_lowercase())
}

#[derive(Clone, Debug)]
pub struct ReleaseStageSpec<'a> {
    pub target_version: &'a str,
    pub archive_asset: &'a ReleaseAssetInfo,
    pub checksum_asset: &'a ReleaseAssetInfo,
    pub release_notes: &'a str,
    pub release_url: &'a str,
}

pub fn download_and_stage_release(
    transport: &dyn UpdateTransport,
    installed_bundle_path: &Path,
    spec: &ReleaseStageSpec<'_>,
    should_stop: &dyn Fn() -> bool,
    on_verifying: &dyn Fn(),
) -> Result<UpdatePhase, String> {
    download_and_stage_release_in(
        transport,
        installed_bundle_path,
        &std::env::temp_dir(),
        spec,
        should_stop,
        on_verifying,
    )
}

pub(crate) fn download_and_stage_release_in(
    transport: &dyn UpdateTransport,
    installed_bundle_path: &Path,
    temp_base: &Path,
    spec: &ReleaseStageSpec<'_>,
    should_stop: &dyn Fn() -> bool,
    on_verifying: &dyn Fn(),
) -> Result<UpdatePhase, String> {
    let dest_req = get_designated_requirement(installed_bundle_path)?;
    let uid = unsafe { updater_bundle::getuid() };
    let user_tmp = temp_base.join(format!("sonori-update-{}", uid));

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(meta) = fs::symlink_metadata(&user_tmp) {
            if meta.file_type().is_symlink() {
                return Err("临时目录安全检查失败：目标路径不能为符号链接".to_string());
            }
            if meta.uid() != uid {
                return Err("临时目录所有权不匹配，拒绝使用".to_string());
            }
        }
    }

    fs::create_dir_all(&user_tmp).map_err(|e| format!("无法创建用户临时目录：{}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&user_tmp, fs::Permissions::from_mode(0o700));
    }

    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let stage_dir = user_tmp.join(format!("stage-{}-{}", std::process::id(), nanos));
    if let Err(e) = fs::create_dir(&stage_dir) {
        let _ = fs::remove_dir(&user_tmp);
        return Err(format!("创建解压临时目录失败：{}", e));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&stage_dir, fs::Permissions::from_mode(0o700));
    }
    let mut stage_guard = TempDirGuard::new(stage_dir.clone());

    let (_, sha_bytes) = transport.fetch(&spec.checksum_asset.download_url, "application/octet-stream", MAX_JSON_BYTES, should_stop)?;
    let expected_hash = parse_sha256_content(&sha_bytes)?;
    let (_, zip_bytes) = transport.fetch(&spec.archive_asset.download_url, "application/octet-stream", MAX_ZIP_BYTES, should_stop)?;

    on_verifying();

    let actual_hash = sonori_macos_sys::sha256_hex_lower(&zip_bytes);
    if actual_hash != expected_hash {
        return Err(format!("SHA-256 校验失败：期望 {}，实际 {}", expected_hash, actual_hash));
    }

    let zip_file = stage_dir.join("release.zip");
    fs::write(&zip_file, &zip_bytes).map_err(|e| format!("写入更新压缩包失败：{}", e))?;
    let extract_dir = stage_dir.join("extracted");
    fs::create_dir(&extract_dir).map_err(|e| format!("创建解压目标目录失败：{}", e))?;
    if run_cmd_ok("/usr/bin/ditto", &["-x", "-k"], &[zip_file.as_os_str(), extract_dir.as_os_str()]).is_err() {
        return Err("解压安装包失败".to_string());
    }

    let mut candidate_opt = None;
    let direct_app = extract_dir.join("Sonori.app");
    if direct_app.is_dir() && !is_symlink(&direct_app) {
        candidate_opt = Some(direct_app);
    } else if let Ok(entries) = fs::read_dir(&extract_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !is_symlink(&path) && path.is_dir() {
                let sub_app = path.join("Sonori.app");
                if sub_app.is_dir() && !is_symlink(&sub_app) {
                    candidate_opt = Some(sub_app);
                    break;
                }
            }
        }
    }

    let candidate_app = match candidate_opt {
        Some(p) => p,
        None => return Err("压缩包中未找到有效的 Sonori.app 应用程序包".to_string()),
    };

    let canon_extract = extract_dir.canonicalize().map_err(|e| format!("解压目录路径规范化失败：{}", e))?;
    let canon_candidate = candidate_app.canonicalize().map_err(|e| format!("候选应用路径规范化失败：{}", e))?;
    if !canon_candidate.starts_with(&canon_extract) {
        return Err("候选应用程序包路径超出解压根目录（符号链接逃逸防护）".to_string());
    }

    let plutil_out = Command::new("/usr/bin/plutil").args(["-convert", "json", "-o", "-"]).arg(candidate_app.join("Contents/Info.plist")).output().map_err(|e| e.to_string())?;
    let plist_json: serde_json::Value = serde_json::from_slice(&plutil_out.stdout).map_err(|e| e.to_string())?;
    if plist_json["CFBundleIdentifier"].as_str() != Some("com.sonori.agentvoice")
        || plist_json["CFBundleExecutable"].as_str() != Some("Sonori")
        || plist_json["CFBundleShortVersionString"].as_str() != Some(spec.target_version)
    {
        return Err("候选安装包 Info.plist 校验失败".to_string());
    }

    if run_cmd_ok("/usr/bin/codesign", &["--verify", "--strict"], &[candidate_app.as_os_str()]).is_err()
        || inspect_bundle_signature(&candidate_app) != InstallChannel::DeveloperIdRelease
        || get_designated_requirement(&candidate_app)? != dest_req
        || run_cmd_ok("/usr/sbin/spctl", &["--assess", "--type", "execute"], &[candidate_app.as_os_str()]).is_err()
    {
        return Err("候选安装包签名或 Gatekeeper 校验失败".to_string());
    }

    stage_guard.disarm();

    Ok(UpdatePhase::ReadyToInstall {
        target_version: spec.target_version.to_string(),
        staged_bundle_path: candidate_app.to_string_lossy().to_string(),
        release_notes: spec.release_notes.to_string(),
        release_url: spec.release_url.to_string(),
    })
}

pub fn prepare_relaunch_and_spawn_helper(installed_path: &Path, staged_bundle_path: &Path) -> Result<(), String> {
    if !installed_path.is_dir() || is_symlink(installed_path) || !staged_bundle_path.is_dir() || is_symlink(staged_bundle_path) {
        return Err("用于重启替换的应用程序包目录无效".to_string());
    }
    if get_designated_requirement(installed_path)? != get_designated_requirement(staged_bundle_path)? {
        return Err("替换前候选包签名 designated requirement 不匹配".to_string());
    }

    let dest_parent = installed_path.parent().ok_or("已安装路径缺少父级目录")?;
    let pid = std::process::id();
    let same_vol_stage = dest_parent.join(format!(".sonori-update-stage-{}", pid));
    let _ = fs::remove_dir_all(&same_vol_stage);
    fs::create_dir_all(&same_vol_stage).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&same_vol_stage, fs::Permissions::from_mode(0o700));
    }
    let mut same_vol_guard = TempDirGuard::new(same_vol_stage.clone());

    let same_vol_candidate = same_vol_stage.join("Sonori.app");
    run_cmd_ok("/usr/bin/ditto", &[], &[staged_bundle_path.as_os_str(), same_vol_candidate.as_os_str()])?;
    run_cmd_ok("/usr/bin/codesign", &["--verify", "--strict"], &[same_vol_candidate.as_os_str()])?;

    let backup_dir = dest_parent.join(".Sonori-backups");
    if is_symlink(&backup_dir) { return Err(".Sonori-backups 不能为符号链接".to_string()); }
    fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;

    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let partial_zip = backup_dir.join(format!("backup-{}-{}.partial", now_secs, pid));
    run_cmd_ok("/usr/bin/ditto", &["-c", "-k", "--sequesterRsrc", "--keepParent"], &[installed_path.as_os_str(), partial_zip.as_os_str()])?;
    run_cmd_ok("/usr/bin/unzip", &["-tq"], &[partial_zip.as_os_str()])?;
    let final_zip = backup_dir.join(format!("backup-{}-{}.zip", now_secs, pid));
    fs::rename(&partial_zip, &final_zip).map_err(|e| e.to_string())?;

    if let Ok(entries) = fs::read_dir(&backup_dir) {
        let mut zips: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension() == Some(OsStr::new("zip"))).collect();
        zips.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH));
        if zips.len() > 3 {
            for old in &zips[..zips.len() - 3] { let _ = fs::remove_file(old); }
        }
    }

    let lock_file = dest_parent.join(".sonori-install.lock");
    let login_env = build_login_environment();
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg(STATIC_SWAP_SCRIPT).arg("--")
        .arg(pid.to_string()).arg(installed_path).arg(&same_vol_candidate).arg(&same_vol_stage).arg(&lock_file)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .env_clear().envs(&login_env);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    cmd.spawn().map_err(|e| format!("启动安装替换程序失败：{}", e))?;

    cleanup_staged_bundle(staged_bundle_path);
    same_vol_guard.disarm();
    Ok(())
}

#[derive(Debug, Clone)]
pub enum UpdaterCommand {
    CheckForUpdates,
    DownloadUpdate,
    InstallUpdateAndRelaunch,
    SetAutoCheckUpdates(bool),
    DismissUpdateError,
    Shutdown,
}

pub fn spawn_updater_worker(
    is_isolated: bool,
    auto_check_initial: bool,
    shutdown: Arc<AtomicBool>,
    cmd_rx: mpsc::Receiver<UpdaterCommand>,
    event_tx: impl Into<crate::runtime::EventSender>,
) -> JoinHandle<()> {
    let event_tx: crate::runtime::EventSender = event_tx.into();
    thread::Builder::new().name("sonori-updater-worker".to_string()).spawn(move || {
        if !is_isolated {
            reap_dead_pid_stages_in(&std::env::temp_dir());
        }
        let (channel, eligibility, bundle_path) = detect_bundle_environment(is_isolated);
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
        let mut state = UpdateSnapshotState {
            auto_check_enabled: auto_check_initial,
            eligibility,
            channel,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            current_build: SONORI_BUILD_NUMBER.to_string(),
            current_architecture: arch.to_string(),
            bundle_path,
            phase: UpdatePhase::Idle,
            last_checked_secs: None,
        };

        let transport: Box<dyn UpdateTransport> = if is_isolated { Box::new(IsolatedStubTransport) } else { Box::new(SafeHttpsTransport) };
        let mut next_periodic = if !is_isolated && state.auto_check_enabled && state.eligibility.allows_network_check() {
            Some(Instant::now() + Duration::from_secs(15))
        } else {
            None
        };

        while !shutdown.load(Ordering::SeqCst) {
            if let Some(deadline) = next_periodic {
                if Instant::now() >= deadline {
                    next_periodic = Some(Instant::now() + Duration::from_secs(12 * 3600));
                    if state.auto_check_enabled && state.eligibility.allows_network_check() {
                        run_check(transport.as_ref(), &mut state, &event_tx, &|| shutdown.load(Ordering::SeqCst));
                    }
                }
            }

            let recv_res = match next_periodic {
                Some(deadline) => cmd_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())),
                None => cmd_rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };

            match recv_res {
                Ok(UpdaterCommand::CheckForUpdates) => {
                    if state.eligibility.allows_network_check()
                        && !matches!(
                            state.phase,
                            UpdatePhase::Checking
                                | UpdatePhase::Downloading { .. }
                                | UpdatePhase::Verifying { .. }
                                | UpdatePhase::Installing { .. }
                        )
                    {
                        run_check(transport.as_ref(), &mut state, &event_tx, &|| shutdown.load(Ordering::SeqCst));
                    }
                }
                Ok(UpdaterCommand::DownloadUpdate) => run_download(transport.as_ref(), &mut state, &event_tx, &|| shutdown.load(Ordering::SeqCst)),
                Ok(UpdaterCommand::InstallUpdateAndRelaunch) => run_install(&mut state, &event_tx),
                Ok(UpdaterCommand::SetAutoCheckUpdates(enabled)) => {
                    state.auto_check_enabled = enabled;
                    if enabled && next_periodic.is_none() && !is_isolated { next_periodic = Some(Instant::now() + Duration::from_secs(15)); }
                }
                Ok(UpdaterCommand::DismissUpdateError) => {
                    if matches!(state.phase, UpdatePhase::Failed { .. }) {
                        state.phase = UpdatePhase::Idle;
                        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));
                    }
                }
                Ok(UpdaterCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        if let UpdatePhase::ReadyToInstall { ref staged_bundle_path, .. } = state.phase {
            cleanup_staged_bundle(Path::new(staged_bundle_path));
        }
    }).expect("spawn updater worker")
}

fn run_check(transport: &dyn UpdateTransport, state: &mut UpdateSnapshotState, event_tx: &crate::runtime::EventSender, should_stop: &dyn Fn() -> bool) {
    if let UpdatePhase::ReadyToInstall { ref staged_bundle_path, .. } = state.phase {
        cleanup_staged_bundle(Path::new(staged_bundle_path));
    }
    state.phase = UpdatePhase::Checking;
    let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let current_ver = SemanticVersion::parse(&state.current_version).unwrap_or(SemanticVersion::new(0, 18, 0));

    match transport.fetch(GITHUB_API_URL, "application/vnd.github+json", MAX_JSON_BYTES, should_stop) {
        Ok((_, body)) => match parse_latest_release(&body, current_ver, now_secs) {
            Ok(phase) => { state.phase = phase; state.last_checked_secs = Some(now_secs); }
            Err(err) => { state.phase = UpdatePhase::Failed { message: err, retryable: true, occurred_at_secs: now_secs }; }
        },
        Err(err) => { state.phase = UpdatePhase::Failed { message: err, retryable: true, occurred_at_secs: now_secs }; }
    }
    let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));
}

pub(crate) fn run_download_in(
    transport: &dyn UpdateTransport,
    temp_base: &Path,
    state: &mut UpdateSnapshotState,
    event_tx: &crate::runtime::EventSender,
    should_stop: &dyn Fn() -> bool,
) {
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    if !state.eligibility.is_in_app_install_eligible() {
        state.phase = UpdatePhase::Failed {
            message: format!("当前安装不支持应用内自动替换（{}）。请前往 GitHub Releases 页面下载安装包，或使用 scripts/build-app.sh 本地构建。", state.eligibility.status_label()),
            retryable: false, occurred_at_secs: now_secs,
        };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));
        return;
    }

    if let UpdatePhase::UpdateAvailable { target_version, archive_asset, checksum_asset, release_notes, release_url, .. } = state.phase.clone() {
        state.phase = UpdatePhase::Downloading { target_version: target_version.clone() };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));

        let target_ver_for_cb = target_version.clone();
        let tx = event_tx.clone();
        let state_for_cb = Arc::new(std::sync::Mutex::new(state.clone()));
        let state_for_cb_inner = Arc::clone(&state_for_cb);
        let on_verifying = move || {
            if let Ok(mut st) = state_for_cb_inner.lock() {
                st.phase = UpdatePhase::Verifying { target_version: target_ver_for_cb.clone() };
                let _ = tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(st.clone())));
            }
        };

        let spec = ReleaseStageSpec {
            target_version: &target_version,
            archive_asset: &archive_asset,
            checksum_asset: &checksum_asset,
            release_notes: &release_notes,
            release_url: &release_url,
        };
        match download_and_stage_release_in(
            transport,
            Path::new(&state.bundle_path),
            temp_base,
            &spec,
            should_stop,
            &on_verifying,
        ) {
            Ok(phase) => state.phase = phase,
            Err(err) => { state.phase = UpdatePhase::Failed { message: err, retryable: true, occurred_at_secs: now_secs }; }
        }
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));
    }
}

fn run_download(transport: &dyn UpdateTransport, state: &mut UpdateSnapshotState, event_tx: &crate::runtime::EventSender, should_stop: &dyn Fn() -> bool) {
    run_download_in(transport, &std::env::temp_dir(), state, event_tx, should_stop);
}

fn run_install(state: &mut UpdateSnapshotState, event_tx: &crate::runtime::EventSender) {
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    if let UpdatePhase::ReadyToInstall { target_version, staged_bundle_path, .. } = state.phase.clone() {
        state.phase = UpdatePhase::Installing { target_version };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));
        match prepare_relaunch_and_spawn_helper(Path::new(&state.bundle_path), Path::new(&staged_bundle_path)) {
            Ok(()) => { let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateRelaunchReady); }
            Err(err) => {
                cleanup_staged_bundle(Path::new(&staged_bundle_path));
                state.phase = UpdatePhase::Failed { message: err, retryable: false, occurred_at_secs: now_secs };
                let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(state.clone())));
            }
        }
    }
}

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;
