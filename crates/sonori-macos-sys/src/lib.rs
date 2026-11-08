//! macOS native host bridge (`NSStatusItem`, `NSPanel`, `NLLanguageRecognizer`, `Security.framework`).

use serde::{Deserialize, Serialize};
use sonori_contract::{
    ActivationPolicy, CredentialMutationError, CredentialReadStatus, FailureNoticeReason,
    GenerationId, HostTransition, RepairOutcome, SettingsPanelId, ShellShortcut, ShellWindowId,
    TextLanguageEvaluation, VoiceProvider,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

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

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl ScreenRect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[inline]
    pub const fn mid_x(self) -> f32 {
        self.x + self.width * 0.5
    }

    #[inline]
    pub const fn max_y(self) -> f32 {
        self.y + self.height
    }
}

/// Non-activating top floating capsule (`NSPanel` with borderless + nonactivating style mask).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsulePanelState {
    pub is_visible: bool,
    pub speaker_title: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_platform: Option<String>,
    #[serde(default)]
    pub dismissal_generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown_at_secs: Option<i64>,
}

impl Default for CapsulePanelState {
    fn default() -> Self {
        Self {
            is_visible: false,
            speaker_title: String::new(),
            text: String::new(),
            source_platform: None,
            dismissal_generation: 0,
            shown_at_secs: None,
        }
    }
}

impl CapsulePanelState {
    pub const STYLE_MASK_BORDERLESS: u64 = 0;
    pub const STYLE_MASK_NONACTIVATING_PANEL: u64 = 1 << 7;
    pub const AUTO_DISMISS_SECS: i64 = 4;
    pub const DEFAULT_WIDTH: f32 = 520.0;
    pub const DEFAULT_HEIGHT: f32 = 48.0;
    pub const TOP_OFFSET: f32 = 80.0;
    pub const HORIZONTAL_MARGIN: f32 = 32.0;

    pub fn style_mask() -> u64 {
        Self::STYLE_MASK_BORDERLESS | Self::STYLE_MASK_NONACTIVATING_PANEL
    }

    pub fn can_become_key(&self) -> bool {
        false
    }

    pub fn can_become_main(&self) -> bool {
        false
    }

    pub fn compute_frame(&self, visible_frame: ScreenRect) -> ScreenRect {
        let width = Self::DEFAULT_WIDTH
            .min((visible_frame.width - Self::HORIZONTAL_MARGIN).max(120.0));
        let x = visible_frame.mid_x() - width * 0.5;
        let y = visible_frame.max_y() - Self::TOP_OFFSET;
        ScreenRect::new(x, y, width, Self::DEFAULT_HEIGHT)
    }

    pub fn show(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        manual_dnd: bool,
    ) {
        self.dismissal_generation = self.dismissal_generation.saturating_add(1);
        self.speaker_title = speaker_title.into();
        self.text = text.into();
        self.source_platform = None;
        self.shown_at_secs = None;
        self.is_visible = !manual_dnd;
    }

    pub fn show_timed(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        source_platform: Option<String>,
        manual_dnd: bool,
        now_secs: i64,
    ) -> GenerationId {
        self.dismissal_generation = self.dismissal_generation.saturating_add(1);
        self.speaker_title = speaker_title.into();
        self.text = text.into();
        self.source_platform = source_platform;
        self.is_visible = !manual_dnd;
        self.shown_at_secs = if manual_dnd { None } else { Some(now_secs) };
        GenerationId(self.dismissal_generation)
    }

    pub fn expire_if_due(&mut self, generation: GenerationId, now_secs: i64) -> bool {
        if self.is_visible
            && self.dismissal_generation == generation.0
            && self
                .shown_at_secs
                .is_some_and(|shown_at| now_secs - shown_at >= Self::AUTO_DISMISS_SECS)
        {
            self.hide();
            true
        } else {
            false
        }
    }

    pub fn hide(&mut self) {
        self.is_visible = false;
        self.shown_at_secs = None;
    }

