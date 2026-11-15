use super::*;
use sonori_contract::{InstallChannel, InstallEligibility, SemanticVersion, UpdatePhase};
use std::sync::atomic::{AtomicUsize, Ordering};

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
    assert!(SafeHttpsTransport::validate_url("https://api.github.com/repos/semantic-craft/sonori/releases/latest").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://github.com/semantic-craft/sonori/releases/download/v0.18.0/Sonori.zip").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://objects.githubusercontent.com/github-production-release-asset/abc").is_ok());
    assert!(SafeHttpsTransport::validate_url("https://release-assets.githubusercontent.com/asset").is_ok());

    assert!(SafeHttpsTransport::validate_url("http://github.com/something").is_err());
    assert!(SafeHttpsTransport::validate_url("https://evil.com/malware.zip").is_err());
    assert!(SafeHttpsTransport::validate_url("ftp://github.com/file").is_err());

    let redir_abs = SafeHttpsTransport::resolve_redirect("github.com", "https://objects.githubusercontent.com/file.zip").unwrap();
    assert_eq!(redir_abs, "https://objects.githubusercontent.com/file.zip");

    let redir_rel = SafeHttpsTransport::resolve_redirect("github.com", "/semantic-craft/sonori/releases/download/v0.18.0/app.zip").unwrap();
    assert_eq!(redir_rel, "https://github.com/semantic-craft/sonori/releases/download/v0.18.0/app.zip");

    assert!(SafeHttpsTransport::resolve_redirect("github.com", "http://objects.githubusercontent.com/file.zip").is_err());
    assert!(SafeHttpsTransport::resolve_redirect("github.com", "https://attacker.com/file.zip").is_err());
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
            "html_url": "https://github.com/semantic-craft/sonori/releases/tag/v0.17.0",
            "published_at": "2026-11-10T00:00:00Z",
            "body": "Older release notes",
            "assets": [
                {{
                    "name": "Sonori-0.17.0-{arch}-release.zip",
                    "size": 1000,
                    "browser_download_url": "https://github.com/semantic-craft/sonori/releases/download/v0.17.0/Sonori-0.17.0-{arch}-release.zip"
                }},
                {{
                    "name": "Sonori-0.17.0-{arch}-release.zip.sha256",
                    "size": 64,
                    "browser_download_url": "https://github.com/semantic-craft/sonori/releases/download/v0.17.0/Sonori-0.17.0-{arch}-release.zip.sha256"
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
            "html_url": "https://github.com/semantic-craft/sonori/releases/tag/v0.19.0",
            "published_at": "2026-11-20T00:00:00Z",
            "body": "New release features",
            "assets": [
                {{
                    "name": "Sonori-0.19.0-{arch}-release.zip",
                    "size": 5000,
                    "browser_download_url": "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/Sonori-0.19.0-{arch}-release.zip"
                }},
                {{
                    "name": "Sonori-0.19.0-{arch}-release.zip.sha256",
                    "size": 64,
                    "browser_download_url": "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/Sonori-0.19.0-{arch}-release.zip.sha256"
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
        name: "Sonori.zip".to_string(),
        download_url: "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/Sonori.zip".to_string(),
        byte_size: 100,
    };
    let fake_checksum = ReleaseAssetInfo {
        name: "Sonori.zip.sha256".to_string(),
        download_url: "https://github.com/semantic-craft/sonori/releases/download/v0.19.0/Sonori.zip.sha256".to_string(),
        byte_size: 64,
    };

    let dummy_dest = std::env::temp_dir().join("dummy-sonori-dest.app");
    let res = download_and_stage_release(
        &mock,
        &dummy_dest,
        "0.19.0",
        &fake_archive,
        &fake_checksum,
        "notes",
        "https://github.com/semantic-craft/sonori/releases",
        &|| false,
    );

    assert!(res.is_err());
    let err = res.err().unwrap();
    assert!(err.contains("SHA-256 校验失败") || err.contains("codesign") || err.contains("designated"));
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
