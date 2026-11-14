use serde::{Deserialize, Serialize};
use sonori_contract::ActivationPolicy;
use std::time::Duration;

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
    pub(crate) fn objc_getClass(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
    pub(crate) fn sel_registerName(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
    pub(crate) fn objc_msgSend();
    pub(crate) fn objc_autoreleasePoolPush() -> *mut std::ffi::c_void;
    pub(crate) fn objc_autoreleasePoolPop(pool: *mut std::ffi::c_void);
    pub(crate) fn SecItemCopyMatching(
        query: *const std::ffi::c_void,
        result: *mut *const std::ffi::c_void,
    ) -> i32;
    pub(crate) fn SecItemAdd(
        attributes: *const std::ffi::c_void,
        result: *mut *const std::ffi::c_void,
    ) -> i32;
    pub(crate) fn SecItemUpdate(
        query: *const std::ffi::c_void,
        attributes_to_update: *const std::ffi::c_void,
    ) -> i32;
    pub(crate) fn SecItemDelete(query: *const std::ffi::c_void) -> i32;
    pub(crate) static kSecClass: *const std::ffi::c_void;
    pub(crate) static kSecClassGenericPassword: *const std::ffi::c_void;
    pub(crate) static kSecAttrService: *const std::ffi::c_void;
    pub(crate) static kSecAttrAccount: *const std::ffi::c_void;
    pub(crate) static kSecAttrLabel: *const std::ffi::c_void;
    pub(crate) static kSecValueData: *const std::ffi::c_void;
    pub(crate) static kSecReturnData: *const std::ffi::c_void;
    pub(crate) static kSecReturnAttributes: *const std::ffi::c_void;
    pub(crate) static kSecMatchLimit: *const std::ffi::c_void;
    pub(crate) static kSecMatchLimitOne: *const std::ffi::c_void;
    pub(crate) static kCFBooleanTrue: *const std::ffi::c_void;
    pub(crate) fn CFRelease(cf: *const std::ffi::c_void);
    static kCFRunLoopDefaultMode: *const std::ffi::c_void;
    fn CFRunLoopRunInMode(
        mode: *const std::ffi::c_void,
        seconds: f64,
        return_after_source: u8,
    ) -> i32;
}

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
            type MsgSendIsizeBool =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, isize) -> i8;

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
        #[cfg(target_os = "macos")]
        unsafe {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, capped.as_secs_f64(), 1);
        }
        #[cfg(not(target_os = "macos"))]
        std::thread::sleep(capped);
        true
    }
}

pub fn local_utc_offset_secs() -> i32 {
    #[cfg(target_os = "macos")]
    unsafe {
        type MsgNoArg = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
        ) -> *const std::ffi::c_void;
        type MsgIsize =
            unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> isize;
        let pool = objc_autoreleasePoolPush();
        let cls = objc_getClass(b"NSTimeZone\0".as_ptr().cast());
        let mut offset = 0;
        if !cls.is_null() {
            let sel_local = sel_registerName(b"localTimeZone\0".as_ptr().cast());
            let sel_secs = sel_registerName(b"secondsFromGMT\0".as_ptr().cast());
            let msg_local: MsgNoArg =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_secs: MsgIsize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let tz = msg_local(cls, sel_local);
            if !tz.is_null() {
                offset = msg_secs(tz, sel_secs) as i32;
            }
        }
        objc_autoreleasePoolPop(pool);
        offset
    }
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}