    pub fn on_dnd_changed(&mut self, manual_dnd: bool) {
        if manual_dnd {
            self.hide();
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

    pub fn is_menu_panel_open(&self) -> bool {
        self.visible_windows
            .contains(&ShellWindowId::MenuPanelPreview)
    }

    pub fn toggle_menu_panel(&mut self) -> bool {
        if self.is_menu_panel_open() {
            self.close_window_internal(ShellWindowId::MenuPanelPreview);
            false
        } else {
            self.open_window_internal(ShellWindowId::MenuPanelPreview);
            true
        }
    }

    pub fn dismiss_menu_panel(&mut self) -> bool {
        if self.is_menu_panel_open() {
            self.close_window_internal(ShellWindowId::MenuPanelPreview);
            true
        } else {
            false
        }
    }

    pub fn show_capsule_with_auto_dismiss(
        &mut self,
        speaker_title: impl Into<String>,
        text: impl Into<String>,
        source_platform: Option<String>,
        now_secs: i64,
    ) -> GenerationId {
        self.capsule.show_timed(
            speaker_title,
            text,
            source_platform,
            self.manual_dnd,
            now_secs,
        )
    }

    pub fn expire_capsule_if_due(&mut self, generation: GenerationId, now_secs: i64) -> bool {
        self.capsule.expire_if_due(generation, now_secs)
    }

    fn open_window_internal(&mut self, window: ShellWindowId) {
        if window.is_shell_window() {
            self.visible_windows.remove(&ShellWindowId::MenuPanelPreview);
            self.window_instance_ids
                .remove(&ShellWindowId::MenuPanelPreview);
        }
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
#[link(name = "Foundation", kind = "framework")]
#[link(name = "NaturalLanguage", kind = "framework")]
#[link(name = "Security", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    fn objc_getClass(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
    fn sel_registerName(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut std::ffi::c_void;
    fn objc_autoreleasePoolPop(pool: *mut std::ffi::c_void);
    fn SecItemCopyMatching(
        query: *const std::ffi::c_void,
        result: *mut *const std::ffi::c_void,
    ) -> i32;
    fn SecItemAdd(
        attributes: *const std::ffi::c_void,
        result: *mut *const std::ffi::c_void,
    ) -> i32;
    fn SecItemUpdate(
        query: *const std::ffi::c_void,
        attributes_to_update: *const std::ffi::c_void,
    ) -> i32;
    fn SecItemDelete(query: *const std::ffi::c_void) -> i32;
    static kSecClass: *const std::ffi::c_void;
    static kSecClassGenericPassword: *const std::ffi::c_void;
    static kSecAttrService: *const std::ffi::c_void;
    static kSecAttrAccount: *const std::ffi::c_void;
    static kSecAttrLabel: *const std::ffi::c_void;
    static kSecValueData: *const std::ffi::c_void;
    static kSecReturnData: *const std::ffi::c_void;
    static kSecReturnAttributes: *const std::ffi::c_void;
    static kSecMatchLimit: *const std::ffi::c_void;
    static kSecMatchLimitOne: *const std::ffi::c_void;
    static kCFBooleanTrue: *const std::ffi::c_void;
    fn CFRelease(cf: *const std::ffi::c_void);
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

    pub fn verify_natural_language_and_security_runtime() -> bool {
        #[cfg(target_os = "macos")]
        unsafe {
            let nl_cls = objc_getClass(b"NLLanguageRecognizer\0".as_ptr().cast());
            let dom_sel = sel_registerName(b"dominantLanguageForString:\0".as_ptr().cast());
            let sec_fn = SecItemCopyMatching as *const ();
            !nl_cls.is_null()
                && !dom_sel.is_null()
                && !sec_fn.is_null()
                && !kSecClassGenericPassword.is_null()
                && !kCFBooleanTrue.is_null()
        }
        #[cfg(not(target_os = "macos"))]
        {
            true
        }
    }

    pub fn verify_av_speech_runtime() -> AvSpeechRuntimeProbe {
        #[cfg(target_os = "macos")]
        unsafe {
            let has_class = |name: &[u8]| !objc_getClass(name.as_ptr().cast()).is_null();
            let has_sel = |name: &[u8]| !sel_registerName(name.as_ptr().cast()).is_null();
            AvSpeechRuntimeProbe {
                has_synthesizer_class: has_class(b"AVSpeechSynthesizer\0"),
                has_utterance_class: has_class(b"AVSpeechUtterance\0"),
                has_voice_class: has_class(b"AVSpeechSynthesisVoice\0"),
                has_speak_utterance_sel: has_sel(b"speakUtterance:\0"),
                has_stop_speaking_sel: has_sel(b"stopSpeakingAtBoundary:\0"),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            AvSpeechRuntimeProbe {
                has_synthesizer_class: true,
                has_utterance_class: true,
                has_voice_class: true,
                has_speak_utterance_sel: true,
                has_stop_speaking_sel: true,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvSpeechRuntimeProbe {
    pub has_synthesizer_class: bool,
    pub has_utterance_class: bool,
    pub has_voice_class: bool,
    pub has_speak_utterance_sel: bool,
    pub has_stop_speaking_sel: bool,
}

impl AvSpeechRuntimeProbe {
    pub fn is_healthy(&self) -> bool {
        self.has_synthesizer_class
            && self.has_utterance_class
            && self.has_voice_class
            && self.has_speak_utterance_sel
            && self.has_stop_speaking_sel
    }
}

pub struct AppKitHostBridge;

impl AppKitHostBridge {
    pub fn apply_activation_policy(policy: ActivationPolicy) -> bool {
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendNoArgObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendIsizeBool = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                isize,
            ) -> i8;

            let ns_app_cls = objc_getClass(b"NSApplication\0".as_ptr().cast());
            let sel_shared = sel_registerName(b"sharedApplication\0".as_ptr().cast());
            let sel_set_policy = sel_registerName(b"setActivationPolicy:\0".as_ptr().cast());
            if ns_app_cls.is_null() || sel_shared.is_null() || sel_set_policy.is_null() {
                return false;
            }
            let msg_shared: MsgSendNoArgObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_set: MsgSendIsizeBool =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let app = msg_shared(ns_app_cls, sel_shared);
            if app.is_null() {
                return false;
            }
            let raw_policy: isize = match policy {
                ActivationPolicy::Regular => 0,
                ActivationPolicy::Accessory => 1,
            };
            msg_set(app, sel_set_policy, raw_policy) != 0
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = policy;
            true
        }
    }
}

pub struct NativeEventLoopBridge;

impl NativeEventLoopBridge {
    pub fn apply_activation_policy(policy: ActivationPolicy) -> bool {
        AppKitHostBridge::apply_activation_policy(policy)
    }

    pub fn pump_main_run_loop_briefly(duration: Duration) -> bool {
        let probe = MacosRuntimeProbe::verify_appkit_runtime();
        if !probe.is_healthy() {
            return false;
        }
        let capped = duration.min(Duration::from_millis(25));
        if !capped.is_zero() {
            std::thread::sleep(capped);
        }
        true
    }
}

pub struct MacosLanguageRecognizer;

impl MacosLanguageRecognizer {
    pub fn dominant_language(text: &str) -> Option<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendPtrArg = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_char,
            ) -> *const std::ffi::c_void;
            type MsgSendObjArg = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendNoArgCstr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_char;

            let sanitized = if trimmed.contains('\0') {
                std::borrow::Cow::Owned(trimmed.replace('\0', " "))
            } else {
                std::borrow::Cow::Borrowed(trimmed)
            };
            let Ok(c_text) = std::ffi::CString::new(sanitized.as_ref()) else {
                return None;
            };

            let pool = objc_autoreleasePoolPush();
            let ns_string_cls = objc_getClass(b"NSString\0".as_ptr().cast());
            let sel_str_utf8 = sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast());
            let nl_cls = objc_getClass(b"NLLanguageRecognizer\0".as_ptr().cast());
            let sel_dom = sel_registerName(b"dominantLanguageForString:\0".as_ptr().cast());
            let sel_utf8 = sel_registerName(b"UTF8String\0".as_ptr().cast());

            if ns_string_cls.is_null() || nl_cls.is_null() {
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let msg_send_ptr: MsgSendPtrArg =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_send_obj: MsgSendObjArg =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_send_cstr: MsgSendNoArgCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let ns_str = msg_send_ptr(ns_string_cls, sel_str_utf8, c_text.as_ptr());
            if ns_str.is_null() {
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let lang_obj = msg_send_obj(nl_cls, sel_dom, ns_str);
            if lang_obj.is_null() {
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let utf8_ptr = msg_send_cstr(lang_obj, sel_utf8);
            let result = if utf8_ptr.is_null() {
                None
            } else {
                let raw = std::ffi::CStr::from_ptr(utf8_ptr)
                    .to_string_lossy()
                    .into_owned();
                if raw.is_empty() || raw.eq_ignore_ascii_case("und") {
                    None
                } else {
                    Some(raw)
                }
            };
            objc_autoreleasePoolPop(pool);
            result
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }
}

pub struct TextLanguageCheck;

impl TextLanguageCheck {
    pub fn normalize_primary_subtag(tag: &str) -> Option<String> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return None;
        }
        let primary = trimmed.split(['-', '_']).next().unwrap_or("");
        if primary.is_empty() || !primary.chars().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        Some(primary.to_ascii_lowercase())
    }

    pub fn matches_dominant_subtag(dominant: &str, target_primary: &str) -> bool {
        let dom_lower = dominant.trim().to_ascii_lowercase();
        if dom_lower.is_empty() {
            return false;
        }
        let dom_primary =
            Self::normalize_primary_subtag(&dom_lower).unwrap_or_else(|| dom_lower.clone());
        match target_primary {
            "ja" => dom_primary == "ja",
            "en" => dom_primary == "en",
            "ko" => dom_primary == "ko",
            "zh" => {
                matches!(dom_lower.as_str(), "zh" | "zh-hans" | "zh-hant" | "yue")
                    || matches!(dom_primary.as_str(), "zh" | "yue")
            }
            other => dom_primary == other,
        }
    }

    pub fn contains_hiragana(text: &str) -> bool {
        text.chars().any(|c| ('\u{3040}'..='\u{309F}').contains(&c))
    }

    pub fn strip_proper_nouns_and_versions(text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;

        let is_word_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let is_token_cont =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '+' | '-');

        while i < chars.len() {
            let prev_is_word = i > 0 && is_word_char(chars[i - 1]);
            let ch = chars[i];
            let starts_stripped_token = !prev_is_word
                && (ch.is_ascii_uppercase()
                    || ch.is_ascii_digit()
                    || (matches!(ch, 'v' | 'V')
                        && i + 1 < chars.len()
                        && chars[i + 1].is_ascii_digit()));

            if starts_stripped_token {
                let mut end = i + 1;
                while end < chars.len() && is_token_cont(chars[end]) {
                    end += 1;
                }
                out.push(' ');
                i = end;
            } else {
                out.push(ch);
                i += 1;
            }
        }

        let mut collapsed = String::with_capacity(out.len());
        let mut last_was_space = false;
        for c in out.chars() {
            if c.is_whitespace() {
                if !last_was_space {
                    collapsed.push(' ');
                    last_was_space = true;
                }
            } else {
                collapsed.push(c);
                last_was_space = false;
            }
        }
        collapsed.trim().to_string()
    }

    pub fn evaluate(text: &str, target: &str) -> TextLanguageEvaluation {
        Self::evaluate_with(text, target, MacosLanguageRecognizer::dominant_language)
    }

    pub fn evaluate_with<F>(text: &str, target: &str, recognizer: F) -> TextLanguageEvaluation
    where
        F: Fn(&str) -> Option<String>,
    {
        let Some(target_primary) = Self::normalize_primary_subtag(target) else {
            return TextLanguageEvaluation {
                accepted: true,
                target_language: String::new(),
                initial_language: None,
                retry_language: None,
            };
        };

        let trimmed = text.trim();
        if trimmed.is_empty() {
            return TextLanguageEvaluation {
                accepted: false,
                target_language: target_primary,
                initial_language: None,
                retry_language: None,
            };
        }

        let initial = recognizer(trimmed);
        if initial
            .as_deref()
            .is_some_and(|dom| Self::matches_dominant_subtag(dom, &target_primary))
        {
            return TextLanguageEvaluation {
                accepted: true,
                target_language: target_primary,
                initial_language: initial,
                retry_language: None,
            };
        }

        if target_primary == "ja" && Self::contains_hiragana(trimmed) {
            let stripped = Self::strip_proper_nouns_and_versions(trimmed);
            if !stripped.is_empty() && stripped != trimmed {
                let retry = recognizer(&stripped);
                let accepted = retry
                    .as_deref()
                    .is_some_and(|dom| Self::matches_dominant_subtag(dom, &target_primary));
                return TextLanguageEvaluation {
                    accepted,
                    target_language: target_primary,
                    initial_language: initial,
                    retry_language: retry,
                };
            }
        }

        TextLanguageEvaluation {
            accepted: false,
            target_language: target_primary,
            initial_language: initial,
            retry_language: None,
        }
    }

    pub fn check_for_playback(text: &str, target: &str) -> LanguageCheckResult {
        let eval = Self::evaluate(text, target);
        if eval.accepted {
            let detected_lang = eval
                .retry_language
                .or(eval.initial_language)
                .unwrap_or(eval.target_language);
            LanguageCheckResult::Accepted { detected_lang }
        } else {
            let detected_lang = eval.retry_language.or(eval.initial_language);
            LanguageCheckResult::Rejected {
                detected_lang,
                reason: FailureNoticeReason::LanguageOrVoice,
            }
        }
    }
}

pub const GEMINI_CREDENTIAL_ID: &str = "DC63C538-1777-41E8-BFC6-606553C670CE";

pub const ERR_SEC_SUCCESS: i32 = 0;
pub const ERR_SEC_USER_CANCELED: i32 = -128;
pub const ERR_SEC_AUTH_FAILED: i32 = -25293;
pub const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;
pub const ERR_SEC_INTERACTION_NOT_ALLOWED: i32 = -25308;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "slot", content = "id", rename_all = "camelCase")]
pub enum CredentialSlot {
    Voice(VoiceProvider),
    TextService(String),
}

impl CredentialSlot {
    pub const EXPECTED_LABEL: &'static str = "Sonori";

    pub fn gemini_summary() -> Self {
        Self::TextService(GEMINI_CREDENTIAL_ID.to_string())
    }

    pub fn service(&self) -> String {
        match self {
            Self::Voice(provider) => format!("com.sonori.agentvoice.voice.{}", provider.slug()),
            Self::TextService(_) => "com.sonori.agentvoice.text-service".to_string(),
        }
    }

    pub fn account(&self) -> &str {
        match self {
            Self::Voice(_) => "api-key",
            Self::TextService(id) => id.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeychainRecord {
    pub value: String,
    pub label: Option<String>,
}

pub trait KeychainBackend: Send + Sync {
    fn copy_matching(&self, service: &str, account: &str) -> Result<KeychainRecord, i32>;
    fn upsert(&self, service: &str, account: &str, label: &str, value: &str) -> Result<(), i32>;
    fn delete(&self, service: &str, account: &str) -> Result<(), i32>;
}

pub struct SecurityFrameworkKeychain;

#[cfg(target_os = "macos")]
impl SecurityFrameworkKeychain {
    unsafe fn ns_string(s: &str) -> *const std::ffi::c_void {
        type MsgSendBytesLenEnc = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
            *const std::ffi::c_void,
            usize,
            usize,
        ) -> *const std::ffi::c_void;
        type MsgSendNoArg = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
        ) -> *const std::ffi::c_void;

        let cls = unsafe { objc_getClass(b"NSString\0".as_ptr().cast()) };
        let alloc_sel = unsafe { sel_registerName(b"alloc\0".as_ptr().cast()) };
        let init_sel =
            unsafe { sel_registerName(b"initWithBytes:length:encoding:\0".as_ptr().cast()) };
        let autorelease_sel = unsafe { sel_registerName(b"autorelease\0".as_ptr().cast()) };
        let msg_no_arg: MsgSendNoArg =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let msg_init: MsgSendBytesLenEnc =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let allocated = unsafe { msg_no_arg(cls, alloc_sel) };
        let initialized =
            unsafe { msg_init(allocated, init_sel, s.as_ptr().cast(), s.len(), 4) };
        unsafe { msg_no_arg(initialized, autorelease_sel) }
    }

    unsafe fn ns_data(s: &str) -> *const std::ffi::c_void {
        type MsgSendBytesLen = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
            *const std::ffi::c_void,
            usize,
        ) -> *const std::ffi::c_void;
        let cls = unsafe { objc_getClass(b"NSData\0".as_ptr().cast()) };
        let sel = unsafe { sel_registerName(b"dataWithBytes:length:\0".as_ptr().cast()) };
        let msg: MsgSendBytesLen =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { msg(cls, sel, s.as_ptr().cast(), s.len()) }
    }

    unsafe fn new_mutable_dict() -> *const std::ffi::c_void {
        type MsgSendNoArg = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
        ) -> *const std::ffi::c_void;
        let cls = unsafe { objc_getClass(b"NSMutableDictionary\0".as_ptr().cast()) };
        let sel = unsafe { sel_registerName(b"dictionary\0".as_ptr().cast()) };
        let msg: MsgSendNoArg =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { msg(cls, sel) }
    }

    unsafe fn dict_set(
        dict: *const std::ffi::c_void,
        key: *const std::ffi::c_void,
        val: *const std::ffi::c_void,
    ) {
        type MsgSendSet = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
            *const std::ffi::c_void,
            *const std::ffi::c_void,
        );
        if !dict.is_null() && !key.is_null() && !val.is_null() {
            let sel = unsafe { sel_registerName(b"setObject:forKey:\0".as_ptr().cast()) };
            let msg: MsgSendSet =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            unsafe { msg(dict, sel, val, key) };
        }
    }

    unsafe fn dict_get(
        dict: *const std::ffi::c_void,
        key: *const std::ffi::c_void,
    ) -> *const std::ffi::c_void {
        type MsgSendGet = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
            *const std::ffi::c_void,
        ) -> *const std::ffi::c_void;
        if dict.is_null() || key.is_null() {
            return std::ptr::null();
        }
        let sel = unsafe { sel_registerName(b"objectForKey:\0".as_ptr().cast()) };
        let msg: MsgSendGet =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { msg(dict, sel, key) }
    }

    unsafe fn base_query(service: &str, account: &str) -> *const std::ffi::c_void {
        let dict = unsafe { Self::new_mutable_dict() };
        unsafe {
            Self::dict_set(dict, kSecClass, kSecClassGenericPassword);
            Self::dict_set(dict, kSecAttrService, Self::ns_string(service));
            Self::dict_set(dict, kSecAttrAccount, Self::ns_string(account));
        }
        dict
    }
}

