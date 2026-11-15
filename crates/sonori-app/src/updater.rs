use sonori_contract::{
    InstallChannel, InstallEligibility, ReleaseAssetInfo, SemanticVersion, UpdatePhase,
    UpdateSnapshotState, SONORI_BUILD_NUMBER,
};
use sonori_macos_sys::MacosHttpClient;
use std::collections::BTreeMap;
use std::ffi::{CStr, OsStr};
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
const CS_DARWIN_USER_TEMP_DIR: i32 = 65537;

#[repr(C)]
struct Passwd {
    pw_name: *mut i8,
    pw_passwd: *mut i8,
    pw_uid: u32,
    pw_gid: u32,
    pw_change: i64,
    pw_class: *mut i8,
    pw_gecos: *mut i8,
    pw_dir: *mut i8,
    pw_shell: *mut i8,
    pw_expire: i64,
}

extern "C" {
    fn getuid() -> u32;
    fn getpwuid(uid: u32) -> *mut Passwd;
    fn confstr(name: i32, buf: *mut i8, len: usize) -> usize;
}

const STATIC_SWAP_SCRIPT: &str = r#"
pid="$1"; dest="$2"; candidate="$3"; stage_dir="$4"; lock_dir="$5"
i=0
while [ $i -lt 150 ]; do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1; i=$((i + 1))
done
if kill -0 "$pid" 2>/dev/null; then rm -rf "$stage_dir"; exit 1; fi
trap 'rmdir "$lock_dir" 2>/dev/null || true' EXIT
locked=0; i=0
while [ $i -lt 30 ]; do
    if mkdir "$lock_dir" 2>/dev/null; then locked=1; break; fi
    sleep 0.1; i=$((i + 1))
done
if [ $locked -ne 1 ]; then rm -rf "$stage_dir"; exit 1; fi
if [ -e "$dest" ]; then mv "$dest" "$stage_dir/previous.bundle" || { rm -rf "$stage_dir"; exit 1; }; fi
if ! mv "$candidate" "$dest"; then
    if [ -d "$stage_dir/previous.bundle" ]; then mv "$stage_dir/previous.bundle" "$dest"; fi
    rm -rf "$stage_dir"; exit 1
fi
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$dest" 2>/dev/null || true
rm -rf "$stage_dir"
rmdir "$lock_dir" 2>/dev/null || true
/usr/bin/open "$dest"
"#;

pub trait UpdateTransport: Send + Sync {
    fn fetch(&self, url: &str, accept: &str, max_bytes: usize, should_stop: &dyn Fn() -> bool) -> Result<(u16, Vec<u8>), String>;
}

pub struct SafeHttpsTransport;

impl SafeHttpsTransport {
    pub fn validate_url(url: &str) -> Result<(String, String), String> {
        if !url.starts_with("https://") {
            return Err(format!("insecure URL scheme in '{}': only https:// allowed", url));
        }
        let rest = &url["https://".len()..];
        let end = rest.find('/').or_else(|| rest.find('?')).unwrap_or(rest.len());
        let host_port = &rest[..end];
        let host = host_port.split(':').next().unwrap_or(host_port).to_ascii_lowercase();
        match host.as_str() {
            "api.github.com" | "github.com" | "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => Ok((host, url.to_string())),
            _ => Err(format!("host '{}' is not in GitHub release allowlist", host)),
        }
    }

    pub fn resolve_redirect(current_host: &str, location: &str) -> Result<String, String> {
        let trimmed = location.trim();
        let target = if trimmed.starts_with('/') {
            format!("https://{}{}", current_host, trimmed)
        } else if trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            return Err(format!("invalid or insecure redirect location: '{}'", trimmed));
        };
        Self::validate_url(&target)?;
        Ok(target)
    }
}

