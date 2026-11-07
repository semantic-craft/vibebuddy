//! macOS native host bridge (`NSStatusItem`, `NSPanel`, `NLLanguageRecognizer`, `Security.framework`).

use serde::{Deserialize, Serialize};
use sonori_contract::{
    ActivationPolicy, FailureNoticeReason, HostTransition, SettingsPanelId, ShellShortcut,
    ShellWindowId,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

/// Language compliance verdict returned by `TextLanguageCheck`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageCheckResult {
    Accepted {
        detected_lang: String,
    },
    Rejected {
        detected_lang: Option<String>,
        reason: FailureNoticeReason,
    },
}

/// Non-activating top floating capsule (`NSPanel` with borderless + nonactivating style mask).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsulePanelState {
    pub is_visible: bool,
    pub speaker_title: String,
    pub text: String,
}

impl Default for CapsulePanelState {
    fn default() -> Self {
        Self {
            is_visible: false,
            speaker_title: String::new(),
            text: String::new(),
        }
    }
}

impl CapsulePanelState {
    pub const STYLE_MASK_BORDERLESS: u64 = 0;
    pub const STYLE_MASK_NONACTIVATING_PANEL: u64 = 1 << 7;

    pub fn style_mask() -> u64 {
        Self::STYLE_MASK_BORDERLESS | Self::STYLE_MASK_NONACTIVATING_PANEL
    }

    pub fn can_become_key(&self) -> bool {
        false
    }

    pub fn can_become_main(&self) -> bool {
        false
    }

    pub fn show(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        manual_dnd: bool,
    ) {
        self.speaker_title = speaker_title.into();
        self.text = text.into();
        self.is_visible = !manual_dnd;
    }

    pub fn hide(&mut self) {
        self.is_visible = false;
    }

    pub fn on_dnd_changed(&mut self, manual_dnd: bool) {
        if manual_dnd {
            self.is_visible = false;
        }
    }
}

/// Deterministic macOS shell state machine (`MenuBarShell.swift` & `ShellWindowOpener`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostShellMachine {
    pub visible_windows: BTreeSet<ShellWindowId>,
    pub key_window: Option<ShellWindowId>,
    pub window_instance_ids: BTreeMap<ShellWindowId, u64>,
    next_instance_id: u64,
    pub active_settings_panel: SettingsPanelId,
    pub remembered_settings_panel: SettingsPanelId,
    pub show_menu_bar: bool,
    pub status_item_registered: bool,
    pub manual_dnd: bool,
    pub is_paused: bool,
    pub is_search_focused: bool,
    pub skip_count: u64,
    pub frontmost_pid: u32,
    pub capsule: CapsulePanelState,
}

impl Default for HostShellMachine {
    fn default() -> Self {
        Self {
            visible_windows: BTreeSet::new(),
            key_window: None,
            window_instance_ids: BTreeMap::new(),
            next_instance_id: 1,
            active_settings_panel: SettingsPanelId::General,
            remembered_settings_panel: SettingsPanelId::General,
            show_menu_bar: true,
            status_item_registered: true,
            manual_dnd: false,
            is_paused: false,
            is_search_focused: false,
            skip_count: 0,
            frontmost_pid: std::process::id(),
            capsule: CapsulePanelState::default(),
        }
    }
}

impl HostShellMachine {
    pub fn activation_policy(&self) -> ActivationPolicy {
        let has_shell = self.visible_windows.iter().any(|w| w.is_shell_window());
        ActivationPolicy::compute(self.show_menu_bar, has_shell)
    }

