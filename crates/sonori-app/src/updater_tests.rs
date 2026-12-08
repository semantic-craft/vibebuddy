use super::*;
use sonori_contract::{
    InstallChannel, InstallEligibility, SemanticVersion, UpdatePhase, UpdateSnapshotState,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

#[test]
fn semver_parsing_and_comparison_matrices() {
    let v17 = SemanticVersion::parse("0.17.9").unwrap();
    let v18 = SemanticVersion::parse("0.18.0").unwrap();
    let v18_v = SemanticVersion::parse("v0.18.0").unwrap();
    let v19 = SemanticVersion::parse("v0.19.0").unwrap();

    assert_eq!(v18, v18_v);
    assert!(v17 < v18);
    assert!(v18 < v19);
    assert_eq!(v18.to_string(), "0.18.0");

    assert!(SemanticVersion::parse("0.18.0-rc1").is_err());
    assert!(SemanticVersion::parse("0.18").is_err());
    assert!(SemanticVersion::parse("alpha").is_err());
}

#[test]
fn safe_https_transport_host_allowlist_and_redirect_rules() {
    assert!(SafeHttpsTransport::validate_url("https://api.github.com/repos/semantic-craft/vibebuddy/releases/latest").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://github.com/semantic-craft/vibebuddy/releases/download/v2.0.0/VibeBuddy.zip").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://objects.githubusercontent.com/github-production-release-asset/abc").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://release-assets.githubusercontent.com/asset").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://github.com:443/releases/latest").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://github.com./releases/latest").is_ok());

    assert!(SafeHttpsTransport::validate_url("http://github.com/something").is_err());
    assert!(SafeHttpsTransport::validate_url("https://evil.com/malware.zip").is_err());
    assert!(SafeHttpsTransport::validate_url("ftp://github.com/file").is_err());
    assert!(SafeHttpsTransport::validate_url("https://user:pass@github.com/something").is_err());
    assert!(SafeHttpsTransport::validate_url("https://github.com/something#fragment").is_err());
    assert!(SafeHttpsTransport::validate_url("https://github.com:8080/something").is_err());
    assert!(SafeHttpsTransport::validate_url("https://github.com:443:443/something").is_err());

    let redir_abs = SafeHttpsTransport::resolve_redirect("github.com", "https://objects.githubusercontent.com/file.zip").unwrap();
    assert_eq!(redir_abs, "https://objects.githubusercontent.com/file.zip");

    let redir_rel = SafeHttpsTransport::resolve_redirect("github.com", "/semantic-craft/vibebuddy/releases/download/v2.0.0/app.zip").unwrap();
    assert_eq!(redir_rel, "https://github.com/semantic-craft/vibebuddy/releases/download/v2.0.0/app.zip");

    assert!(SafeHttpsTransport::resolve_redirect("github.com", "http://objects.githubusercontent.com/file.zip").is_err());
    assert!(SafeHttpsTransport::resolve_redirect("github.com", "https://attacker.com/file.zip").is_err());
    assert!(SafeHttpsTransport::resolve_redirect("github.com", "//evil.com/payload.zip").is_err());
}

struct MockTransport {
    release_json: Vec<u8>,
    checksum_content: Vec<u8>,
    archive_bytes: Vec<u8>,
    fetch_calls: AtomicUsize,
}

impl UpdateTransport for MockTransport {
    fn fetch(
        &self,
        url: &str,
        _accept: &str,
        _max_bytes: usize,
        _should_stop: &dyn Fn() -> bool,
    ) -> Result<(u16, Vec<u8>), String> {
        self.fetch_calls.fetch_add(1, Ordering::SeqCst);
        if url == GITHUB_API_URL {
            Ok((200, self.release_json.clone()))
        } else if url.ends_with(".sha256") {
            Ok((200, self.checksum_content.clone()))
        } else if url.ends_with(".zip") {
            Ok((200, self.archive_bytes.clone()))
        } else {
            Err(format!("mock 404 for {}", url))
        }
    }
}

#[test]
fn parse_latest_release_identifies_assets_and_up_to_date_states() {
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
    let json_older = format!(
        r#"{{
            "tag_name": "v0.17.0",
            "draft": false,
            "prerelease": false,
            "html_url": "https://github.com/semantic-craft/vibebuddy/releases/tag/v0.17.0",
            "published_at": "2026-11-10T00:00:00Z",
            "body": "Older release notes",
            "assets": [
                {{
                    "name": "VibeBuddy-0.17.0-{arch}-release.zip",
                    "size": 1000,
                    "browser_download_url": "https://github.com/semantic-craft/vibebuddy/releases/download/v0.17.0/VibeBuddy-0.17.0-{arch}-release.zip"
                }},
                {{
                    "name": "VibeBuddy-0.17.0-{arch}-release.zip.sha256",
                    "size": 64,
                    "browser_download_url": "https://github.com/semantic-craft/vibebuddy/releases/download/v0.17.0/VibeBuddy-0.17.0-{arch}-release.zip.sha256"
                }}
            ]
        }}"#
    );

    let res = parse_latest_release(json_older.as_bytes(), SemanticVersion::new(0, 18, 0), 1000).unwrap();
    match res {
        UpdatePhase::UpToDate { latest_version, .. } => assert_eq!(latest_version, "0.17.0"),
        other => panic!("expected UpToDate, got {:?}", other),
    }

    let json_newer = format!(
        r#"{{
            "tag_name": "v0.19.0",
            "draft": false,
            "prerelease": false,
            "html_url": "https://github.com/semantic-craft/vibebuddy/releases/tag/v0.19.0",
            "published_at": "2026-11-20T00:00:00Z",
            "body": "New release features",
            "assets": [
                {{
                    "name": "VibeBuddy-0.19.0-{arch}-release.zip",
                    "size": 5000,
                    "browser_download_url": "https://github.com/semantic-craft/vibebuddy/releases/download/v0.19.0/VibeBuddy-0.19.0-{arch}-release.zip"
                }},
                {{
                    "name": "VibeBuddy-0.19.0-{arch}-release.zip.sha256",
                    "size": 64,
                    "browser_download_url": "https://github.com/semantic-craft/vibebuddy/releases/download/v0.19.0/VibeBuddy-0.19.0-{arch}-release.zip.sha256"
                }}
            ]
        }}"#
    );

    let res_newer = parse_latest_release(json_newer.as_bytes(), SemanticVersion::new(0, 18, 0), 1001).unwrap();
    match res_newer {
        UpdatePhase::UpdateAvailable { target_version, archive_asset, checksum_asset, .. } => {
            assert_eq!(target_version, "0.19.0");
            assert_eq!(archive_asset.byte_size, 5000);
            assert!(checksum_asset.download_url.ends_with(".sha256"));
        }
        other => panic!("expected UpdateAvailable, got {:?}", other),
    }
}