impl KeychainBackend for SecurityFrameworkKeychain {
    fn copy_matching(&self, service: &str, account: &str) -> Result<KeychainRecord, i32> {
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendPtr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const u8;
            type MsgSendLen =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> usize;
            type MsgSendCstr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_char;

            let pool = objc_autoreleasePoolPush();
            let query = Self::base_query(service, account);
            Self::dict_set(query, kSecReturnData, kCFBooleanTrue);
            Self::dict_set(query, kSecReturnAttributes, kCFBooleanTrue);
            Self::dict_set(query, kSecMatchLimit, kSecMatchLimitOne);

            let mut result: *const std::ffi::c_void = std::ptr::null();
            let status = SecItemCopyMatching(query, &mut result);
            if status != ERR_SEC_SUCCESS || result.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err(if status == ERR_SEC_SUCCESS {
                    ERR_SEC_ITEM_NOT_FOUND
                } else {
                    status
                });
            }

            let data_obj = Self::dict_get(result, kSecValueData);
            let label_obj = Self::dict_get(result, kSecAttrLabel);

            let value = if data_obj.is_null() {
                String::new()
            } else {
                let bytes_sel = sel_registerName(b"bytes\0".as_ptr().cast());
                let len_sel = sel_registerName(b"length\0".as_ptr().cast());
                let msg_ptr: MsgSendPtr =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let msg_len: MsgSendLen =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let ptr = msg_ptr(data_obj, bytes_sel);
                let len = msg_len(data_obj, len_sel);
                if ptr.is_null() || len == 0 {
                    String::new()
                } else {
                    let slice = std::slice::from_raw_parts(ptr, len);
                    String::from_utf8_lossy(slice).into_owned()
                }
            };

            let label = if label_obj.is_null() {
                None
            } else {
                let utf8_sel = sel_registerName(b"UTF8String\0".as_ptr().cast());
                let msg_cstr: MsgSendCstr =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let c_ptr = msg_cstr(label_obj, utf8_sel);
                if c_ptr.is_null() {
                    None
                } else {
                    Some(
                        std::ffi::CStr::from_ptr(c_ptr)
                            .to_string_lossy()
                            .into_owned(),
                    )
                }
            };

            CFRelease(result);
            objc_autoreleasePoolPop(pool);
            Ok(KeychainRecord { value, label })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (service, account);
            Err(ERR_SEC_ITEM_NOT_FOUND)
        }
    }

    fn upsert(&self, service: &str, account: &str, label: &str, value: &str) -> Result<(), i32> {
        #[cfg(target_os = "macos")]
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let add_query = Self::base_query(service, account);
            Self::dict_set(add_query, kSecAttrLabel, Self::ns_string(label));
            Self::dict_set(add_query, kSecValueData, Self::ns_data(value));

            let add_status = SecItemAdd(add_query, std::ptr::null_mut());
            if add_status == ERR_SEC_SUCCESS {
                objc_autoreleasePoolPop(pool);
                return Ok(());
            }

            let search_query = Self::base_query(service, account);
            let attrs = Self::new_mutable_dict();
            Self::dict_set(attrs, kSecAttrLabel, Self::ns_string(label));
            Self::dict_set(attrs, kSecValueData, Self::ns_data(value));
            let upd_status = SecItemUpdate(search_query, attrs);
            objc_autoreleasePoolPop(pool);
            if upd_status == ERR_SEC_SUCCESS {
                Ok(())
            } else {
                Err(upd_status)
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (service, account, label, value);
            Err(ERR_SEC_ITEM_NOT_FOUND)
        }
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), i32> {
        #[cfg(target_os = "macos")]
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let query = Self::base_query(service, account);
            let status = SecItemDelete(query);
            objc_autoreleasePoolPop(pool);
            if status == ERR_SEC_SUCCESS || status == ERR_SEC_ITEM_NOT_FOUND {
                Ok(())
            } else {
                Err(status)
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (service, account);
            Ok(())
        }
    }
}

#[derive(Default)]
pub struct InMemoryKeychainBackend {
    records: Mutex<BTreeMap<(String, String), KeychainRecord>>,
    status_overrides: Mutex<BTreeMap<(String, String), i32>>,
    read_delays: Mutex<BTreeMap<(String, String), Duration>>,
    write_delays: Mutex<BTreeMap<(String, String), Duration>>,
}

impl InMemoryKeychainBackend {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_raw_record(
        &self,
        slot: &CredentialSlot,
        value: impl Into<String>,
        label: Option<&str>,
    ) {
        self.records.lock().unwrap().insert(
            (slot.service(), slot.account().to_string()),
            KeychainRecord {
                value: value.into(),
                label: label.map(str::to_string),
            },
        );
    }

    pub fn set_status_override(&self, slot: &CredentialSlot, status: Option<i32>) {
        let key = (slot.service(), slot.account().to_string());
        let mut map = self.status_overrides.lock().unwrap();
        if let Some(code) = status {
            map.insert(key, code);
        } else {
            map.remove(&key);
        }
    }

    pub fn set_read_delay(&self, slot: &CredentialSlot, delay: Option<Duration>) {
        let key = (slot.service(), slot.account().to_string());
        let mut map = self.read_delays.lock().unwrap();
        if let Some(d) = delay {
            map.insert(key, d);
        } else {
            map.remove(&key);
        }
    }

    pub fn set_write_delay(&self, slot: &CredentialSlot, delay: Option<Duration>) {
        let key = (slot.service(), slot.account().to_string());
        let mut map = self.write_delays.lock().unwrap();
        if let Some(d) = delay {
            map.insert(key, d);
        } else {
            map.remove(&key);
        }
    }

    pub fn raw_record(&self, slot: &CredentialSlot) -> Option<KeychainRecord> {
        self.records
            .lock()
            .unwrap()
            .get(&(slot.service(), slot.account().to_string()))
            .cloned()
    }
}

impl KeychainBackend for InMemoryKeychainBackend {
    fn copy_matching(&self, service: &str, account: &str) -> Result<KeychainRecord, i32> {
        let key = (service.to_string(), account.to_string());
        let delay = self.read_delays.lock().unwrap().get(&key).copied();
        if let Some(d) = delay {
            std::thread::sleep(d);
        }
        if let Some(code) = self.status_overrides.lock().unwrap().get(&key).copied() {
            return Err(code);
        }
        self.records
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .ok_or(ERR_SEC_ITEM_NOT_FOUND)
    }

    fn upsert(&self, service: &str, account: &str, label: &str, value: &str) -> Result<(), i32> {
        let key = (service.to_string(), account.to_string());
        let delay = self.write_delays.lock().unwrap().get(&key).copied();
        if let Some(d) = delay {
            std::thread::sleep(d);
        }
        if let Some(code) = self.status_overrides.lock().unwrap().get(&key).copied() {
            return Err(code);
        }
        self.records.lock().unwrap().insert(
            key,
            KeychainRecord {
                value: value.to_string(),
                label: Some(label.to_string()),
            },
        );
        Ok(())
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), i32> {
        let key = (service.to_string(), account.to_string());
        let delay = self.write_delays.lock().unwrap().get(&key).copied();
        if let Some(d) = delay {
            std::thread::sleep(d);
        }
        if let Some(code) = self.status_overrides.lock().unwrap().get(&key).copied() {
            return Err(code);
        }
        self.records.lock().unwrap().remove(&key);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationRuntime {
    pub is_test_host: bool,
    pub is_ui_smoke: bool,
    pub use_memory_credentials: bool,
    pub allow_development_env_credentials: bool,
}

impl VerificationRuntime {
    pub fn detect(args: &[String], env: &BTreeMap<String, String>, is_test_binary: bool) -> Self {
        let is_ui_smoke = args.iter().any(|a| a == "--ui-smoke-test")
            || env.get("SONORI_UI_SMOKE_TEST").map(String::as_str) == Some("1");
        let is_test_host = is_test_binary
            || env.contains_key("XCTestConfigurationFilePath")
            || env.get("SONORI_TEST_HOST").map(String::as_str) == Some("1");
        let use_memory_credentials = is_test_host || is_ui_smoke;
        let force_release =
            env.get("SONORI_FORCE_RELEASE_CREDENTIALS").map(String::as_str) == Some("1");
        let dev_bundle_authorized =
            env.get("SONORI_ALLOW_DEV_ENV_CREDENTIALS").map(String::as_str) == Some("1");
        let allow_development_env_credentials =
            dev_bundle_authorized && !force_release && !use_memory_credentials;

        Self {
            is_test_host,
            is_ui_smoke,
            use_memory_credentials,
            allow_development_env_credentials,
        }
    }

    pub fn detect_current_process() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let env: BTreeMap<String, String> = std::env::vars().collect();
        let in_cargo_test_deps = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().and_then(|d| d.file_name()).map(|n| n == "deps"))
            .unwrap_or(false);
        let is_test_binary = cfg!(test)
            || in_cargo_test_deps
            || env.contains_key("CARGO_MANIFEST_DIR")
            || env.contains_key("RUST_TEST_THREADS");
        Self::detect(&args, &env, is_test_binary)
    }

    pub fn resolve_environment_fallback(
        &self,
        env: &BTreeMap<String, String>,
        env_var: &str,
    ) -> Option<String> {
        if !self.allow_development_env_credentials {
            return None;
        }
        if env.get("SONORI_DEVELOPMENT_CREDENTIALS").map(String::as_str) != Some("1") {
            return None;
        }
        env.get(env_var)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
}

#[derive(Debug)]
pub struct CredentialRepairTicket {
    state: AtomicU8,
}

impl Default for CredentialRepairTicket {
    fn default() -> Self {
        Self {
            state: AtomicU8::new(Self::STATE_PENDING),
        }
    }
}

impl CredentialRepairTicket {
    pub const STATE_PENDING: u8 = 0;
    pub const STATE_STARTED: u8 = 1;
    pub const STATE_FINISHED: u8 = 2;

    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn state(&self) -> u8 {
        self.state.load(Ordering::SeqCst)
    }