impl UpdateTransport for SafeHttpsTransport {
    fn fetch(&self, url: &str, accept: &str, max_bytes: usize, should_stop: &dyn Fn() -> bool) -> Result<(u16, Vec<u8>), String> {
        let mut current_url = url.to_string();
        for _ in 0..=MAX_REDIRECT_HOPS {
            if should_stop() { return Err("update fetch cancelled".to_string()); }
            let (host, _) = Self::validate_url(&current_url)?;
            let headers = [("User-Agent".to_string(), format!("Sonori/{}", env!("CARGO_PKG_VERSION"))), ("Accept".to_string(), accept.to_string())];
            let (status, resp_headers, body) = MacosHttpClient::execute_interruptible(&current_url, "GET", &headers, &[], 20.0, should_stop)?;
            if body.len() > max_bytes { return Err(format!("response size {} exceeded limit {}", body.len(), max_bytes)); }
            if (200..=299).contains(&status) { return Ok((status, body)); }
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = resp_headers.get("location").or_else(|| resp_headers.get("Location")).ok_or_else(|| format!("status {} missing location", status))?;
                current_url = Self::resolve_redirect(&host, location)?;
                continue;
            }
            return Err(format!("HTTP error {}: {}", status, String::from_utf8_lossy(&body)));
        }
        Err("too many redirects (> 5)".to_string())
    }
}

pub struct IsolatedStubTransport;

impl UpdateTransport for IsolatedStubTransport {
    fn fetch(&self, _url: &str, _accept: &str, _max_bytes: usize, _should_stop: &dyn Fn() -> bool) -> Result<(u16, Vec<u8>), String> {
        Err("网络请求在隔离验收模式下已禁用".to_string())
    }
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

fn is_same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

fn run_cmd_ok(prog: &str, args: &[&str], extra: &[&OsStr]) -> Result<(), String> {
    let mut cmd = Command::new(prog);
    cmd.args(args);
    for a in extra { cmd.arg(a); }
    let st = cmd.status().map_err(|e| format!("failed to run {}: {}", prog, e))?;
    if st.success() { Ok(()) } else { Err(format!("{} command failed", prog)) }
}

pub fn find_bundle_ancestor(exe: &Path) -> Option<PathBuf> {
    let mut curr = exe.parent();
    while let Some(dir) = curr {
        if dir.extension() == Some(OsStr::new("app")) && dir.join("Contents/Info.plist").exists() {
            return Some(dir.to_path_buf());
        }
        curr = dir.parent();
    }
    None
}

pub fn inspect_bundle_signature(bundle: &Path) -> InstallChannel {
    let text = Command::new("/usr/bin/codesign").args(["-dv", "--verbose=4"]).arg(bundle).output()
        .map(|o| format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_default();
    if text.contains("Authority=Developer ID Application:") {
        InstallChannel::DeveloperIdRelease
    } else if text.contains("Authority=Apple Development:") {
        InstallChannel::LocalDevelopment
    } else {
        InstallChannel::AdHocOrPreview
    }
}

pub fn get_designated_requirement(bundle: &Path) -> Result<String, String> {
    let output = Command::new("/usr/bin/codesign").args(["-d", "-r-"]).arg(bundle).output()
        .map_err(|e| format!("codesign -d -r- error: {}", e))?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    for line in text.lines() {
        if let Some(pos) = line.find("designated => ") {
            let req = line[pos + "designated => ".len()..].trim();
            if req.is_empty() || req.starts_with("cdhash") {
                return Err("missing designated requirement or ad-hoc cdhash signature".to_string());
            }
            return Ok(req.to_string());
        }
    }
    Err("no designated requirement found".to_string())
}

pub fn detect_bundle_environment(is_isolated: bool) -> (InstallChannel, InstallEligibility, String) {
    let current_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Sonori"));
    let bundle_path_opt = find_bundle_ancestor(&current_exe);
    let bundle_path = bundle_path_opt.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| current_exe.to_string_lossy().to_string());
    if is_isolated {
        return (InstallChannel::IsolatedQa, InstallEligibility::IneligibleIsolatedQa, bundle_path);
    }
    let bundle_dir = match bundle_path_opt {
        Some(dir) => dir,
        None => return (InstallChannel::AdHocOrPreview, InstallEligibility::IneligibleUninstalledLocation { current_path: bundle_path.clone() }, bundle_path),
    };

    let channel = inspect_bundle_signature(&bundle_dir);
    let sys_app = PathBuf::from("/Applications/Sonori.app");
    let user_app = std::env::var_os("HOME").map(PathBuf::from).map(|h| h.join("Applications/Sonori.app"));
    let sys_exists = sys_app.exists() && !is_symlink(&sys_app);
    let user_exists = user_app.as_ref().is_some_and(|p| p.exists() && !is_symlink(p));

    if sys_exists && user_exists {
        let conflicting = if is_same_path(&bundle_dir, &sys_app) { user_app.unwrap().to_string_lossy().to_string() } else { sys_app.to_string_lossy().to_string() };
        return (channel, InstallEligibility::IneligibleDualDailyInstall { current_path: bundle_path.clone(), conflicting_path: conflicting }, bundle_path);
    }

    let is_at_daily = (sys_exists && is_same_path(&bundle_dir, &sys_app)) || (user_exists && user_app.as_ref().is_some_and(|p| is_same_path(&bundle_dir, p)));
    if !is_at_daily {
        return (channel, InstallEligibility::IneligibleUninstalledLocation { current_path: bundle_path.clone() }, bundle_path);
    }

    let eligibility = match channel {
        InstallChannel::DeveloperIdRelease => InstallEligibility::Eligible { channel, install_path: bundle_path.clone() },
        InstallChannel::LocalDevelopment => InstallEligibility::IneligibleLocalDevelopmentSignature { install_path: bundle_path.clone() },
        InstallChannel::AdHocOrPreview => InstallEligibility::IneligibleAdHocSignature { install_path: bundle_path.clone() },
        InstallChannel::IsolatedQa => InstallEligibility::IneligibleIsolatedQa,
    };
    (channel, eligibility, bundle_path)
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
    let release: GhReleaseResponse = serde_json::from_slice(body).map_err(|e| format!("parse GitHub release: {}", e))?;
    if release.draft || release.prerelease { return Err("draft/prerelease skipped".to_string()); }
    let remote_ver = SemanticVersion::parse(&release.tag_name)?;
    if remote_ver <= current_ver {
        return Ok(UpdatePhase::UpToDate { checked_at_secs: now_secs, latest_version: remote_ver.to_string() });
    }

    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
    let zip_candidates = [format!("Sonori-{}-{}-release.zip", remote_ver, arch), format!("Sonori-v{}-{}-release.zip", remote_ver, arch)];
    let archive = release.assets.iter().find(|a| zip_candidates.iter().any(|c| *c == a.name)).ok_or_else(|| format!("asset for arch '{}' not found", arch))?;
    let checksum_name = format!("{}.sha256", archive.name);
    let checksum = release.assets.iter().find(|a| a.name == checksum_name).ok_or_else(|| format!("checksum '{}' not found", checksum_name))?;

    if !archive.browser_download_url.starts_with(GITHUB_DOWNLOAD_PREFIX) || !checksum.browser_download_url.starts_with(GITHUB_DOWNLOAD_PREFIX) {
        return Err("download URLs must begin with official GitHub release path".to_string());
    }

    Ok(UpdatePhase::UpdateAvailable {
        checked_at_secs: now_secs,
        target_version: remote_ver.to_string(),
        published_at: release.published_at,
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        archive_asset: ReleaseAssetInfo { name: archive.name.clone(), download_url: archive.browser_download_url.clone(), byte_size: archive.size },
        checksum_asset: ReleaseAssetInfo { name: checksum.name.clone(), download_url: checksum.browser_download_url.clone(), byte_size: checksum.size },
    })
}

pub fn parse_sha256_content(bytes: &[u8]) -> Result<String, String> {
    let token = String::from_utf8_lossy(bytes).split_whitespace().next().ok_or("empty checksum")?.to_string();
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid sha256 checksum: '{}'", token));
    }
    Ok(token.to_ascii_lowercase())
}