#[test]
fn sha256_mismatch_fails_cleanly_before_extraction() {
    let temp_root = std::env::temp_dir().join(format!("sonori-test-sha256-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_root);
    fs::create_dir_all(&temp_root).unwrap();

    let dummy_archive = b"simulated zip archive payload".to_vec();
    let actual_hash = sonori_macos_sys::sha256_hex_lower(&dummy_archive);
    let wrong_hash = "0000000000000000000000000000000000000000000000000000000000000000";

    assert_ne!(actual_hash, wrong_hash);
    let parsed_hash = parse_sha256_content(wrong_hash.as_bytes()).unwrap();
    assert_eq!(parsed_hash, wrong_hash);

    let mock = MockTransport {
        release_json: Vec::new(),
        checksum_content: format!("{}  Sonori.zip\n", wrong_hash).into_bytes(),
        archive_bytes: dummy_archive,
        fetch_calls: AtomicUsize::new(0),
    };

    let fake_archive = ReleaseAssetInfo {
        name: "VibeBuddy.zip".to_string(),
        download_url: "https://github.com/semantic-craft/vibebuddy/releases/download/v2.0.0/VibeBuddy.zip".to_string(),
        byte_size: 100,
    };
    let fake_checksum = ReleaseAssetInfo {
        name: "VibeBuddy.zip.sha256".to_string(),
        download_url: "https://github.com/semantic-craft/vibebuddy/releases/download/v2.0.0/VibeBuddy.zip.sha256".to_string(),
        byte_size: 64,
    };

    let installed_app = Path::new("/System/Applications/Calculator.app");
    let spec = ReleaseStageSpec {
        target_version: "2.0.0",
        archive_asset: &fake_archive,
        checksum_asset: &fake_checksum,
        release_notes: "notes",
        release_url: "https://github.com/semantic-craft/vibebuddy/releases",
    };
    let res = download_and_stage_release_in(
        &mock,
        installed_app,
        &temp_root,
        &spec,
        &|| false,
        &|| (),
    );

    assert!(res.is_err());
    let err = res.err().unwrap();
    assert!(err.contains("SHA-256 校验失败"), "Unexpected error: {}", err);
    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn install_eligibility_classification_logic() {
    let (chan_iso, elig_iso, _) = detect_bundle_environment(true);
    assert_eq!(chan_iso, InstallChannel::IsolatedQa);
    assert_eq!(elig_iso, InstallEligibility::IneligibleIsolatedQa);
    assert!(!elig_iso.is_in_app_install_eligible());
    assert!(!elig_iso.allows_network_check());

    let (chan_live, elig_live, _) = detect_bundle_environment(false);
    assert!(elig_live.allows_network_check());
    assert!(!elig_live.status_label().is_empty());
    assert!(!elig_live.detail_explanation().is_empty());
    assert!(!chan_live.title().is_empty());
}

#[test]
fn spawn_updater_worker_respects_auto_check_initial_false() {
    let shutdown = Arc::new(AtomicBool::new(false));
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let handle = spawn_updater_worker(true, false, Arc::clone(&shutdown), cmd_rx, event_tx).unwrap();
    let ev = event_rx.recv_timeout(Duration::from_millis(50));
    assert!(ev.is_err());
    cmd_tx.send(UpdaterCommand::Shutdown).unwrap();
    assert!(handle.join().is_ok());
}

#[test]
fn run_download_emits_downloading_before_verifying() {
    let temp_root = std::env::temp_dir().join(format!("sonori-test-download-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_root);
    fs::create_dir_all(&temp_root).unwrap();

    let dummy_archive = b"dummy zip payload".to_vec();
    let actual_hash = sonori_macos_sys::sha256_hex_lower(&dummy_archive);
    let mock = MockTransport {
        release_json: Vec::new(),
        checksum_content: format!("{}  Sonori.zip\n", actual_hash).into_bytes(),
        archive_bytes: dummy_archive,
        fetch_calls: AtomicUsize::new(0),
    };
    let (event_tx, event_rx) = mpsc::channel();
    let mut state = UpdateSnapshotState {
        auto_check_enabled: true,
        eligibility: InstallEligibility::Eligible {
            channel: InstallChannel::DeveloperIdRelease,
            install_path: "/Applications/Sonori.app".to_string(),
        },
        channel: InstallChannel::DeveloperIdRelease,
        current_version: "0.19.0".to_string(),
        current_build: "38".to_string(),
        current_architecture: "arm64".to_string(),
        bundle_path: "/System/Applications/Calculator.app".to_string(),
        phase: UpdatePhase::UpdateAvailable {
            checked_at_secs: 100,
            target_version: "0.19.0".to_string(),
            published_at: None,
            release_notes: "notes".to_string(),
            release_url: "url".to_string(),
            archive_asset: ReleaseAssetInfo {
                name: "Sonori.zip".to_string(),
                download_url: "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/Sonori.zip".to_string(),
                byte_size: 100,
            },
            checksum_asset: ReleaseAssetInfo {
                name: "Sonori.zip.sha256".to_string(),
                download_url: "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/Sonori.zip.sha256".to_string(),
                byte_size: 64,
            },
        },
        last_checked_secs: None,
    };

    run_download_in(&mock, &temp_root, &mut state, &event_tx.into(), &|| false);

    let mut phases = Vec::new();
    while let Ok(crate::runtime::RuntimeEvent::UpdateStateChanged(st)) = event_rx.try_recv() {
        phases.push(st.phase);
    }
    assert!(phases.len() >= 2);
    assert!(matches!(phases[0], UpdatePhase::Downloading { .. }));
    assert!(matches!(phases[1], UpdatePhase::Verifying { .. }));

    let uid = unsafe { updater_bundle::getuid() };
    assert!(!temp_root.join(format!("sonori-update-{}", uid)).exists());
    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn symlink_candidate_or_parent_dir_is_rejected() {
    let temp_root = std::env::temp_dir().join(format!("sonori-test-symlink-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_root);
    fs::create_dir_all(&temp_root).unwrap();

    let fake_source = temp_root.join("source_dir");
    fs::create_dir_all(&fake_source).unwrap();
    let real_bundle = fake_source.join("RealApp.app");
    fs::create_dir_all(&real_bundle).unwrap();
    let sym_bundle = fake_source.join("VibeBuddy.app");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real_bundle, &sym_bundle).unwrap();

    let zip_file = temp_root.join("archive.zip");
    let _ = Command::new("/usr/bin/ditto")
        .args(["-c", "-k"])
        .arg(&fake_source)
        .arg(&zip_file)
        .status();

    if let Ok(zip_bytes) = fs::read(&zip_file) {
        let hash = sonori_macos_sys::sha256_hex_lower(&zip_bytes);
        let mock = MockTransport {
            release_json: Vec::new(),
            checksum_content: format!("{}  archive.zip\n", hash).into_bytes(),
            archive_bytes: zip_bytes,
            fetch_calls: AtomicUsize::new(0),
        };
        let fake_archive = ReleaseAssetInfo {
            name: "archive.zip".to_string(),
            download_url: "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/archive.zip".to_string(),
            byte_size: 100,
        };
        let fake_checksum = ReleaseAssetInfo {
            name: "archive.zip.sha256".to_string(),
            download_url: "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/archive.zip.sha256".to_string(),
            byte_size: 64,
        };
        let installed_app = Path::new("/System/Applications/Calculator.app");
        let spec = ReleaseStageSpec {
            target_version: "0.19.0",
            archive_asset: &fake_archive,
            checksum_asset: &fake_checksum,
            release_notes: "notes",
            release_url: "https://github.com/semantic-craft/sonori/releases",
        };
        let res = download_and_stage_release_in(
            &mock,
            installed_app,
            &temp_root,
            &spec,
            &|| false,
            &|| (),
        );
        assert!(res.is_err());
        let err = res.err().unwrap();
        assert!(
            err.contains("未找到有效的 VibeBuddy.app") || err.contains("符号链接"),
            "Unexpected error: {}",
            err
        );
    }
    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn cleanup_staged_bundle_removes_nested_archive_stage_and_empty_parent() {
    let temp_root = std::env::temp_dir().join(format!("sonori-test-nested-stage-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_root);

    let uid = unsafe { updater_bundle::getuid() };
    let user_tmp = temp_root.join(format!("sonori-update-{}", uid));
    let stage_dir = user_tmp.join("stage-999999-1");
    let nested_app = stage_dir.join("extracted/Sonori-0.19.0/Sonori.app");
    fs::create_dir_all(&nested_app).unwrap();
    let zip_file = stage_dir.join("release.zip");
    fs::write(&zip_file, b"test zip payload").unwrap();

    assert!(nested_app.exists());
    assert!(zip_file.exists());

    cleanup_staged_bundle(&nested_app);

    assert!(!stage_dir.exists());
    assert!(!user_tmp.exists());

    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn staging_failure_cleans_up_empty_user_update_temp_dir() {
    let temp_root = std::env::temp_dir().join(format!("sonori-test-clean-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_root);
    fs::create_dir_all(&temp_root).unwrap();

    let dummy_archive = b"dummy zip payload".to_vec();
    let wrong_hash = "0000000000000000000000000000000000000000000000000000000000000000";
    let mock = MockTransport {
        release_json: Vec::new(),
        checksum_content: format!("{}  Sonori.zip\n", wrong_hash).into_bytes(),
        archive_bytes: dummy_archive,
        fetch_calls: AtomicUsize::new(0),
    };
    let fake_archive = ReleaseAssetInfo {
        name: "VibeBuddy.zip".to_string(),
        download_url: "https://github.com/semantic-craft/vibebuddy/releases/download/v2.0.0/VibeBuddy.zip".to_string(),
        byte_size: 100,
    };
    let fake_checksum = ReleaseAssetInfo {
        name: "VibeBuddy.zip.sha256".to_string(),
        download_url: "https://github.com/semantic-craft/vibebuddy/releases/download/v2.0.0/VibeBuddy.zip.sha256".to_string(),
        byte_size: 64,
    };

    let installed_app = Path::new("/System/Applications/Calculator.app");
    let spec = ReleaseStageSpec {
        target_version: "2.0.0",
        archive_asset: &fake_archive,
        checksum_asset: &fake_checksum,
        release_notes: "notes",
        release_url: "https://github.com/semantic-craft/vibebuddy/releases",
    };
    let res = download_and_stage_release_in(
        &mock,
        installed_app,
        &temp_root,
        &spec,
        &|| false,
        &|| (),
    );
    assert!(res.is_err());

    let uid = unsafe { updater_bundle::getuid() };
    let user_tmp = temp_root.join(format!("sonori-update-{}", uid));
    assert!(!user_tmp.exists());

    let _ = fs::remove_dir_all(&temp_root);
}