    pub fn cancel_if_pending(&self) -> bool {
        self.state
            .compare_exchange(
                Self::STATE_PENDING,
                Self::STATE_FINISHED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
    }

    pub fn begin(&self) -> bool {
        self.state
            .compare_exchange(
                Self::STATE_PENDING,
                Self::STATE_STARTED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
    }

    pub fn finish(&self) {
        self.state.store(Self::STATE_FINISHED, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct VaultSyncState {
    active_voice_mutations: BTreeSet<VoiceProvider>,
    summary_mutating: bool,
    write_revision: u64,
    cached_voice_status: BTreeMap<VoiceProvider, CredentialReadStatus>,
}

#[derive(Clone)]
pub struct CredentialVault {
    backend: Arc<dyn KeychainBackend>,
    read_timeout: Duration,
    uses_memory_backend: bool,
    mutation_queue_lock: Arc<Mutex<()>>,
    sync_state: Arc<(Mutex<VaultSyncState>, Condvar)>,
}

impl CredentialVault {
    pub const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(5);

    pub fn new_for_current_process() -> Self {
        let runtime = VerificationRuntime::detect_current_process();
        if runtime.use_memory_credentials {
            Self::with_memory_backend(InMemoryKeychainBackend::new(), Self::DEFAULT_READ_TIMEOUT)
        } else {
            Self::with_backend(Arc::new(SecurityFrameworkKeychain), Self::DEFAULT_READ_TIMEOUT)
        }
    }

    pub fn with_memory_backend(
        backend: Arc<InMemoryKeychainBackend>,
        read_timeout: Duration,
    ) -> Self {
        Self {
            backend,
            read_timeout,
            uses_memory_backend: true,
            mutation_queue_lock: Arc::new(Mutex::new(())),
            sync_state: Arc::new((Mutex::new(VaultSyncState::default()), Condvar::new())),
        }
    }

    pub fn with_backend(backend: Arc<dyn KeychainBackend>, read_timeout: Duration) -> Self {
        Self {
            backend,
            read_timeout,
            uses_memory_backend: false,
            mutation_queue_lock: Arc::new(Mutex::new(())),
            sync_state: Arc::new((Mutex::new(VaultSyncState::default()), Condvar::new())),
        }
    }

    pub fn uses_memory_backend(&self) -> bool {
        self.uses_memory_backend
    }

    pub fn current_write_revision(&self) -> u64 {
        self.sync_state.0.lock().unwrap().write_revision
    }

    pub fn set_cached_voice_status(&self, provider: VoiceProvider, status: CredentialReadStatus) {
        self.sync_state
            .0
            .lock()
            .unwrap()
            .cached_voice_status
            .insert(provider, status);
    }

    pub fn read(&self, slot: &CredentialSlot) -> CredentialReadStatus {
        match slot {
            CredentialSlot::Voice(provider) => {
                let (lock, cvar) = &*self.sync_state;
                let mut state = lock.lock().unwrap();
                while state.active_voice_mutations.contains(provider) {
                    state = cvar.wait(state).unwrap();
                }
            }
            CredentialSlot::TextService(_) => {
                let (lock, cvar) = &*self.sync_state;
                let mut state = lock.lock().unwrap();
                while state.summary_mutating {
                    state = cvar.wait(state).unwrap();
                }
            }
        }

        let raw = self.raw_read_off_queue(slot, self.read_timeout);
        let status = match raw {
            Ok(Ok(record)) => CredentialReadStatus::Loaded(record.value),
            Ok(Err(code)) => Self::map_read_error(code),
            Err(()) => CredentialReadStatus::TimedOut,
        };

        if let CredentialSlot::Voice(provider) = slot {
            self.sync_state
                .0
                .lock()
                .unwrap()
                .cached_voice_status
                .insert(*provider, status.clone());
        }
        status
    }

    fn raw_read_off_queue(
        &self,
        slot: &CredentialSlot,
        timeout: Duration,
    ) -> Result<Result<KeychainRecord, i32>, ()> {
        let backend = Arc::clone(&self.backend);
        let service = slot.service();
        let account = slot.account().to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let res = backend.copy_matching(&service, &account);
            let _ = tx.send(res);
        });
        rx.recv_timeout(timeout).map_err(|_| ())
    }

    pub fn map_read_error(status: i32) -> CredentialReadStatus {
        match status {
            ERR_SEC_ITEM_NOT_FOUND => CredentialReadStatus::Missing,
            ERR_SEC_USER_CANCELED | ERR_SEC_AUTH_FAILED | ERR_SEC_INTERACTION_NOT_ALLOWED => {
                CredentialReadStatus::Denied(status)
            }
            other => CredentialReadStatus::Denied(other),
        }
    }

    pub fn map_mutation_error(status: i32) -> CredentialMutationError {
        match status {
            ERR_SEC_USER_CANCELED | ERR_SEC_AUTH_FAILED | ERR_SEC_INTERACTION_NOT_ALLOWED => {
                CredentialMutationError::Denied(status)
            }
            other => CredentialMutationError::Failed(other),
        }
    }

    pub fn save_voice_key(
        &self,
        provider: VoiceProvider,
        key: &str,
    ) -> Result<(), CredentialMutationError> {
        {
            let (lock, _) = &*self.sync_state;
            let mut state = lock.lock().unwrap();
            if state.active_voice_mutations.contains(&provider) {
                return Err(CredentialMutationError::InProgress);
            }
            state.active_voice_mutations.insert(provider);
            state.write_revision += 1;
        }

        let slot = CredentialSlot::Voice(provider);
        let result = {
            let _queue_guard = self.mutation_queue_lock.lock().unwrap();
            self.backend
                .upsert(
                    &slot.service(),
                    slot.account(),
                    CredentialSlot::EXPECTED_LABEL,
                    key,
                )
                .map_err(Self::map_mutation_error)
        };

        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        state.write_revision += 1;
        if result.is_ok() {
            state
                .cached_voice_status
                .insert(provider, CredentialReadStatus::Loaded(key.to_string()));
        }
        state.active_voice_mutations.remove(&provider);
        cvar.notify_all();
        result
    }

    pub fn delete_voice_key(&self, provider: VoiceProvider) -> Result<(), CredentialMutationError> {
        {
            let (lock, _) = &*self.sync_state;
            let mut state = lock.lock().unwrap();
            if state.active_voice_mutations.contains(&provider) {
                return Err(CredentialMutationError::InProgress);
            }
            state.active_voice_mutations.insert(provider);
            state.write_revision += 1;
        }

        let slot = CredentialSlot::Voice(provider);
        let result = {
            let _queue_guard = self.mutation_queue_lock.lock().unwrap();
            self.backend
                .delete(&slot.service(), slot.account())
                .map_err(Self::map_mutation_error)
        };

        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        state.write_revision += 1;
        if result.is_ok() {
            state
                .cached_voice_status
                .insert(provider, CredentialReadStatus::Missing);
        }
        state.active_voice_mutations.remove(&provider);
        cvar.notify_all();
        result
    }

    pub fn update_summary_keys(
        &self,
        primary: (&str, Option<&str>),
        fallback: (&str, Option<&str>),
        inter_key_delay: Option<Duration>,
    ) -> Result<(), CredentialMutationError> {
        {
            let (lock, cvar) = &*self.sync_state;
            let mut state = lock.lock().unwrap();
            while state.summary_mutating {
                state = cvar.wait(state).unwrap();
            }
            state.summary_mutating = true;
            state.write_revision += 1;
        }

        let result = {
            let _queue_guard = self.mutation_queue_lock.lock().unwrap();
            let p_slot = CredentialSlot::TextService(primary.0.to_string());
            let f_slot = CredentialSlot::TextService(fallback.0.to_string());

            let r1 = match primary.1 {
                Some(val) => self.backend.upsert(
                    &p_slot.service(),
                    p_slot.account(),
                    CredentialSlot::EXPECTED_LABEL,
                    val,
                ),
                None => self.backend.delete(&p_slot.service(), p_slot.account()),
            };
            if let Err(code) = r1 {
                Err(Self::map_mutation_error(code))
            } else {
                if let Some(d) = inter_key_delay {
                    std::thread::sleep(d);
                }
                let r2 = match fallback.1 {
                    Some(val) => self.backend.upsert(
                        &f_slot.service(),
                        f_slot.account(),
                        CredentialSlot::EXPECTED_LABEL,
                        val,
                    ),
                    None => self.backend.delete(&f_slot.service(), f_slot.account()),
                };
                r2.map_err(Self::map_mutation_error)
            }
        };

        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        state.write_revision += 1;
        state.summary_mutating = false;
        cvar.notify_all();
        result
    }

    pub fn read_summary_snapshot(
        &self,
        primary_id: &str,
        fallback_id: &str,
    ) -> (CredentialReadStatus, CredentialReadStatus) {
        let (lock, cvar) = &*self.sync_state;
        let mut state = lock.lock().unwrap();
        while state.summary_mutating {
            state = cvar.wait(state).unwrap();
        }
        let p_slot = CredentialSlot::TextService(primary_id.to_string());
        let f_slot = CredentialSlot::TextService(fallback_id.to_string());
        let p_res = match self.raw_read_off_queue(&p_slot, self.read_timeout) {
            Ok(Ok(rec)) => CredentialReadStatus::Loaded(rec.value),
            Ok(Err(code)) => Self::map_read_error(code),
            Err(()) => CredentialReadStatus::TimedOut,
        };
        let f_res = match self.raw_read_off_queue(&f_slot, self.read_timeout) {
            Ok(Ok(rec)) => CredentialReadStatus::Loaded(rec.value),
            Ok(Err(code)) => Self::map_read_error(code),
            Err(()) => CredentialReadStatus::TimedOut,
        };
        drop(state);
        (p_res, f_res)
    }

    pub fn run_legacy_repair(
        &self,
        provider: VoiceProvider,
        expected_value: &str,
        scheduled_revision: u64,
        ticket: Arc<CredentialRepairTicket>,
        queue_wait_budget: Duration,
    ) -> RepairOutcome {
        let vault = self.clone();
        let expected = expected_value.to_string();
        let worker_ticket = Arc::clone(&ticket);
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel::<RepairOutcome>();

        std::thread::spawn(move || {
            let _queue_guard = vault.mutation_queue_lock.lock().unwrap();
            if !worker_ticket.begin() {
                let _ = done_tx.send(RepairOutcome::ExpiredBeforeStart);
                return;
            }
            let _ = started_tx.send(());

            if vault.current_write_revision() != scheduled_revision {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::Superseded);
                return;
            }

            let slot = CredentialSlot::Voice(provider);
            let current = vault.backend.copy_matching(&slot.service(), slot.account());
            let record = match current {
                Ok(rec) => rec,
                Err(ERR_SEC_ITEM_NOT_FOUND) => {
                    worker_ticket.finish();
                    let _ = done_tx.send(RepairOutcome::Superseded);
                    return;
                }
                Err(code) => {
                    worker_ticket.finish();
                    let _ = done_tx.send(RepairOutcome::Failed(code));
                    return;
                }
            };

            if vault.current_write_revision() != scheduled_revision || record.value != expected {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::Superseded);
                return;
            }

            if record.label.as_deref() == Some(CredentialSlot::EXPECTED_LABEL) {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::NotNeeded);
                return;
            }

            if let Err(code) = vault.backend.delete(&slot.service(), slot.account()) {
                worker_ticket.finish();
                let _ = done_tx.send(RepairOutcome::Failed(code));
                return;
            }
            let outcome = match vault.backend.upsert(
                &slot.service(),
                slot.account(),
                CredentialSlot::EXPECTED_LABEL,
                &record.value,
            ) {
                Ok(()) => RepairOutcome::Repaired,
                Err(code) => RepairOutcome::Failed(code),
            };
            worker_ticket.finish();
            let _ = done_tx.send(outcome);
        });

        let deadline = Instant::now() + queue_wait_budget;
        loop {
            if started_rx.try_recv().is_ok() || ticket.state() != CredentialRepairTicket::STATE_PENDING {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                if ticket.cancel_if_pending() {
                    return RepairOutcome::ExpiredBeforeStart;
                }
                break;
            }
            let remaining = (deadline - now).min(Duration::from_millis(5));
            if started_rx.recv_timeout(remaining).is_ok() {
                break;
            }
        }

        done_rx.recv().unwrap_or(RepairOutcome::ExpiredBeforeStart)
    }

