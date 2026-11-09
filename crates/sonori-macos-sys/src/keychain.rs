#[cfg(target_os = "macos")]
use crate::appkit::*;
use serde::{Deserialize, Serialize};
use sonori_contract::VoiceProvider;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use crate::vault::CredentialVault;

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