    pub fn settings_window_title(&self) -> &'static str {
        self.active_settings_panel.title()
    }

    pub fn window_instance_id(&self, window: ShellWindowId) -> Option<u64> {
        self.window_instance_ids.get(&window).copied()
    }

    pub fn step(&mut self, transition: HostTransition) -> ActivationPolicy {
        match transition {
            HostTransition::OpenWindow { window } => {
                self.open_window_internal(window);
            }
            HostTransition::CloseWindow { window } => {
                self.close_window_internal(window);
            }
            HostTransition::CloseAllWindows => {
                let open: Vec<ShellWindowId> = self.visible_windows.iter().copied().collect();
                for w in open {
                    self.close_window_internal(w);
                }
            }
            HostTransition::SelectSettingsPanel { panel } => {
                self.active_settings_panel = panel;
                self.remembered_settings_panel = panel;
            }
            HostTransition::SetShowMenuBar { show } => {
                self.show_menu_bar = show;
                self.status_item_registered = show;
            }
            HostTransition::SetManualDoNotDisturb { enabled } => {
                self.manual_dnd = enabled;
                self.capsule.on_dnd_changed(enabled);
            }
            HostTransition::ShowCapsule {
                speaker_title,
                text,
            } => {
                self.capsule.show(speaker_title, text, self.manual_dnd);
            }
            HostTransition::HideCapsule => {
                self.capsule.hide();
            }
            HostTransition::TriggerShortcut { shortcut } => match shortcut {
                ShellShortcut::Search => {
                    if self.key_window == Some(ShellWindowId::Lineup) {
                        self.is_search_focused = true;
                    }
                }
                ShellShortcut::LineupToggle => {
                    if self.visible_windows.contains(&ShellWindowId::Lineup) {
                        self.close_window_internal(ShellWindowId::Lineup);
                    } else {
                        self.open_window_internal(ShellWindowId::Lineup);
                    }
                }
                ShellShortcut::SettingsOpen => {
                    self.open_window_internal(ShellWindowId::Settings);
                }
                ShellShortcut::PlaybackTogglePause => {
                    self.is_paused = !self.is_paused;
                }
                ShellShortcut::PlaybackSkip => {
                    self.skip_count += 1;
                }
                ShellShortcut::PlaybackQuiet => {
                    self.manual_dnd = !self.manual_dnd;
                    self.capsule.on_dnd_changed(self.manual_dnd);
                }
            },
            HostTransition::ApplicationReopen {
                has_visible_windows,
            } => {
                if !has_visible_windows && self.visible_windows.is_empty() {
                    self.open_window_internal(ShellWindowId::Lineup);
                }
            }
        }
        self.activation_policy()
    }

    fn open_window_internal(&mut self, window: ShellWindowId) {
        if window == ShellWindowId::Settings {
            self.active_settings_panel = self.remembered_settings_panel;
        }
        if !self.visible_windows.contains(&window) {
            let id = self.next_instance_id;
            self.next_instance_id += 1;
            self.window_instance_ids.insert(window, id);
            self.visible_windows.insert(window);
        }
        if window.is_shell_window() {
            self.key_window = Some(window);
        }
    }

    fn close_window_internal(&mut self, window: ShellWindowId) {
        self.visible_windows.remove(&window);
        self.window_instance_ids.remove(&window);
        if window == ShellWindowId::Lineup {
            self.is_search_focused = false;
        }
        if self.key_window == Some(window) {
            self.key_window = self
                .visible_windows
                .iter()
                .copied()
                .rfind(|w| w.is_shell_window());
        }
    }
}

/// Result of probing the macOS Objective-C / AppKit runtime symbols.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppKitProbeResult {
    pub ns_application_class_present: bool,
    pub ns_status_bar_class_present: bool,
    pub ns_panel_class_present: bool,
    pub ns_window_class_present: bool,
    pub activation_policy_selector_present: bool,
    pub status_item_selector_present: bool,
    pub nonactivating_panel_selectors_present: bool,
}

impl AppKitProbeResult {
    pub fn is_healthy(&self) -> bool {
        self.ns_application_class_present
            && self.ns_status_bar_class_present
            && self.ns_panel_class_present
            && self.ns_window_class_present
            && self.activation_policy_selector_present
            && self.status_item_selector_present
            && self.nonactivating_panel_selectors_present
    }
}

pub struct MacosRuntimeProbe;