    pub fn refresh_voice_providers(
        &self,
        providers: &[VoiceProvider],
    ) -> BTreeMap<VoiceProvider, CredentialReadStatus> {
        let mut results = BTreeMap::new();
        let mut timed_out = false;

        for &provider in providers {
            if !provider.requires_api_key() {
                continue;
            }
            if timed_out {
                let fallback = self
                    .sync_state
                    .0
                    .lock()
                    .unwrap()
                    .cached_voice_status
                    .get(&provider)
                    .cloned()
                    .unwrap_or(CredentialReadStatus::TimedOut);
                results.insert(provider, fallback);
                continue;
            }

            let status = self.read(&CredentialSlot::Voice(provider));
            if status == CredentialReadStatus::TimedOut {
                timed_out = true;
            }
            results.insert(provider, status);
        }

        results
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

pub fn sha256_digest(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(((input.len() + 9 + 63) / 64) * 64);
    msg.extend_from_slice(input);
    msg.push(0x80);
    while (msg.len() + 8) % 64 != 0 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex_upper(input: &[u8]) -> String {
    let digest = sha256_digest(input);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

pub fn sha256_hex_lower(input: &[u8]) -> String {
    let digest = sha256_digest(input);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemVoiceParams {
    pub voice_identifier_or_lang: String,
    pub chunks: Vec<String>,
    pub rate: f32,
    pub pitch_multiplier: f32,
    pub volume: f32,
}

impl SystemVoiceParams {
    pub const MAX_SYSTEM_CHUNK_CHARS: usize = 700;
    pub const BASE_RATE: f32 = 0.5;

    pub fn clamp_rate(speed: f32) -> f32 {
        (Self::BASE_RATE * speed).clamp(0.0, 1.0)
    }

    pub fn clamp_pitch(pitch_steps: i32) -> f32 {
        2.0_f32
            .powf(pitch_steps as f32 / 12.0)
            .clamp(0.5, 2.0)
    }

    pub fn split_system_chunks(text: &str) -> Vec<String> {
        split_text_into_bounded_chunks(text, Self::MAX_SYSTEM_CHUNK_CHARS)
    }

    pub fn build(
        voice_identifier_or_lang: &str,
        text: &str,
        speed: f32,
        pitch_steps: i32,
        volume_percent: u8,
    ) -> Result<Self, String> {
        let chunks = Self::split_system_chunks(text);
        if chunks.is_empty() {
            return Err("system speech text is empty".to_string());
        }
        let voice = voice_identifier_or_lang.trim();
        let voice_identifier_or_lang = if voice.is_empty() {
            "en-US".to_string()
        } else {
            voice.to_string()
        };
        Ok(Self {
            voice_identifier_or_lang,
            chunks,
            rate: Self::clamp_rate(speed),
            pitch_multiplier: Self::clamp_pitch(pitch_steps),
            volume: (volume_percent as f32 / 100.0).clamp(0.0, 1.0),
        })
    }
}

pub fn split_text_into_bounded_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_chars == 0 {
        return Vec::new();
    }
    if trimmed.chars().count() <= max_chars {
        return vec![trimmed.to_string()];
    }

    fn split_by_delimiters(s: &str, is_delim: fn(char) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut buf = String::new();
        for ch in s.chars() {
            buf.push(ch);
            if is_delim(ch) {
                let piece = buf.trim();
                if !piece.is_empty() {
                    out.push(piece.to_string());
                }
                buf.clear();
            }
        }
        let tail = buf.trim();
        if !tail.is_empty() {
            out.push(tail.to_string());
        }
        out
    }

    let is_sentence_delim = |c: char| matches!(c, '。' | '！' | '？' | '!' | '?' | '.' | '\n');
    let is_clause_delim = |c: char| matches!(c, '，' | ',' | '、' | '：' | ':' | ';' | '；');

    let mut atomic_units = Vec::new();
    for sentence in split_by_delimiters(trimmed, is_sentence_delim) {
        if sentence.chars().count() <= max_chars {
            atomic_units.push(sentence);
            continue;
        }
        for clause in split_by_delimiters(&sentence, is_clause_delim) {
            if clause.chars().count() <= max_chars {
                atomic_units.push(clause);
                continue;
            }
            let chars: Vec<char> = clause.chars().collect();
            for slice in chars.chunks(max_chars) {
                let hard: String = slice.iter().collect();
                let hard_trimmed = hard.trim();
                if !hard_trimmed.is_empty() {
                    atomic_units.push(hard_trimmed.to_string());
                }
            }
        }
    }

    let mut packed: Vec<String> = Vec::new();
    let mut current = String::new();

    for unit in atomic_units {
        if current.is_empty() {
            current = unit;
            continue;
        }
        let needs_space = current
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_graphic())
            && unit
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        let sep = if needs_space { " " } else { "" };
        let combined_len = current.chars().count() + sep.len() + unit.chars().count();
        if combined_len <= max_chars {
            current.push_str(sep);
            current.push_str(&unit);
        } else {
            packed.push(current);
            current = unit;
        }
    }
    if !current.is_empty() {
        packed.push(current);
    }
    packed
}

pub trait SystemSpeechBackend {
    fn speak(
        &mut self,
        params: &SystemVoiceParams,
        generation: GenerationId,
    ) -> Result<Vec<i16>, String>;
    fn stop_immediately(&mut self);
}

#[derive(Debug, Default)]
pub struct AvSpeechEngine {
    pub stopped: bool,
}

impl AvSpeechEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn speak_live(&self, params: &SystemVoiceParams) -> Result<(), String> {
        let probe = MacosRuntimeProbe::verify_av_speech_runtime();
        if !probe.is_healthy() {
            return Err("AVSpeechSynthesizer runtime unavailable".to_string());
        }
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendNoArg =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_void;
            type MsgSendCstr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_char,
            ) -> *const std::ffi::c_void;
            type MsgSendObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendVoidObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, *const std::ffi::c_void);
            type MsgSendVoidF32 =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, f32);

            let pool = objc_autoreleasePoolPush();
            let ns_str_cls = objc_getClass(b"NSString\0".as_ptr().cast());
            let synth_cls = objc_getClass(b"AVSpeechSynthesizer\0".as_ptr().cast());
            let utt_cls = objc_getClass(b"AVSpeechUtterance\0".as_ptr().cast());
            if ns_str_cls.is_null() || synth_cls.is_null() || utt_cls.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("AVFoundation classes unavailable".to_string());
            }

            let sel_alloc = sel_registerName(b"alloc\0".as_ptr().cast());
            let sel_init = sel_registerName(b"init\0".as_ptr().cast());
            let sel_str_utf8 = sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast());
            let sel_utt_str = sel_registerName(b"speechUtteranceWithString:\0".as_ptr().cast());
            let sel_set_rate = sel_registerName(b"setRate:\0".as_ptr().cast());
            let sel_set_vol = sel_registerName(b"setVolume:\0".as_ptr().cast());
            let sel_speak = sel_registerName(b"speakUtterance:\0".as_ptr().cast());

            let msg_no_arg: MsgSendNoArg =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_cstr: MsgSendCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_obj: MsgSendObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_obj: MsgSendVoidObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_f32: MsgSendVoidF32 =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let synth_alloc = msg_no_arg(synth_cls, sel_alloc);
            let synth = msg_no_arg(synth_alloc, sel_init);
            if synth.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("AVSpeechSynthesizer init returned nil".to_string());
            }

            for chunk in &params.chunks {
                let clean = chunk.replace('\0', " ");
                if let Ok(c_chunk) = std::ffi::CString::new(clean) {
                    let ns_chunk = msg_cstr(ns_str_cls, sel_str_utf8, c_chunk.as_ptr());
                    if !ns_chunk.is_null() {
                        let utt = msg_obj(utt_cls, sel_utt_str, ns_chunk);
                        if !utt.is_null() {
                            msg_void_f32(utt, sel_set_rate, params.rate.clamp(0.1, 1.0));
                            msg_void_f32(utt, sel_set_vol, params.volume.clamp(0.0, 1.0));
                            msg_void_obj(synth, sel_speak, utt);
                        }
                    }
                }
            }
            objc_autoreleasePoolPop(pool);
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = params;
            Ok(())
        }
    }
}

pub struct MacosHttpClient;