pub fn download_and_stage_release(
    transport: &dyn UpdateTransport,
    installed_bundle_path: &Path,
    target_version: &str,
    archive_asset: &ReleaseAssetInfo,
    checksum_asset: &ReleaseAssetInfo,
    release_notes: &str,
    release_url: &str,
    should_stop: &dyn Fn() -> bool,
) -> Result<UpdatePhase, String> {
    let dest_req = get_designated_requirement(installed_bundle_path)?;
    let uid = unsafe { getuid() };
    let user_tmp = std::env::temp_dir().join(format!("sonori-update-{}", uid));
    fs::create_dir_all(&user_tmp).map_err(|e| format!("cannot create user temp dir: {}", e))?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&user_tmp, fs::Permissions::from_mode(0o700)); }

    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let stage_dir = user_tmp.join(format!("stage-{}-{}", std::process::id(), nanos));
    fs::create_dir(&stage_dir).map_err(|e| format!("cannot create stage dir: {}", e))?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&stage_dir, fs::Permissions::from_mode(0o700)); }

    let (_, sha_bytes) = transport.fetch(&checksum_asset.download_url, "application/octet-stream", MAX_JSON_BYTES, should_stop)?;
    let expected_hash = parse_sha256_content(&sha_bytes)?;
    let (_, zip_bytes) = transport.fetch(&archive_asset.download_url, "application/octet-stream", MAX_ZIP_BYTES, should_stop)?;
    let actual_hash = sonori_macos_sys::sha256_hex_lower(&zip_bytes);
    if actual_hash != expected_hash {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("SHA-256 校验失败：期望 {}，实际 {}", expected_hash, actual_hash));
    }

    let zip_file = stage_dir.join("release.zip");
    fs::write(&zip_file, &zip_bytes).map_err(|e| format!("write release zip: {}", e))?;
    let extract_dir = stage_dir.join("extracted");
    fs::create_dir(&extract_dir).map_err(|e| format!("create extract dir: {}", e))?;
    if run_cmd_ok("/usr/bin/ditto", &["-x", "-k"], &[zip_file.as_os_str(), extract_dir.as_os_str()]).is_err() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("ditto extraction failed".to_string());
    }

    let mut candidate_opt = None;
    if extract_dir.join("Sonori.app").is_dir() {
        candidate_opt = Some(extract_dir.join("Sonori.app"));
    } else if let Ok(entries) = fs::read_dir(&extract_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("Sonori.app").is_dir() {
                candidate_opt = Some(path.join("Sonori.app"));
                break;
            }
        }
    }

    let candidate_app = match candidate_opt {
        Some(p) if !is_symlink(&p) => p,
        _ => { let _ = fs::remove_dir_all(&stage_dir); return Err("Sonori.app bundle not found in archive".to_string()); }
    };

    let plutil_out = Command::new("/usr/bin/plutil").args(["-convert", "json", "-o", "-"]).arg(candidate_app.join("Contents/Info.plist")).output().map_err(|e| e.to_string())?;
    let plist_json: serde_json::Value = serde_json::from_slice(&plutil_out.stdout).map_err(|e| e.to_string())?;
    if plist_json["CFBundleIdentifier"].as_str() != Some("com.sonori.agentvoice")
        || plist_json["CFBundleExecutable"].as_str() != Some("Sonori")
        || plist_json["CFBundleShortVersionString"].as_str() != Some(target_version)
    {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("candidate Info.plist verification failed".to_string());
    }

    if run_cmd_ok("/usr/bin/codesign", &["--verify", "--strict"], &[candidate_app.as_os_str()]).is_err()
        || inspect_bundle_signature(&candidate_app) != InstallChannel::DeveloperIdRelease
        || get_designated_requirement(&candidate_app).map_err(|e| { let _ = fs::remove_dir_all(&stage_dir); e })? != dest_req
        || run_cmd_ok("/usr/sbin/spctl", &["--assess", "--type", "execute"], &[candidate_app.as_os_str()]).is_err()
    {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("candidate signature/Gatekeeper verification failed".to_string());
    }

    Ok(UpdatePhase::ReadyToInstall {
        target_version: target_version.to_string(),
        staged_bundle_path: candidate_app.to_string_lossy().to_string(),
        release_notes: release_notes.to_string(),
        release_url: release_url.to_string(),
    })
}