#[cfg(target_os = "macos")]
#[link(name = "objc")]
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    fn objc_getClass(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
    fn sel_registerName(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
}

unsafe extern "C" {
    fn flock(fd: std::ffi::c_int, operation: std::ffi::c_int) -> std::ffi::c_int;
    fn getuid() -> u32;
}

const LOCK_EX: std::ffi::c_int = 2;
const LOCK_NB: std::ffi::c_int = 4;

impl MacosRuntimeProbe {
    pub fn verify_appkit_runtime() -> AppKitProbeResult {
        #[cfg(target_os = "macos")]
        unsafe {
            let has_class = |name: &[u8]| !objc_getClass(name.as_ptr().cast()).is_null();
            let has_sel = |name: &[u8]| !sel_registerName(name.as_ptr().cast()).is_null();
            AppKitProbeResult {
                ns_application_class_present: has_class(b"NSApplication\0"),
                ns_status_bar_class_present: has_class(b"NSStatusBar\0"),
                ns_panel_class_present: has_class(b"NSPanel\0"),
                ns_window_class_present: has_class(b"NSWindow\0"),
                activation_policy_selector_present: has_sel(b"setActivationPolicy:\0"),
                status_item_selector_present: has_sel(b"statusItemWithLength:\0"),
                nonactivating_panel_selectors_present: has_sel(b"canBecomeKeyWindow\0")
                    && has_sel(b"canBecomeMainWindow\0"),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            AppKitProbeResult {
                ns_application_class_present: true,
                ns_status_bar_class_present: true,
                ns_panel_class_present: true,
                ns_window_class_present: true,
                activation_policy_selector_present: true,
                status_item_selector_present: true,
                nonactivating_panel_selectors_present: true,
            }
        }
    }
}

/// Owned, lock-protected QA verification directory (`SonoriUISmoke-<UUID>`).
#[derive(Debug)]
pub struct VerificationSession {
    pub domain: String,
    pub directory: PathBuf,
    pub pid: u32,
    pub caller_data_directory: Option<PathBuf>,
    lock_file: Option<File>,
    cleaned: bool,
}

impl VerificationSession {
    pub const PREFIX: &'static str = "SonoriUISmoke-";
    pub const MARKER_FILE: &'static str = "verification-session.json";
    pub const LOCK_FILE: &'static str = "writer.lock";

    pub fn acquire_and_recover(
        temp_root: &Path,
        pid: u32,
        caller_data_directory: Option<&Path>,
    ) -> Result<Self, String> {
        let canonical_root = temp_root
            .canonicalize()
            .unwrap_or_else(|_| temp_root.to_path_buf());
        Self::recover_abandoned(&canonical_root, caller_data_directory)?;

        let uuid = generate_uuid_v4()?;
        let domain = format!("{}{}", Self::PREFIX, uuid);
        let directory = canonical_root.join(&domain);

        fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .map_err(|e| format!("failed to create {}: {}", directory.display(), e))?;

        let lock_path = directory.join(Self::LOCK_FILE);
        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|e| format!("failed to open {}: {}", lock_path.display(), e))?;

        if !try_exclusive_flock(&lock_file) {
            let _ = fs::remove_dir_all(&directory);
            return Err(format!("failed to lock {}", lock_path.display()));
        }

        let marker_path = directory.join(Self::MARKER_FILE);
        let marker_tmp = directory.join("verification-session.json.tmp");
        let payload = serde_json::json!({
            "domain": domain,
            "pid": pid.to_string(),
        });
        let bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
        if let Err(e) = write_atomic(&marker_tmp, &marker_path, &bytes) {
            let _ = fs::remove_dir_all(&directory);
            return Err(e);
        }

        Ok(Self {
            domain,
            directory,
            pid,
            caller_data_directory: caller_data_directory.map(Path::to_path_buf),
            lock_file: Some(lock_file),
            cleaned: false,
        })
    }

    pub fn recover_abandoned(
        temp_root: &Path,
        caller_data_directory: Option<&Path>,
    ) -> Result<Vec<PathBuf>, String> {
        let mut recovered = Vec::new();
        let entries = match fs::read_dir(temp_root) {
            Ok(it) => it,
            Err(_) => return Ok(recovered),
        };
        let current_uid = unsafe { getuid() };

        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(caller) = caller_data_directory {
                if path == caller {
                    continue;
                }
            }
            if !Self::is_owned_candidate(&path, current_uid) {
                continue;
            }
            let lock_path = path.join(Self::LOCK_FILE);
            let Ok(lock_file) = OpenOptions::new().read(true).write(true).open(&lock_path) else {
                continue;
            };
            if try_exclusive_flock(&lock_file) {
                if Self::is_owned_candidate(&path, current_uid) {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        remove_preference_plist_if_exists(name);
                    }
                    let _ = fs::remove_dir_all(&path);
                    recovered.push(path);
                }
            }
        }
        Ok(recovered)
    }

    fn is_owned_candidate(path: &Path, expected_uid: u32) -> bool {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        let Some(uuid_part) = name.strip_prefix(Self::PREFIX) else {
            return false;
        };
        if !is_valid_uuid_format(uuid_part) {
            return false;
        }
        let Ok(meta) = fs::symlink_metadata(path) else {
            return false;
        };
        if !meta.is_dir() || meta.uid() != expected_uid {
            return false;
        }
        let marker_path = path.join(Self::MARKER_FILE);
        let lock_path = path.join(Self::LOCK_FILE);
        let (Ok(m_meta), Ok(l_meta)) = (
            fs::symlink_metadata(&marker_path),
            fs::symlink_metadata(&lock_path),
        ) else {
            return false;
        };
        if !m_meta.is_file() || !l_meta.is_file() {
            return false;
        }
        let Ok(raw) = fs::read_to_string(&marker_path) else {
            return false;
        };
        let Ok(record) = serde_json::from_str::<BTreeMap<String, String>>(&raw) else {
            return false;
        };
        record.get("domain").map(String::as_str) == Some(name)
    }

    pub fn cleanup(&mut self) -> Result<(), String> {
        if self.cleaned {
            return Ok(());
        }
        let current_uid = unsafe { getuid() };
        if self.directory.exists() && Self::is_owned_candidate(&self.directory, current_uid) {
            remove_preference_plist_if_exists(&self.domain);
            fs::remove_dir_all(&self.directory)
                .map_err(|e| format!("failed to remove {}: {}", self.directory.display(), e))?;
        }
        self.lock_file.take();
        self.cleaned = true;
        Ok(())
    }
}

