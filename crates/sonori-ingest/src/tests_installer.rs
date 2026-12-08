use crate::installer::{HookInstallError, HookInstaller};
use crate::types::PlatformId;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(100);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("sonori-ingest-installer-test-{label}-{pid}-{n}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenIngestFile {
    installer_vectors: Vec<InstallerVector>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallerVector {
    id: String,
    platform: String,
    #[serde(default)]
    initial_json: serde_json::Value,
    expect_installed: Option<bool>,
    expect_error: Option<String>,
}

#[test]
fn golden_installer_vectors_in_isolated_temp_home() {
    let raw = include_str!("../../../Tests/golden/ingest_payloads.json");
    let golden: GoldenIngestFile = serde_json::from_str(raw).expect("parse ingest_payloads.json");
    assert!(golden.installer_vectors.len() >= 3);
    let forwarder = b"#!/bin/bash\nexit 0\n";

    for vec in golden.installer_vectors {
        let tmp = TempDirGuard::new(&vec.id);
        let installer = HookInstaller::new(&tmp.path);
        let platform = PlatformId::from_slug(&vec.platform).expect("valid platform");
        let cfg_path = installer.config_path_for_active(platform).expect("config path");

        let init_val = vec.initial_json.clone();
        if !init_val.as_object().unwrap().is_empty() {
            fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
            fs::write(&cfg_path, serde_json::to_vec_pretty(&init_val).unwrap()).unwrap();
        }

        let res = installer.install(platform, forwarder);
        if let Some(expected_err) = &vec.expect_error {
            assert_eq!(expected_err, "switchedOff");
            assert_eq!(res, Err(HookInstallError::SwitchedOff), "vector {}", vec.id);
            continue;
        }
        res.unwrap_or_else(|e| panic!("vector {} install failed: {:?}", vec.id, e));
        assert_eq!(
            installer.is_installed(platform),
            vec.expect_installed.unwrap_or(true),
            "vector {}",
            vec.id
        );

        let bytes_after_first = fs::read(&cfg_path).unwrap();
        installer
            .install(platform, forwarder)
            .expect("idempotent second install");
        let bytes_after_second = fs::read(&cfg_path).unwrap();
        assert_eq!(
            bytes_after_first, bytes_after_second,
            "idempotent install must not rewrite {}",
            vec.id
        );

        installer.uninstall(platform).expect("uninstall");
        assert!(!installer.is_installed(platform), "vector {}", vec.id);
        let after_uninstall_text = fs::read_to_string(&cfg_path).unwrap();
        assert!(
            !after_uninstall_text.contains("vibebuddy-hook.sh")
                && !after_uninstall_text.contains("sonori-hook.sh"),
            "uninstall must remove vibebuddy-hook.sh and sonori-hook.sh from {}",
            vec.id
        );
    }

    #[cfg(unix)]
    {
        let tmp = TempDirGuard::new("installer-symlink-rejection");
        let installer = HookInstaller::new(&tmp.path);
        let target = tmp.path.join("real-target.json");
        fs::write(&target, b"{}").unwrap();
        let codex_path = installer.config_path_for_active(PlatformId::Codex).unwrap();
        fs::create_dir_all(codex_path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &codex_path).unwrap();
        assert_eq!(
            installer.install(PlatformId::Codex, forwarder),
            Err(HookInstallError::Symlink)
        );
    }

    let tmp_dsh = TempDirGuard::new("installer-dsh-hooks");
    let dsh_installer = HookInstaller::new(&tmp_dsh.path);
    dsh_installer
        .install(PlatformId::DeepSeekHarness, forwarder)
        .expect("install dsh stop hook");
    assert!(dsh_installer.is_installed(PlatformId::DeepSeekHarness));
    dsh_installer
        .uninstall(PlatformId::DeepSeekHarness)
        .expect("uninstall dsh stop hook");
    assert!(!dsh_installer.is_installed(PlatformId::DeepSeekHarness));
}

#[test]
fn install_reconciles_and_removes_legacy_sonori_hooks_without_double_broadcast() {
    let tmp = TempDirGuard::new("legacy-sonori-hook-upgrade");
    let installer = HookInstaller::new(&tmp.path);
    let forwarder = b"#!/bin/bash\nexit 0\n";

    // Codex legacy sonori hook alongside a third-party hook.
    let codex_cfg = installer.config_path_for_active(PlatformId::Codex).unwrap();
    fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
    let legacy_codex_cmd = installer.legacy_command_for_event(PlatformId::Codex, "Stop");
    fs::write(
        &codex_cfg,
        serde_json::to_vec_pretty(&serde_json::json!({
            "hooks": {
                "Stop": [
                    { "hooks": [{ "type": "command", "command": legacy_codex_cmd }] },
                    { "hooks": [{ "type": "command", "command": "other-tool" }] }
                ]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(!installer.is_installed(PlatformId::Codex));
    assert!(installer.needs_upgrade(PlatformId::Codex));

    installer
        .install(PlatformId::Codex, forwarder)
        .expect("upgrade codex hook");
    assert!(installer.is_installed(PlatformId::Codex));
    assert!(!installer.needs_upgrade(PlatformId::Codex));
    let codex_text = fs::read_to_string(&codex_cfg).unwrap();
    assert!(!codex_text.contains("sonori-hook.sh"));
    assert!(codex_text.contains("vibebuddy-hook.sh"));
    assert!(codex_text.contains("other-tool"));

    // Antigravity legacy "sonori" group alongside an unrelated group.
    let agy_cfg = installer
        .config_path_for_active(PlatformId::Antigravity)
        .unwrap();
    fs::create_dir_all(agy_cfg.parent().unwrap()).unwrap();
    let legacy_agy_cmd = installer.legacy_command_for_event(PlatformId::Antigravity, "Stop");
    fs::write(
        &agy_cfg,
        serde_json::to_vec_pretty(&serde_json::json!({
            "reminder": { "Stop": [{ "type": "command", "command": "./keep.sh" }] },
            "sonori": { "Stop": [{ "type": "command", "command": legacy_agy_cmd, "timeout": 10 }] }
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(!installer.is_installed(PlatformId::Antigravity));
    assert!(installer.needs_upgrade(PlatformId::Antigravity));

    installer
        .install(PlatformId::Antigravity, forwarder)
        .expect("upgrade antigravity hook");
    assert!(installer.is_installed(PlatformId::Antigravity));
    assert!(!installer.needs_upgrade(PlatformId::Antigravity));
    let agy_val: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&agy_cfg).unwrap()).unwrap();
    assert!(agy_val.get("sonori").is_none());
    assert!(agy_val.get("vibebuddy").is_some());
    assert!(agy_val.get("reminder").is_some());
}