pub fn build_login_environment() -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    let uid = unsafe { getuid() };
    let pw = unsafe { getpwuid(uid) };
    if !pw.is_null() {
        unsafe {
            let u = CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned();
            env.insert("USER".to_string(), u.clone());
            env.insert("LOGNAME".to_string(), u);
            env.insert("HOME".to_string(), CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned());
            env.insert("SHELL".to_string(), CStr::from_ptr((*pw).pw_shell).to_string_lossy().into_owned());
        }
    } else {
        for k in ["USER", "LOGNAME", "HOME", "SHELL"] {
            if let Ok(v) = std::env::var(k) { env.insert(k.to_string(), v); }
        }
    }
    let mut tmp_buf = [0i8; 1024];
    let conf_len = unsafe { confstr(CS_DARWIN_USER_TEMP_DIR, tmp_buf.as_mut_ptr(), tmp_buf.len()) };
    let tmp = if conf_len > 0 { unsafe { CStr::from_ptr(tmp_buf.as_ptr()) }.to_string_lossy().into_owned() } else { std::env::temp_dir().to_string_lossy().into_owned() };
    env.insert("TMPDIR".to_string(), tmp);
    env.insert("PATH".to_string(), "/usr/bin:/bin:/usr/sbin:/sbin".to_string());
    if let Ok(out) = Command::new("/bin/launchctl").args(["getenv", "SSH_AUTH_SOCK"]).output() {
        let sock = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !sock.is_empty() { env.insert("SSH_AUTH_SOCK".to_string(), sock); }
    }
    env
}

