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
unsafe extern "C" {
    pub(crate) fn objc_getClass(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
    pub(crate) fn sel_registerName(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
    pub(crate) fn objc_msgSend();
    pub(crate) fn objc_autoreleasePoolPush() -> *mut std::ffi::c_void;
    pub(crate) fn objc_autoreleasePoolPop(pool: *mut std::ffi::c_void);
}

#[cfg(target_os = "macos")]
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "macos")]
#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "macos")]
#[link(name = "NaturalLanguage", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "macos")]
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    pub(crate) fn SecItemCopyMatching(
        query: *const std::ffi::c_void,
        result: *mut *const std::ffi::c_void,
    ) -> i32;
    pub(crate) fn SecItemAdd(
        attributes: *const std::ffi::c_void,
        result: *mut *const std::ffi::c_void,
    ) -> i32;
    pub(crate) fn SecItemDelete(query: *const std::ffi::c_void) -> i32;
    pub(crate) fn SecTaskCreateFromSelf(
        allocator: *const std::ffi::c_void,
    ) -> *const std::ffi::c_void;
    pub(crate) fn SecTaskCopyValueForEntitlement(
        task: *const std::ffi::c_void,
        entitlement: *const std::ffi::c_void,
        error: *mut *const std::ffi::c_void,
    ) -> *const std::ffi::c_void;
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
    pub(crate) static kSecUseDataProtectionKeychain: *const std::ffi::c_void;
}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(crate) static kCFBooleanTrue: *const std::ffi::c_void;
    pub(crate) fn CFRelease(cf: *const std::ffi::c_void);
    pub(crate) fn CFGetTypeID(cf: *const std::ffi::c_void) -> usize;
    pub(crate) fn CFArrayGetTypeID() -> usize;
    pub(crate) fn CFArrayGetCount(the_array: *const std::ffi::c_void) -> isize;
    static kCFRunLoopDefaultMode: *const std::ffi::c_void;
    fn CFRunLoopRunInMode(
        mode: *const std::ffi::c_void,
        seconds: f64,
        return_after_source: u8,
    ) -> i32;
}

#[cfg(target_os = "macos")]
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

impl MacosRuntimeProbe {
    pub fn verify_appkit_runtime() -> AppKitProbeResult {
        #[cfg(target_os = "macos")]
        unsafe {
            let has_class = |name: &std::ffi::CStr| !objc_getClass(name.as_ptr()).is_null();
            let has_sel = |name: &std::ffi::CStr| !sel_registerName(name.as_ptr()).is_null();
            AppKitProbeResult {
                ns_application_class_present: has_class(c"NSApplication"),
                ns_status_bar_class_present: has_class(c"NSStatusBar"),
                ns_panel_class_present: has_class(c"NSPanel"),
                ns_window_class_present: has_class(c"NSWindow"),
                activation_policy_selector_present: has_sel(c"setActivationPolicy:"),
                status_item_selector_present: has_sel(c"statusItemWithLength:"),
                nonactivating_panel_selectors_present: has_sel(c"canBecomeKeyWindow")
                    && has_sel(c"canBecomeMainWindow"),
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
            let nl_cls = objc_getClass(c"NLLanguageRecognizer".as_ptr());
            let dom_sel = sel_registerName(c"dominantLanguageForString:".as_ptr());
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
            let has_class = |name: &std::ffi::CStr| !objc_getClass(name.as_ptr()).is_null();
            let has_sel = |name: &std::ffi::CStr| !sel_registerName(name.as_ptr()).is_null();
            AvSpeechRuntimeProbe {
                has_synthesizer_class: has_class(c"AVSpeechSynthesizer"),
                has_utterance_class: has_class(c"AVSpeechUtterance"),
                has_voice_class: has_class(c"AVSpeechSynthesisVoice"),
                has_speak_utterance_sel: has_sel(c"speakUtterance:"),
                has_stop_speaking_sel: has_sel(c"stopSpeakingAtBoundary:"),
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

            let pool = objc_autoreleasePoolPush();
            let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
            let sel_shared = sel_registerName(c"sharedApplication".as_ptr());
            let sel_set_policy = sel_registerName(c"setActivationPolicy:".as_ptr());
            let mut applied = false;
            if !ns_app_cls.is_null() && !sel_shared.is_null() && !sel_set_policy.is_null() {
                let msg_shared: MsgSendNoArgObj =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let msg_set: MsgSendIsizeBool =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let app = msg_shared(ns_app_cls, sel_shared);
                if !app.is_null() {
                    let raw_policy: isize = match policy {
                        ActivationPolicy::Regular => 0,
                        ActivationPolicy::Accessory => 1,
                    };
                    applied = msg_set(app, sel_set_policy, raw_policy) != 0;
                }
            }
            objc_autoreleasePoolPop(pool);
            applied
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
        let cls = objc_getClass(c"NSTimeZone".as_ptr());
        let mut offset = 0;
        if !cls.is_null() {
            let sel_local = sel_registerName(c"localTimeZone".as_ptr());
            let sel_secs = sel_registerName(c"secondsFromGMT".as_ptr());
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