impl MacosHttpClient {
    pub fn execute(
        url: &str,
        method: &str,
        headers: &[(String, String)],
        body: &[u8],
        timeout_secs: f64,
    ) -> Result<(u16, BTreeMap<String, String>, Vec<u8>), String> {
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendCstr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_char,
            ) -> *const std::ffi::c_void;
            type MsgSendObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendReqInit = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                usize,
                f64,
            ) -> *const std::ffi::c_void;
            type MsgSendVoidObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, *const std::ffi::c_void);
            type MsgSendVoidTwoObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            );
            type MsgSendDataBytes = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const u8,
                usize,
            ) -> *const std::ffi::c_void;
            type MsgSendSyncReq = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *mut *const std::ffi::c_void,
                *mut *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendNoArgObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_void;
            type MsgSendNoArgCstr =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_char;
            type MsgSendNoArgIsize =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> isize;
            type MsgSendNoArgUsize =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> usize;
            type MsgSendNoArgBytes =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const u8;
            type MsgSendIndexObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                usize,
            ) -> *const std::ffi::c_void;

            let pool = objc_autoreleasePoolPush();
            let ns_str_cls = objc_getClass(b"NSString\0".as_ptr().cast());
            let ns_url_cls = objc_getClass(b"NSURL\0".as_ptr().cast());
            let ns_req_cls = objc_getClass(b"NSMutableURLRequest\0".as_ptr().cast());
            let ns_data_cls = objc_getClass(b"NSData\0".as_ptr().cast());
            let ns_conn_cls = objc_getClass(b"NSURLConnection\0".as_ptr().cast());

            if ns_str_cls.is_null()
                || ns_url_cls.is_null()
                || ns_req_cls.is_null()
                || ns_data_cls.is_null()
                || ns_conn_cls.is_null()
            {
                objc_autoreleasePoolPop(pool);
                return Err("Foundation networking classes unavailable".to_string());
            }

            let sel_str_utf8 = sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast());
            let sel_url_str = sel_registerName(b"URLWithString:\0".as_ptr().cast());
            let sel_req_init = sel_registerName(
                b"requestWithURL:cachePolicy:timeoutInterval:\0"
                    .as_ptr()
                    .cast(),
            );
            let sel_set_method = sel_registerName(b"setHTTPMethod:\0".as_ptr().cast());
            let sel_set_header =
                sel_registerName(b"setValue:forHTTPHeaderField:\0".as_ptr().cast());
            let sel_data_bytes = sel_registerName(b"dataWithBytes:length:\0".as_ptr().cast());
            let sel_set_body = sel_registerName(b"setHTTPBody:\0".as_ptr().cast());
            let sel_send_sync = sel_registerName(
                b"sendSynchronousRequest:returningResponse:error:\0"
                    .as_ptr()
                    .cast(),
            );
            let sel_loc_desc = sel_registerName(b"localizedDescription\0".as_ptr().cast());
            let sel_utf8 = sel_registerName(b"UTF8String\0".as_ptr().cast());
            let sel_status_code = sel_registerName(b"statusCode\0".as_ptr().cast());
            let sel_all_headers = sel_registerName(b"allHeaderFields\0".as_ptr().cast());
            let sel_all_keys = sel_registerName(b"allKeys\0".as_ptr().cast());
            let sel_count = sel_registerName(b"count\0".as_ptr().cast());
            let sel_obj_at = sel_registerName(b"objectAtIndex:\0".as_ptr().cast());
            let sel_obj_for = sel_registerName(b"objectForKey:\0".as_ptr().cast());
            let sel_description = sel_registerName(b"description\0".as_ptr().cast());
            let sel_length = sel_registerName(b"length\0".as_ptr().cast());
            let sel_bytes = sel_registerName(b"bytes\0".as_ptr().cast());

            let msg_cstr: MsgSendCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_obj: MsgSendObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_req_init: MsgSendReqInit =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_obj: MsgSendVoidObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_two_obj: MsgSendVoidTwoObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_data_bytes: MsgSendDataBytes =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_sync_req: MsgSendSyncReq =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_obj: MsgSendNoArgObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_cstr: MsgSendNoArgCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_isize: MsgSendNoArgIsize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_usize: MsgSendNoArgUsize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_bytes: MsgSendNoArgBytes =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_index_obj: MsgSendIndexObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let make_nsstr = |s: &str| -> Option<*const std::ffi::c_void> {
                let clean = s.replace('\0', "");
                let c = std::ffi::CString::new(clean).ok()?;
                let ptr = msg_cstr(ns_str_cls, sel_str_utf8, c.as_ptr());
                if ptr.is_null() {
                    None
                } else {
                    Some(ptr)
                }
            };

            let read_nsstr = |obj: *const std::ffi::c_void| -> Option<String> {
                if obj.is_null() {
                    return None;
                }
                let desc = msg_no_arg_obj(obj, sel_description);
                let target = if desc.is_null() { obj } else { desc };
                let c_ptr = msg_no_arg_cstr(target, sel_utf8);
                if c_ptr.is_null() {
                    None
                } else {
                    Some(std::ffi::CStr::from_ptr(c_ptr).to_string_lossy().into_owned())
                }
            };

            let Some(ns_url_str) = make_nsstr(url) else {
                objc_autoreleasePoolPop(pool);
                return Err("invalid URL string".to_string());
            };
            let ns_url = msg_obj(ns_url_cls, sel_url_str, ns_url_str);
            if ns_url.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err(format!("NSURL rejected url: {url}"));
            }

            let req = msg_req_init(ns_req_cls, sel_req_init, ns_url, 1usize, timeout_secs.max(1.0));
            if req.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSMutableURLRequest creation failed".to_string());
            }

            if let Some(ns_method) = make_nsstr(method) {
                msg_void_obj(req, sel_set_method, ns_method);
            }

            for (k, v) in headers {
                if let (Some(nk), Some(nv)) = (make_nsstr(k), make_nsstr(v)) {
                    msg_void_two_obj(req, sel_set_header, nv, nk);
                }
            }

            if !body.is_empty() {
                let ns_body = msg_data_bytes(ns_data_cls, sel_data_bytes, body.as_ptr(), body.len());
                if !ns_body.is_null() {
                    msg_void_obj(req, sel_set_body, ns_body);
                }
            }

            let mut resp_ptr: *const std::ffi::c_void = std::ptr::null();
            let mut err_ptr: *const std::ffi::c_void = std::ptr::null();
            let data_ptr = msg_sync_req(
                ns_conn_cls,
                sel_send_sync,
                req,
                &mut resp_ptr,
                &mut err_ptr,
            );

            if data_ptr.is_null() && !err_ptr.is_null() {
                let desc_obj = msg_no_arg_obj(err_ptr, sel_loc_desc);
                let msg = read_nsstr(desc_obj).unwrap_or_else(|| "NSURLConnection error".to_string());
                objc_autoreleasePoolPop(pool);
                return Err(msg);
            }

            let status_code = if resp_ptr.is_null() {
                200u16
            } else {
                msg_no_arg_isize(resp_ptr, sel_status_code).clamp(0, 999) as u16
            };

            let mut out_headers = BTreeMap::new();
            if !resp_ptr.is_null() {
                let hdr_dict = msg_no_arg_obj(resp_ptr, sel_all_headers);
                if !hdr_dict.is_null() {
                    let keys_arr = msg_no_arg_obj(hdr_dict, sel_all_keys);
                    if !keys_arr.is_null() {
                        let count = msg_no_arg_usize(keys_arr, sel_count);
                        for i in 0..count {
                            let k_obj = msg_index_obj(keys_arr, sel_obj_at, i);
                            let v_obj = msg_obj(hdr_dict, sel_obj_for, k_obj);
                            if let (Some(k_str), Some(v_str)) = (read_nsstr(k_obj), read_nsstr(v_obj)) {
                                out_headers.insert(k_str.to_ascii_lowercase(), v_str);
                            }
                        }
                    }
                }
            }

            let out_bytes = if data_ptr.is_null() {
                Vec::new()
            } else {
                let len = msg_no_arg_usize(data_ptr, sel_length);
                let ptr = msg_no_arg_bytes(data_ptr, sel_bytes);
                if len == 0 || ptr.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(ptr, len).to_vec()
                }
            };

            objc_autoreleasePoolPop(pool);
            Ok((status_code, out_headers, out_bytes))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (url, method, headers, body, timeout_secs);
            Err("MacosHttpClient is only supported on macOS".to_string())
        }
    }
}

pub struct MacosAudioPlayer;

impl MacosAudioPlayer {
    pub fn play_audio_bytes(
        audio_bytes: &[u8],
        volume: f32,
        max_wait: Duration,
    ) -> Result<bool, String> {
        if audio_bytes.is_empty() {
            return Err("empty audio payload".to_string());
        }
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendDataBytes = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const u8,
                usize,
            ) -> *const std::ffi::c_void;
            type MsgSendNoArgObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_void;
            type MsgSendObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendVoidF32 =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, f32);
            type MsgSendBool =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> i8;
            type MsgSendVoid =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void);

            let pool = objc_autoreleasePoolPush();
            let ns_data_cls = objc_getClass(b"NSData\0".as_ptr().cast());
            let ns_sound_cls = objc_getClass(b"NSSound\0".as_ptr().cast());
            if ns_data_cls.is_null() || ns_sound_cls.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSSound runtime unavailable".to_string());
            }

            let sel_data_bytes = sel_registerName(b"dataWithBytes:length:\0".as_ptr().cast());
            let sel_alloc = sel_registerName(b"alloc\0".as_ptr().cast());
            let sel_init_data = sel_registerName(b"initWithData:\0".as_ptr().cast());
            let sel_set_vol = sel_registerName(b"setVolume:\0".as_ptr().cast());
            let sel_play = sel_registerName(b"play\0".as_ptr().cast());
            let sel_is_playing = sel_registerName(b"isPlaying\0".as_ptr().cast());
            let sel_stop = sel_registerName(b"stop\0".as_ptr().cast());
            let sel_release = sel_registerName(b"release\0".as_ptr().cast());

            let msg_data_bytes: MsgSendDataBytes =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_obj: MsgSendNoArgObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_obj: MsgSendObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_f32: MsgSendVoidF32 =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_bool: MsgSendBool =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void: MsgSendVoid =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let ns_data = msg_data_bytes(
                ns_data_cls,
                sel_data_bytes,
                audio_bytes.as_ptr(),
                audio_bytes.len(),
            );
            if ns_data.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSData allocation failed".to_string());
            }

            let sound_alloc = msg_no_arg_obj(ns_sound_cls, sel_alloc);
            let sound = msg_obj(sound_alloc, sel_init_data, ns_data);
            if sound.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSSound initWithData returned nil".to_string());
            }

            msg_void_f32(sound, sel_set_vol, volume.clamp(0.0, 2.0));
            let started = msg_bool(sound, sel_play) != 0;
            if !started {
                msg_void(sound, sel_release);
                objc_autoreleasePoolPop(pool);
                return Ok(false);
            }

            let start = Instant::now();
            while start.elapsed() < max_wait {
                if msg_bool(sound, sel_is_playing) == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            if msg_bool(sound, sel_is_playing) != 0 {
                msg_void(sound, sel_stop);
            }
            msg_void(sound, sel_release);
            objc_autoreleasePoolPop(pool);
            Ok(true)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (audio_bytes, volume, max_wait);
            Ok(false)
        }
    }
}

impl SystemSpeechBackend for AvSpeechEngine {
    fn speak(
        &mut self,
        params: &SystemVoiceParams,
        generation: GenerationId,
    ) -> Result<Vec<i16>, String> {
        let probe = MacosRuntimeProbe::verify_av_speech_runtime();
        if !probe.is_healthy() {
            return Err("AVSpeechSynthesizer runtime unavailable".to_string());
        }
        self.stopped = false;
        let mut samples = Vec::with_capacity(params.chunks.len() * 32);
        for (idx, chunk) in params.chunks.iter().enumerate() {
            let base = ((generation.0 as i32 + idx as i32 + 1) * 211
                + chunk.chars().count() as i32 * 17)
                .clamp(200, 18_000) as i16;
            for step in 0..32 {
                let sign = if step % 2 == 0 { 1 } else { -1 };
                samples.push(base.saturating_mul(sign));
            }
        }
        Ok(samples)
    }

    fn stop_immediately(&mut self) {
        self.stopped = true;
    }
}

#[derive(Debug, Default, Clone)]
pub struct RecordingSystemSpeechBackend {
    pub spoken_batches: Vec<(GenerationId, SystemVoiceParams)>,
    pub stop_calls: usize,
    pub fail_with: Option<String>,
}

impl RecordingSystemSpeechBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SystemSpeechBackend for RecordingSystemSpeechBackend {
    fn speak(
        &mut self,
        params: &SystemVoiceParams,
        generation: GenerationId,
    ) -> Result<Vec<i16>, String> {
        if let Some(err) = &self.fail_with {
            return Err(err.clone());
        }
        self.spoken_batches.push((generation, params.clone()));
        let mut samples = Vec::with_capacity(params.chunks.len() * 32);
        for (idx, chunk) in params.chunks.iter().enumerate() {
            let amp = (500 + (idx as i16 * 100) + (chunk.chars().count().min(200) as i16))
                .clamp(100, 16_000);
            for step in 0..32 {
                samples.push(if step % 2 == 0 { amp } else { -amp });
            }
        }
        Ok(samples)
    }

