use sonori_app::SmokeReport;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

const SIGTERM: std::ffi::c_int = 15;

unsafe extern "C" {
    fn kill(pid: i32, sig: std::ffi::c_int) -> std::ffi::c_int;
}

#[test]
fn binary_smoke_and_sigterm_preview_clean_up_isolated_session() {
    let bin = env!("CARGO_BIN_EXE_Sonori");
    let test_tmp = std::env::temp_dir().join(format!("sonori-bin-test-{}", std::process::id()));
    fs::create_dir_all(&test_tmp).unwrap();

    let status = Command::new(bin)
        .arg("--ui-smoke-test")
        .env("TMPDIR", &test_tmp)
        .status()
        .expect("spawn one-shot smoke test");
    assert!(status.success());

    let smoke_files: Vec<PathBuf> = fs::read_dir(&test_tmp)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("sonori-smoke-") && n.ends_with(".json"))
                .unwrap_or(false)
        })
        .collect();
    assert_eq!(smoke_files.len(), 1);
    let report_raw = fs::read_to_string(&smoke_files[0]).unwrap();
    let report: SmokeReport = serde_json::from_str(&report_raw).unwrap();
    assert_eq!(report.checks.len(), 39);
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

    let reports = sonori_macos_sys::WakePipe::new().unwrap();
    let changed = reports.sender();
    let watcher = sonori_macos_sys::MacosFsEventWatcher::start(&test_tmp, move || {
        changed.wake();
    }).unwrap();
    let mut child = Command::new(bin)
        .args([
            "--ui-smoke-test",
            "--lineup-preview",
            "--qa-lifetime-seconds",
            "60",
        ])
        .env("TMPDIR", &test_tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn preview process");
    let child_pid = child.id();
    let expected_report = test_tmp.join(format!("sonori-smoke-{child_pid}.json"));

    let written = sonori_macos_sys::poll::poll_until(reports.read_raw_fd(), Duration::from_secs(5), || {
        reports.drain();
        expected_report.exists()
    });
    drop(watcher);
    if !written {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(written && expected_report.exists(), "preview smoke report was not written");

    let preview_report: SmokeReport =
        serde_json::from_str(&fs::read_to_string(&expected_report).unwrap()).unwrap();
    let domain_dir = test_tmp.join(&preview_report.verification_domain);
    assert!(
        domain_dir.exists(),
        "active preview session directory must exist while running"
    );

    unsafe {
        kill(child_pid as i32, SIGTERM);
    }
    let exit = child.wait().expect("wait for preview child");
    assert!(exit.success(), "preview process must exit 0 on SIGTERM");
    assert!(
        !domain_dir.exists(),
        "preview session directory must be removed on SIGTERM"
    );

    let _ = fs::remove_dir_all(&test_tmp);
}
