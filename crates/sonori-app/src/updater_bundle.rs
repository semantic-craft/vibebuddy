use sonori_contract::{InstallChannel, InstallEligibility};
use std::collections::BTreeMap;
use std::ffi::{CStr, OsStr};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CS_DARWIN_USER_TEMP_DIR: i32 = 65537;
const W_OK: i32 = 2;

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
    pub(crate) fn getuid() -> u32;
    fn getpwuid(uid: u32) -> *mut Passwd;
    fn confstr(name: i32, buf: *mut i8, len: usize) -> usize;
    fn access(path: *const std::os::raw::c_char, amode: std::os::raw::c_int) -> std::os::raw::c_int;
}

pub(crate) fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

pub(crate) fn is_same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

pub(crate) fn is_path_writable(path: &Path) -> bool {
    use std::ffi::CString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStrExt;

    #[cfg(unix)]
    {
        if let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) {
            unsafe { access(c_path.as_ptr(), W_OK) == 0 }
        } else {
            false
        }
    }
    #[cfg(not(unix))]
    {
        false
    }
}

pub(crate) fn run_cmd_ok(prog: &str, args: &[&str], extra: &[&OsStr]) -> Result<(), String> {
    let mut cmd = Command::new(prog);
    cmd.args(args);
    for a in extra { cmd.arg(a); }
    let st = cmd.status().map_err(|e| format!("执行 {} 失败：{}", prog, e))?;
    if st.success() { Ok(()) } else { Err(format!("命令 {} 执行返回非零退出状态", prog)) }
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
    if text.lines().any(|l| l.starts_with("Authority=Developer ID Application:")) {
        InstallChannel::DeveloperIdRelease
    } else if text.lines().any(|l| l.starts_with("Authority=Apple Development:")) {
        InstallChannel::LocalDevelopment
    } else {
        InstallChannel::AdHocOrPreview
    }
}

pub fn get_designated_requirement(bundle: &Path) -> Result<String, String> {
    let output = Command::new("/usr/bin/codesign").args(["-d", "-r-"]).arg(bundle).output()
        .map_err(|e| format!("codesign -d -r- 执行失败：{}", e))?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    for line in text.lines() {
        if let Some(pos) = line.find("designated => ") {
            let req = line[pos + "designated => ".len()..].trim();
            if req.is_empty() || req.starts_with("cdhash") {
                return Err("签名缺少有效 designated requirement 或使用了 ad-hoc cdhash".to_string());
            }
            return Ok(req.to_string());
        }
    }
    Err("未找到 designated requirement 签名要求".to_string())
}

pub fn detect_bundle_environment(is_isolated: bool) -> (InstallChannel, InstallEligibility, String) {
    let current_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("VibeBuddy"));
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
    let sys_app = PathBuf::from("/Applications/VibeBuddy.app");
    let user_app = std::env::var_os("HOME").map(PathBuf::from).map(|h| h.join("Applications/VibeBuddy.app"));
    let sys_exists = sys_app.exists() && !is_symlink(&sys_app);
    let user_exists = user_app.as_ref().is_some_and(|p| p.exists() && !is_symlink(p));

    if let Some(ref user_path) = user_app {
        if sys_exists && user_exists {
            let conflicting = if is_same_path(&bundle_dir, &sys_app) {
                user_path.to_string_lossy().to_string()
            } else {
                sys_app.to_string_lossy().to_string()
            };
            return (
                channel,
                InstallEligibility::IneligibleDualDailyInstall {
                    current_path: bundle_path.clone(),
                    conflicting_path: conflicting,
                },
                bundle_path,
            );
        }
    }

    let is_at_daily = (sys_exists && is_same_path(&bundle_dir, &sys_app)) || (user_exists && user_app.as_ref().is_some_and(|p| is_same_path(&bundle_dir, p)));
    if !is_at_daily {
        return (channel, InstallEligibility::IneligibleUninstalledLocation { current_path: bundle_path.clone() }, bundle_path);
    }

    let eligibility = match channel {
        InstallChannel::DeveloperIdRelease => {
            let parent_writable = bundle_dir.parent().map(is_path_writable).unwrap_or(false);
            let bundle_writable = is_path_writable(&bundle_dir);
            if !bundle_writable || !parent_writable {
                InstallEligibility::IneligibleReadOnlyVolume { install_path: bundle_path.clone() }
            } else {
                InstallEligibility::Eligible { channel, install_path: bundle_path.clone() }
            }
        }
        InstallChannel::LocalDevelopment => InstallEligibility::IneligibleLocalDevelopmentSignature { install_path: bundle_path.clone() },
        InstallChannel::AdHocOrPreview => InstallEligibility::IneligibleAdHocSignature { install_path: bundle_path.clone() },
        InstallChannel::IsolatedQa => InstallEligibility::IneligibleIsolatedQa,
    };
    (channel, eligibility, bundle_path)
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