pub fn prepare_relaunch_and_spawn_helper(installed_path: &Path, staged_bundle_path: &Path) -> Result<(), String> {
    if !installed_path.is_dir() || is_symlink(installed_path) || !staged_bundle_path.is_dir() || is_symlink(staged_bundle_path) {
        return Err("invalid bundle directories for relaunch swap".to_string());
    }
    if get_designated_requirement(installed_path)? != get_designated_requirement(staged_bundle_path)? {
        return Err("candidate requirement mismatch before swap".to_string());
    }

    let dest_parent = installed_path.parent().ok_or("installed_path missing parent")?;
    let pid = std::process::id();
    let same_vol_stage = dest_parent.join(format!(".sonori-update-stage-{}", pid));
    let _ = fs::remove_dir_all(&same_vol_stage);
    fs::create_dir_all(&same_vol_stage).map_err(|e| e.to_string())?;

    let same_vol_candidate = same_vol_stage.join("Sonori.app");
    run_cmd_ok("/usr/bin/ditto", &[], &[staged_bundle_path.as_os_str(), same_vol_candidate.as_os_str()])?;
    run_cmd_ok("/usr/bin/codesign", &["--verify", "--strict"], &[same_vol_candidate.as_os_str()])?;
    if let Some(tp) = staged_bundle_path.parent().and_then(Path::parent) { let _ = fs::remove_dir_all(tp); }

    let backup_dir = dest_parent.join(".Sonori-backups");
    if is_symlink(&backup_dir) { return Err(".Sonori-backups cannot be a symlink".to_string()); }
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

    let lock_dir = dest_parent.join(format!(".sonori-update-lock-{}", pid));
    let login_env = build_login_environment();
    Command::new("/bin/sh").arg("-c").arg(STATIC_SWAP_SCRIPT).arg("--")
        .arg(pid.to_string()).arg(installed_path).arg(&same_vol_candidate).arg(&same_vol_stage).arg(&lock_dir)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .env_clear().envs(&login_env).spawn().map_err(|e| format!("spawn swap helper: {}", e))?;
    Ok(())
}

#[derive(Debug, Clone)]
pub enum UpdaterCommand {
    CheckForUpdates,
    DownloadUpdate,
    InstallUpdateAndRelaunch,
    SetAutoCheckUpdates(bool),
    DismissUpdateError,
}