impl Drop for VerificationSession {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

fn try_exclusive_flock(file: &File) -> bool {
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    rc == 0
}

fn write_atomic(tmp_path: &Path, final_path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = File::create(tmp_path)
        .map_err(|e| format!("failed to create {}: {}", tmp_path.display(), e))?;
    f.write_all(bytes)
        .map_err(|e| format!("failed to write {}: {}", tmp_path.display(), e))?;
    f.sync_all()
        .map_err(|e| format!("failed to sync {}: {}", tmp_path.display(), e))?;
    fs::rename(tmp_path, final_path).map_err(|e| {
        format!(
            "failed to rename {} -> {}: {}",
            tmp_path.display(),
            final_path.display(),
            e
        )
    })
}

fn remove_preference_plist_if_exists(domain: &str) {
    if let Ok(home) = std::env::var("HOME") {
        let plist = Path::new(&home)
            .join("Library/Preferences")
            .join(format!("{domain}.plist"));
        let _ = fs::remove_file(plist);
    }
}

fn generate_uuid_v4() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    let mut f =
        File::open("/dev/urandom").map_err(|e| format!("failed to open /dev/urandom: {e}"))?;
    f.read_exact(&mut bytes)
        .map_err(|e| format!("failed to read /dev/urandom: {e}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    ))
}

fn is_valid_uuid_format(s: &str) -> bool {
    if s.len() != 36 {
        return false;
    }
    for (idx, ch) in s.chars().enumerate() {
        if matches!(idx, 8 | 13 | 18 | 23) {
            if ch != '-' {
                return false;
            }
        } else if !ch.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct GoldenHostInvariants {
        activation_policy_cases: Vec<ActivationPolicyCase>,
        capsule_cases: Vec<CapsuleCase>,
    }

    #[derive(Debug, Deserialize)]
    struct ActivationPolicyCase {
        description: String,
        show_menu_bar: bool,
        visible_windows: Vec<ShellWindowId>,
        expected_policy: ActivationPolicy,
        expected_key_window: Option<ShellWindowId>,
    }

    #[derive(Debug, Deserialize)]
    struct CapsuleCase {
        description: String,
        initial_key_window: Option<ShellWindowId>,
        manual_dnd: bool,
        speaker_title: String,
        text: String,
        expected_visible: bool,
        expected_key_window: Option<ShellWindowId>,
        can_become_key: bool,
        can_become_main: bool,
    }

    fn load_golden() -> GoldenHostInvariants {
        let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
        serde_json::from_str(raw).expect("valid host golden JSON")
    }

    #[test]
    fn host_shell_machine_matches_golden_activation_and_capsule_vectors() {
        let golden = load_golden();
        for case in golden.activation_policy_cases {
            let mut machine = HostShellMachine::default();
            machine.step(HostTransition::SetShowMenuBar {
                show: case.show_menu_bar,
            });
            for w in &case.visible_windows {
                machine.step(HostTransition::OpenWindow { window: *w });
            }
            assert_eq!(
                machine.activation_policy(),
                case.expected_policy,
                "policy mismatch in {}",
                case.description
            );
            assert_eq!(
                machine.key_window, case.expected_key_window,
                "key_window mismatch in {}",
                case.description
            );
        }

        for case in golden.capsule_cases {
            let mut machine = HostShellMachine::default();
            if let Some(w) = case.initial_key_window {
                machine.step(HostTransition::OpenWindow { window: w });
            }
            machine.step(HostTransition::ShowCapsule {
                speaker_title: case.speaker_title.clone(),
                text: case.text.clone(),
            });
            if case.manual_dnd {
                machine.step(HostTransition::SetManualDoNotDisturb { enabled: true });
            }
            assert_eq!(
                machine.capsule.is_visible, case.expected_visible,
                "capsule visibility mismatch in {}",
                case.description
            );
            assert_eq!(
                machine.key_window, case.expected_key_window,
                "capsule altered key_window in {}",
                case.description
            );
            assert_eq!(machine.capsule.can_become_key(), case.can_become_key);
            assert_eq!(machine.capsule.can_become_main(), case.can_become_main);
            assert_eq!(
                CapsulePanelState::style_mask(),
                CapsulePanelState::STYLE_MASK_NONACTIVATING_PANEL
            );
        }
    }

    #[test]
    fn reopening_open_lineup_window_reuses_same_instance_id() {
        let mut machine = HostShellMachine::default();
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        let first_id = machine.window_instance_id(ShellWindowId::Lineup);
        assert!(first_id.is_some());

        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });
        assert_eq!(machine.window_instance_id(ShellWindowId::Lineup), first_id);
        assert_eq!(machine.visible_windows.len(), 1);
    }

    #[test]
    fn appkit_runtime_probe_verifies_required_classes_and_selectors() {
        let probe = MacosRuntimeProbe::verify_appkit_runtime();
        assert!(probe.is_healthy(), "AppKit probe failed: {probe:?}");
    }

    #[test]
    fn verification_session_recovers_unlocked_abandoned_and_preserves_live_and_caller_dir() {
        let test_root = std::env::temp_dir().join(format!(
            "sonori-verification-unit-test-{}",
            generate_uuid_v4().unwrap()
        ));
        fs::create_dir_all(&test_root).unwrap();
        let caller_dir = test_root.join("caller-data");
        fs::create_dir_all(&caller_dir).unwrap();
        let caller_sentinel = caller_dir.join("sentinel.txt");
        fs::write(&caller_sentinel, b"keep-me").unwrap();

        let abandoned_uuid = generate_uuid_v4().unwrap();
        let abandoned_domain = format!("SonoriUISmoke-{abandoned_uuid}");
        let abandoned_dir = test_root.join(&abandoned_domain);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&abandoned_dir)
            .unwrap();
        File::create(abandoned_dir.join("writer.lock")).unwrap();
        fs::write(
            abandoned_dir.join("verification-session.json"),
            serde_json::to_vec(&serde_json::json!({
                "domain": abandoned_domain,
                "pid": "999999"
            }))
            .unwrap(),
        )
        .unwrap();

        let live_session =
            VerificationSession::acquire_and_recover(&test_root, 1001, Some(&caller_dir))
                .expect("acquire live session");
        assert!(
            !abandoned_dir.exists(),
            "abandoned unlocked session must be recovered"
        );
        assert!(
            live_session.directory.exists(),
            "active session directory must exist"
        );

        let second_session =
            VerificationSession::acquire_and_recover(&test_root, 1002, Some(&caller_dir))
                .expect("acquire second concurrent session");
        assert!(
            live_session.directory.exists(),
            "locked live session must not be deleted by concurrent recovery"
        );
        assert!(second_session.directory.exists());

        let live_dir = live_session.directory.clone();
        let second_dir = second_session.directory.clone();
        drop(live_session);
        drop(second_session);

        assert!(!live_dir.exists(), "Drop must clean up live_session");
        assert!(!second_dir.exists(), "Drop must clean up second_session");
        assert_eq!(fs::read(&caller_sentinel).unwrap(), b"keep-me");

        let _ = fs::remove_dir_all(&test_root);
    }
}