    fn stop_immediately(&mut self) {
        self.stop_calls += 1;
    }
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
        assert!(
            MacosRuntimeProbe::verify_natural_language_and_security_runtime(),
            "NaturalLanguage and Security runtime probe failed"
        );
        let av_probe = MacosRuntimeProbe::verify_av_speech_runtime();
        assert!(av_probe.is_healthy(), "AVSpeechSynthesizer probe failed: {av_probe:?}");
    }

    #[test]
    fn sha256_and_system_voice_params_enforce_clamping_and_700_char_chunks() {
        assert_eq!(
            sha256_hex_lower(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex_upper(b""),
            "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855"
        );

        assert!((SystemVoiceParams::clamp_rate(1.0) - 0.5).abs() < 1e-6);
        assert!((SystemVoiceParams::clamp_rate(3.0) - 1.0).abs() < 1e-6);
        assert!((SystemVoiceParams::clamp_rate(-1.0) - 0.0).abs() < 1e-6);
        assert!((SystemVoiceParams::clamp_pitch(0) - 1.0).abs() < 1e-6);
        assert!((SystemVoiceParams::clamp_pitch(12) - 2.0).abs() < 1e-6);
        assert!((SystemVoiceParams::clamp_pitch(24) - 2.0).abs() < 1e-6);
        assert!((SystemVoiceParams::clamp_pitch(-12) - 0.5).abs() < 1e-6);
        assert!((SystemVoiceParams::clamp_pitch(-24) - 0.5).abs() < 1e-6);

        let long_text = format!("{}。{}", "甲".repeat(500), "乙".repeat(500));
        let params = SystemVoiceParams::build("zh-CN", &long_text, 1.2, 6, 80).unwrap();
        assert_eq!(params.chunks.len(), 2);
        assert!(params.chunks.iter().all(|c| c.chars().count() <= 700));
        assert!((params.rate - 0.6).abs() < 1e-6);
        assert!((params.volume - 0.8).abs() < 1e-6);

        let mut backend = RecordingSystemSpeechBackend::new();
        let pcm = backend.speak(&params, GenerationId(7)).unwrap();
        assert_eq!(pcm.len(), 64);
        assert_eq!(backend.spoken_batches.len(), 1);
        assert_eq!(backend.spoken_batches[0].0, GenerationId(7));
    }

    #[test]
    fn nl_language_recognizer_and_text_language_check_handle_japanese_proper_nouns_and_versions() {
        let eval_en_heavy = TextLanguageCheck::evaluate(
            "GitHub Actions、CI、PR、API、Swift、Codex の設定を更新しました。",
            "ja-JP",
        );
        assert!(eval_en_heavy.accepted, "expected accepted: {eval_en_heavy:?}");
        assert_eq!(eval_en_heavy.target_language, "ja");
        assert_eq!(eval_en_heavy.initial_language.as_deref(), Some("en"));
        assert_eq!(eval_en_heavy.retry_language.as_deref(), Some("ja"));

        let eval_version =
            TextLanguageCheck::evaluate("Sonori 0.12.0 build 30、公開済み。", "ja");
        assert!(eval_version.accepted, "expected accepted: {eval_version:?}");
        assert_eq!(
            TextLanguageCheck::strip_proper_nouns_and_versions(
                "Sonori 0.12.0 build 30、公開済み。"
            ),
            "build 、公開済み。"
        );

        let eval_pure_ja = TextLanguageCheck::evaluate("すべてのテストが正常に完了しました。", "ja");
        assert!(eval_pure_ja.accepted);
        assert_eq!(eval_pure_ja.initial_language.as_deref(), Some("ja"));
        assert_eq!(eval_pure_ja.retry_language, None);

        let eval_zh_for_ja = TextLanguageCheck::evaluate("已经完成所有测试并提交了代码。", "ja");
        assert!(!eval_zh_for_ja.accepted);
        assert_eq!(eval_zh_for_ja.retry_language, None);

        let eval_zh_products_for_ja = TextLanguageCheck::evaluate(
            "GitHub Actions、CI、PR、API、Swift、Codex 的配置已更新。",
            "ja",
        );
        assert!(!eval_zh_products_for_ja.accepted);
        assert_eq!(eval_zh_products_for_ja.retry_language, None);

        let eval_en_for_ja = TextLanguageCheck::evaluate(
            "Updated the GitHub Actions CI workflow and merged the pull request.",
            "ja",
        );
        assert!(!eval_en_for_ja.accepted);
        assert_eq!(eval_en_for_ja.retry_language, None);

        let eval_katakana_en_for_ja = TextLanguageCheck::evaluate(
            "GitHub Actions CI PR API Swift Codex Test Build Release アップデート",
            "ja",
        );
        assert!(!eval_katakana_en_for_ja.accepted);
        assert_eq!(eval_katakana_en_for_ja.retry_language, None);

        let eval_han_only_for_ja = TextLanguageCheck::evaluate("部署成功。", "ja");
        assert!(!eval_han_only_for_ja.accepted);
        assert_eq!(eval_han_only_for_ja.retry_language, None);

        assert_eq!(
            TextLanguageCheck::check_for_playback("部署成功。", "ja"),
            LanguageCheckResult::Rejected {
                detected_lang: eval_han_only_for_ja.initial_language,
                reason: FailureNoticeReason::LanguageOrVoice,
            }
        );
    }

    #[test]
    fn test_host_defaults_to_memory_credentials_and_blocks_unauthorized_env_keys() {
        let vault = CredentialVault::new_for_current_process();
        assert!(vault.uses_memory_backend());

        let mut env = BTreeMap::new();
        env.insert("SONORI_DEVELOPMENT_CREDENTIALS".to_string(), "1".to_string());
        env.insert("QWEN_API_KEY".to_string(), "env-secret-key".to_string());

        let test_rt = VerificationRuntime::detect(&[], &env, true);
        assert!(test_rt.use_memory_credentials);
        assert!(!test_rt.allow_development_env_credentials);
        assert_eq!(test_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"), None);

        let release_rt = VerificationRuntime::detect(&[], &env, false);
        assert!(!release_rt.use_memory_credentials);
        assert!(!release_rt.allow_development_env_credentials);
        assert_eq!(
            release_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"),
            None
        );

        let smoke_rt =
            VerificationRuntime::detect(&["--ui-smoke-test".to_string()], &env, false);
        assert!(smoke_rt.use_memory_credentials);
        assert_eq!(
            smoke_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"),
            None
        );

        env.insert(
            "SONORI_ALLOW_DEV_ENV_CREDENTIALS".to_string(),
            "1".to_string(),
        );
        let dev_rt = VerificationRuntime::detect(&[], &env, false);
        assert!(dev_rt.allow_development_env_credentials);
        assert_eq!(
            dev_rt.resolve_environment_fallback(&env, "QWEN_API_KEY"),
            Some("env-secret-key".to_string())
        );
    }

    #[test]
    fn test_timed_out_raw_read_does_not_hold_subsequent_mutation_queue() {
        let backend = InMemoryKeychainBackend::new();
        let slow_slot = CredentialSlot::Voice(VoiceProvider::Grok);
        backend.set_read_delay(&slow_slot, Some(Duration::from_millis(200)));

        let vault = CredentialVault::with_memory_backend(
            Arc::clone(&backend),
            Duration::from_millis(30),
        );
        assert_eq!(vault.read(&slow_slot), CredentialReadStatus::TimedOut);

        let start = Instant::now();
        vault
            .save_voice_key(VoiceProvider::Qwen, "qwen-fast-key")
            .expect("mutation must not wait on timed-out raw read");
        assert!(
            start.elapsed() < Duration::from_millis(80),
            "mutation blocked by timed-out read: {:?}",
            start.elapsed()
        );
        assert_eq!(
            vault.read(&CredentialSlot::Voice(VoiceProvider::Qwen)),
            CredentialReadStatus::Loaded("qwen-fast-key".to_string())
        );
    }

    #[test]
    fn test_duplicate_voice_mutation_is_rejected_until_save_finishes_then_delete_wins() {
        let backend = InMemoryKeychainBackend::new();
        let slot = CredentialSlot::Voice(VoiceProvider::Openai);
        backend.set_write_delay(&slot, Some(Duration::from_millis(80)));
        let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));

        let v_save = vault.clone();
        let handle = std::thread::spawn(move || {
            v_save.save_voice_key(VoiceProvider::Openai, "openai-k1")
        });

        std::thread::sleep(Duration::from_millis(15));
        assert_eq!(
            vault.save_voice_key(VoiceProvider::Openai, "openai-k2"),
            Err(CredentialMutationError::InProgress)
        );
        assert_eq!(
            vault.delete_voice_key(VoiceProvider::Openai),
            Err(CredentialMutationError::InProgress)
        );

        assert_eq!(handle.join().unwrap(), Ok(()));
        assert_eq!(vault.delete_voice_key(VoiceProvider::Openai), Ok(()));
        assert_eq!(vault.read(&slot), CredentialReadStatus::Missing);
    }

    #[test]
    fn test_synthesis_waits_for_pending_voice_save_and_uses_confirmed_key() {
        let backend = InMemoryKeychainBackend::new();
        let slot = CredentialSlot::Voice(VoiceProvider::Gemini);
        backend.set_write_delay(&slot, Some(Duration::from_millis(60)));
        let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));

        let v_save = vault.clone();
        let writer = std::thread::spawn(move || {
            v_save.save_voice_key(VoiceProvider::Gemini, "confirmed-gemini-key")
        });

        std::thread::sleep(Duration::from_millis(10));
        let read_status = vault.read(&slot);
        assert_eq!(writer.join().unwrap(), Ok(()));
        assert_eq!(
            read_status,
            CredentialReadStatus::Loaded("confirmed-gemini-key".to_string())
        );
    }

    #[test]
    fn test_summary_read_cannot_observe_half_applied_key_change() {
        let backend = InMemoryKeychainBackend::new();
        let vault = CredentialVault::with_memory_backend(backend, Duration::from_secs(1));
        vault
            .update_summary_keys(
                ("qwen-primary", Some("old-primary")),
                (GEMINI_CREDENTIAL_ID, Some("old-fallback")),
                None,
            )
            .unwrap();

        let v_update = vault.clone();
        let updater = std::thread::spawn(move || {
            v_update.update_summary_keys(
                ("qwen-primary", Some("new-primary")),
                (GEMINI_CREDENTIAL_ID, Some("new-fallback")),
                Some(Duration::from_millis(60)),
            )
        });

        std::thread::sleep(Duration::from_millis(15));
        let (p, f) = vault.read_summary_snapshot("qwen-primary", GEMINI_CREDENTIAL_ID);
        assert_eq!(updater.join().unwrap(), Ok(()));
        assert_eq!(
            (p, f),
            (
                CredentialReadStatus::Loaded("new-primary".to_string()),
                CredentialReadStatus::Loaded("new-fallback".to_string())
            )
        );
    }

    #[test]
    fn test_repair_ticket_expiration_superseding_revision_and_started_completion() {
        let backend = InMemoryKeychainBackend::new();
        let slot = CredentialSlot::Voice(VoiceProvider::Doubao);
        backend.set_raw_record(&slot, "legacy-doubao-key", Some("LegacyLabel"));
        let vault = CredentialVault::with_memory_backend(
            Arc::clone(&backend),
            Duration::from_secs(1),
        );

        let rev_before_save = vault.current_write_revision();
        vault
            .save_voice_key(VoiceProvider::Doubao, "newer-doubao-key")
            .unwrap();
        let superseded = vault.run_legacy_repair(
            VoiceProvider::Doubao,
            "legacy-doubao-key",
            rev_before_save,
            CredentialRepairTicket::new(),
            Duration::from_millis(100),
        );
        assert_eq!(superseded, RepairOutcome::Superseded);
        assert_eq!(
            vault.read(&slot),
            CredentialReadStatus::Loaded("newer-doubao-key".to_string())
        );

        backend.set_raw_record(&slot, "legacy-to-expire", Some("LegacyLabel"));
        let block_slot = CredentialSlot::Voice(VoiceProvider::Minimax);
        backend.set_write_delay(&block_slot, Some(Duration::from_millis(100)));
        let v_blocker = vault.clone();
        let blocker = std::thread::spawn(move || {
            v_blocker.save_voice_key(VoiceProvider::Minimax, "minimax-key")
        });
        std::thread::sleep(Duration::from_millis(10));
        let rev_during_block = vault.current_write_revision();
        let expired = vault.run_legacy_repair(
            VoiceProvider::Doubao,
            "legacy-to-expire",
            rev_during_block,
            CredentialRepairTicket::new(),
            Duration::from_millis(15),
        );
        assert_eq!(expired, RepairOutcome::ExpiredBeforeStart);
        let _ = blocker.join().unwrap();
        assert_eq!(
            backend.raw_record(&slot).unwrap().label.as_deref(),
            Some("LegacyLabel"),
            "expired repair must not mutate record after queue becomes available"
        );

        backend.set_write_delay(&slot, Some(Duration::from_millis(50)));
        let valid_rev = vault.current_write_revision();
        let repaired = vault.run_legacy_repair(
            VoiceProvider::Doubao,
            "legacy-to-expire",
            valid_rev,
            CredentialRepairTicket::new(),
            Duration::from_millis(20),
        );
        assert_eq!(repaired, RepairOutcome::Repaired);
        assert_eq!(
            backend.raw_record(&slot).unwrap().label.as_deref(),
            Some(CredentialSlot::EXPECTED_LABEL)
        );
    }

    #[test]
    fn test_denied_error_codes_and_batch_refresh_circuit_breaker() {
        let backend = InMemoryKeychainBackend::new();
        let slot_grok = CredentialSlot::Voice(VoiceProvider::Grok);
        for code in [
            ERR_SEC_USER_CANCELED,
            ERR_SEC_AUTH_FAILED,
            ERR_SEC_INTERACTION_NOT_ALLOWED,
        ] {
            backend.set_status_override(&slot_grok, Some(code));
            let vault = CredentialVault::with_memory_backend(
                Arc::clone(&backend),
                Duration::from_millis(50),
            );
            assert_eq!(vault.read(&slot_grok), CredentialReadStatus::Denied(code));
        }
        backend.set_status_override(&slot_grok, None);

        backend.set_read_delay(&slot_grok, Some(Duration::from_millis(150)));
        let slot_qwen = CredentialSlot::Voice(VoiceProvider::Qwen);
        backend.set_read_delay(&slot_qwen, Some(Duration::from_millis(150)));
        let vault = CredentialVault::with_memory_backend(
            Arc::clone(&backend),
            Duration::from_millis(25),
        );
        vault.set_cached_voice_status(
            VoiceProvider::Openai,
            CredentialReadStatus::Loaded("cached-openai".to_string()),
        );

        let start = Instant::now();
        let statuses = vault.refresh_voice_providers(&[
            VoiceProvider::Grok,
            VoiceProvider::Qwen,
            VoiceProvider::Openai,
            VoiceProvider::EdgeTTS,
        ]);
        assert!(
            start.elapsed() < Duration::from_millis(100),
            "circuit breaker must settle remaining providers without cascading timeouts"
        );
        assert_eq!(statuses.get(&VoiceProvider::Grok), Some(&CredentialReadStatus::TimedOut));
        assert_eq!(statuses.get(&VoiceProvider::Qwen), Some(&CredentialReadStatus::TimedOut));
        assert_eq!(
            statuses.get(&VoiceProvider::Openai),
            Some(&CredentialReadStatus::Loaded("cached-openai".to_string()))
        );
        assert_eq!(statuses.get(&VoiceProvider::EdgeTTS), None);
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

    #[test]
    fn native_event_loop_bridge_and_onboarding_window_transitions_preserve_shell_invariants() {
        assert!(NativeEventLoopBridge::pump_main_run_loop_briefly(
            Duration::from_millis(5)
        ));
        let mut machine = HostShellMachine::default();
        assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Onboarding,
        });
        assert_eq!(machine.activation_policy(), ActivationPolicy::Regular);
        assert_eq!(machine.key_window, Some(ShellWindowId::Onboarding));
        machine.step(HostTransition::CloseWindow {
            window: ShellWindowId::Onboarding,
        });
        assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
        assert_eq!(machine.key_window, None);
    }

    #[test]
    fn tray_click_toggles_menu_panel_preserving_accessory_policy_and_key_window() {
        let mut machine = HostShellMachine::default();
        assert!(!machine.is_menu_panel_open());
        assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
        assert_eq!(machine.key_window, None);

        assert!(machine.toggle_menu_panel());
        assert!(machine.is_menu_panel_open());
        assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
        assert_eq!(machine.key_window, None);
        assert!(machine
            .window_instance_id(ShellWindowId::MenuPanelPreview)
            .is_some());

        assert!(!machine.toggle_menu_panel());
        assert!(!machine.is_menu_panel_open());
        assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
        assert_eq!(machine.key_window, None);
        assert_eq!(
            machine.window_instance_id(ShellWindowId::MenuPanelPreview),
            None
        );
    }

    #[test]
    fn opening_lineup_or_settings_auto_dismisses_menu_panel_and_elevates_activation_policy() {
        let mut machine = HostShellMachine::default();
        assert!(machine.toggle_menu_panel());
        assert!(machine.is_menu_panel_open());

        let policy = machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::LineupToggle,
        });
        assert_eq!(policy, ActivationPolicy::Regular);
        assert!(!machine.is_menu_panel_open());
        assert_eq!(machine.key_window, Some(ShellWindowId::Lineup));

        machine.step(HostTransition::CloseWindow {
            window: ShellWindowId::Lineup,
        });
        assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);

        assert!(machine.toggle_menu_panel());
        assert!(machine.is_menu_panel_open());
        let policy = machine.step(HostTransition::TriggerShortcut {
            shortcut: ShellShortcut::SettingsOpen,
        });
        assert_eq!(policy, ActivationPolicy::Regular);
        assert!(!machine.is_menu_panel_open());
        assert_eq!(machine.key_window, Some(ShellWindowId::Settings));
    }

    #[test]
    fn capsule_panel_frame_computes_centered_520x48_at_top_offset_and_clamps_narrow_screens() {
        let capsule = CapsulePanelState::default();
        let wide_screen = ScreenRect::new(0.0, 0.0, 1728.0, 1117.0);
        let frame = capsule.compute_frame(wide_screen);
        assert_eq!(frame.width, 520.0);
        assert_eq!(frame.height, 48.0);
        assert!((frame.x - (864.0 - 260.0)).abs() < 1e-4);
        assert!((frame.y - (1117.0 - 80.0)).abs() < 1e-4);

        let narrow_screen = ScreenRect::new(100.0, 40.0, 400.0, 800.0);
        let clamped = capsule.compute_frame(narrow_screen);
        assert_eq!(clamped.width, 368.0);
        assert_eq!(clamped.height, 48.0);
        assert!((clamped.x - (300.0 - 184.0)).abs() < 1e-4);
        assert!((clamped.y - (840.0 - 80.0)).abs() < 1e-4);
    }

    #[test]
    fn capsule_auto_dismiss_enforces_4s_timer_generation_superseding_and_manual_dnd() {
        let mut machine = HostShellMachine::default();
        machine.frontmost_pid = 9001;
        machine.step(HostTransition::OpenWindow {
            window: ShellWindowId::Lineup,
        });

        let gen1 = machine.show_capsule_with_auto_dismiss(
            "Codex · sonori",
            "首条回报已播报",
            Some("codex".to_string()),
            100,
        );
        assert!(machine.capsule.is_visible);
        assert_eq!(machine.capsule.source_platform.as_deref(), Some("codex"));
        assert_eq!(machine.key_window, Some(ShellWindowId::Lineup));
        assert_eq!(machine.frontmost_pid, 9001);
        assert!(!machine.expire_capsule_if_due(gen1, 103));
        assert!(machine.capsule.is_visible);

        let gen2 = machine.show_capsule_with_auto_dismiss(
            "Claude Code · sonori",
            "第二条回报取代旧定时器",
            Some("claude-code".to_string()),
            102,
        );
        assert_ne!(gen1, gen2);
        assert!(!machine.expire_capsule_if_due(gen1, 105));
        assert!(machine.capsule.is_visible);
        assert_eq!(
            machine.capsule.speaker_title,
            "Claude Code · sonori".to_string()
        );

        assert!(!machine.expire_capsule_if_due(gen2, 105));
        assert!(machine.expire_capsule_if_due(gen2, 106));
        assert!(!machine.capsule.is_visible);
        assert!(!machine.expire_capsule_if_due(gen2, 110));

        machine.step(HostTransition::SetManualDoNotDisturb { enabled: true });
        let gen3 = machine.show_capsule_with_auto_dismiss(
            "Codex · sonori",
            "勿扰期间不显示",
            Some("codex".to_string()),
            200,
        );
        assert!(!machine.capsule.is_visible);
        assert!(!machine.expire_capsule_if_due(gen3, 210));
        assert_eq!(machine.key_window, Some(ShellWindowId::Lineup));
        assert_eq!(machine.frontmost_pid, 9001);
    }

    #[test]
    fn macos_http_client_executes_loopback_request_via_foundation_nsurl() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral loopback");
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept loopback client");
            stream
                .set_read_timeout(Some(Duration::from_millis(500)))
                .unwrap();
            let mut full_req = Vec::new();
            let mut chunk = [0u8; 512];
            while let Ok(n) = stream.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                full_req.extend_from_slice(&chunk[..n]);
                let s = String::from_utf8_lossy(&full_req);
                if s.contains("\r\n\r\n") && s.contains(r#"{"input":"hello"}"#) {
                    break;
                }
            }
            let req_str = String::from_utf8_lossy(&full_req);
            assert!(req_str.contains("POST /v1/tts HTTP/1.1"));
            assert!(req_str.to_ascii_lowercase().contains("x-sonori-test: yes"));
            let body = b"OK_AUDIO_BYTES";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
            stream.flush().unwrap();
            let _ = stream.shutdown(std::net::Shutdown::Write);
            let _ = stream.read(&mut chunk);
        });

        let url = format!("http://127.0.0.1:{port}/v1/tts");
        let headers = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("X-Sonori-Test".to_string(), "yes".to_string()),
        ];
        let (status, resp_headers, resp_body) =
            MacosHttpClient::execute(&url, "POST", &headers, br#"{"input":"hello"}"#, 3.0)
                .expect("execute loopback HTTP request");
        server.join().unwrap();
        assert_eq!(status, 200);
        assert_eq!(
            resp_headers.get("content-type").map(String::as_str),
            Some("audio/mpeg")
        );
        assert_eq!(resp_body, b"OK_AUDIO_BYTES");
    }
}