pub fn spawn_updater_worker(
    is_isolated: bool,
    auto_check_initial: bool,
    shutdown: Arc<AtomicBool>,
    cmd_rx: mpsc::Receiver<UpdaterCommand>,
    event_tx: mpsc::Sender<crate::runtime::RuntimeEvent>,
) -> JoinHandle<()> {
    thread::Builder::new().name("sonori-updater-worker".to_string()).spawn(move || {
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
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));

        let transport: Box<dyn UpdateTransport> = if is_isolated { Box::new(IsolatedStubTransport) } else { Box::new(SafeHttpsTransport) };
        let mut next_periodic = if !is_isolated && state.auto_check_enabled && state.eligibility.allows_network_check() {
            Some(Instant::now() + Duration::from_secs(15))
        } else {
            None
        };
        let mut last_trigger = Instant::now() - Duration::from_secs(10);

        while !shutdown.load(Ordering::SeqCst) {
            if let Some(deadline) = next_periodic {
                if Instant::now() >= deadline {
                    next_periodic = Some(Instant::now() + Duration::from_secs(12 * 3600));
                    if state.auto_check_enabled && state.eligibility.allows_network_check() {
                        run_check(&transport, &mut state, &event_tx, &|| shutdown.load(Ordering::SeqCst));
                    }
                }
            }

            match cmd_rx.recv_timeout(Duration::from_millis(200)) {
                Ok(UpdaterCommand::CheckForUpdates) => {
                    if last_trigger.elapsed() >= Duration::from_secs(5) && !matches!(state.phase, UpdatePhase::Checking | UpdatePhase::Downloading { .. } | UpdatePhase::Verifying { .. } | UpdatePhase::Installing { .. }) {
                        last_trigger = Instant::now();
                        run_check(&transport, &mut state, &event_tx, &|| shutdown.load(Ordering::SeqCst));
                    }
                }
                Ok(UpdaterCommand::DownloadUpdate) => run_download(&transport, &mut state, &event_tx, &|| shutdown.load(Ordering::SeqCst)),
                Ok(UpdaterCommand::InstallUpdateAndRelaunch) => run_install(&mut state, &event_tx),
                Ok(UpdaterCommand::SetAutoCheckUpdates(enabled)) => {
                    state.auto_check_enabled = enabled;
                    if enabled && next_periodic.is_none() && !is_isolated { next_periodic = Some(Instant::now() + Duration::from_secs(15)); }
                    let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
                }
                Ok(UpdaterCommand::DismissUpdateError) => {
                    if matches!(state.phase, UpdatePhase::Failed { .. }) {
                        state.phase = UpdatePhase::Idle;
                        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }).expect("spawn updater worker")
}

fn run_check(transport: &Box<dyn UpdateTransport>, state: &mut UpdateSnapshotState, event_tx: &mpsc::Sender<crate::runtime::RuntimeEvent>, should_stop: &dyn Fn() -> bool) {
    state.phase = UpdatePhase::Checking;
    let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let current_ver = SemanticVersion::parse(&state.current_version).unwrap_or(SemanticVersion::new(0, 18, 0));

    match transport.fetch(GITHUB_API_URL, "application/vnd.github+json", MAX_JSON_BYTES, should_stop) {
        Ok((_, body)) => match parse_latest_release(&body, current_ver, now_secs) {
            Ok(phase) => { state.phase = phase; state.last_checked_secs = Some(now_secs); }
            Err(err) => { state.phase = UpdatePhase::Failed { message: err, retryable: true, occurred_at_secs: now_secs }; }
        },
        Err(err) => { state.phase = UpdatePhase::Failed { message: err, retryable: true, occurred_at_secs: now_secs }; }
    }
    let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
}

fn run_download(transport: &Box<dyn UpdateTransport>, state: &mut UpdateSnapshotState, event_tx: &mpsc::Sender<crate::runtime::RuntimeEvent>, should_stop: &dyn Fn() -> bool) {
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    if !state.eligibility.is_in_app_install_eligible() {
        state.phase = UpdatePhase::Failed {
            message: format!("当前安装不支持应用内自动替换（{}）。请前往 GitHub Releases 页面下载安装包，或使用 scripts/build-app.sh 本地构建。", state.eligibility.status_label()),
            retryable: false, occurred_at_secs: now_secs,
        };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
        return;
    }

    if let UpdatePhase::UpdateAvailable { target_version, archive_asset, checksum_asset, release_notes, release_url, .. } = state.phase.clone() {
        state.phase = UpdatePhase::Downloading { target_version: target_version.clone() };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
        state.phase = UpdatePhase::Verifying { target_version: target_version.clone() };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
        match download_and_stage_release(transport.as_ref(), Path::new(&state.bundle_path), &target_version, &archive_asset, &checksum_asset, &release_notes, &release_url, should_stop) {
            Ok(phase) => state.phase = phase,
            Err(err) => { state.phase = UpdatePhase::Failed { message: err, retryable: true, occurred_at_secs: now_secs }; }
        }
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
    }
}

fn run_install(state: &mut UpdateSnapshotState, event_tx: &mpsc::Sender<crate::runtime::RuntimeEvent>) {
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    if let UpdatePhase::ReadyToInstall { target_version, staged_bundle_path, .. } = state.phase.clone() {
        state.phase = UpdatePhase::Installing { target_version };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
        match prepare_relaunch_and_spawn_helper(Path::new(&state.bundle_path), Path::new(&staged_bundle_path)) {
            Ok(()) => { let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateRelaunchReady); }
            Err(err) => {
                state.phase = UpdatePhase::Failed { message: err, retryable: false, occurred_at_secs: now_secs };
                let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(state.clone()));
            }
        }
    }
}

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;
