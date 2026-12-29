#[cfg(target_os = "macos")]
use crate::appkit::*;
use sonori_contract::VoiceProvider;
use std::collections::BTreeMap;
use std::sync::{mpsc, Arc, Mutex};

pub use crate::vault::{BundleRefreshResult, CredentialVault};

pub const BUNDLE_SERVICE: &str = "com.vibebuddy.mac.credentials";
pub const BUNDLE_ACCOUNT: &str = "bundle-v1";
pub const BUNDLE_LABEL: &str = "VibeBuddy Credentials";
pub const LEGACY_SONORI_BUNDLE_SERVICE: &str = "com.sonori.agentvoice.credentials";
pub const GEMINI_CREDENTIAL_ID: &str = "DC63C538-1777-41E8-BFC6-606553C670CE";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CredentialBundlePayload {
    version: u8,
    #[serde(default)]
    voice: BTreeMap<VoiceProvider, String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCredentialBundlePayload {
    version: u8,
    #[serde(default)]
    voice: BTreeMap<String, serde_json::Value>,
}

impl CredentialBundlePayload {
    const CURRENT_VERSION: u8 = 1;

    pub(crate) fn parse(raw: &str) -> Result<BTreeMap<VoiceProvider, String>, ()> {
        use serde::de::{value::Error as DeError, IntoDeserializer};
        use serde::Deserialize;

        let payload: RawCredentialBundlePayload = serde_json::from_str(raw).map_err(|_| ())?;
        if payload.version != Self::CURRENT_VERSION {
            return Err(());
        }
        let mut cleaned = BTreeMap::new();
        for (raw_key, raw_val) in payload.voice {
            // Silently drop retired providers so upgrading bundles never read as Corrupt.
            if matches!(raw_key.trim().to_ascii_lowercase().as_str(), "grok" | "mimo") {
                continue;
            }
            let provider =
                VoiceProvider::deserialize(IntoDeserializer::<DeError>::into_deserializer(
                    raw_key.as_str(),
                ))
                .map_err(|_| ())?;
            let secret = raw_val.as_str().ok_or(())?;
            if !provider.requires_api_key() {
                continue;
            }
            let trimmed = secret.trim();
            if !trimmed.is_empty() {
                cleaned.insert(provider, trimmed.to_string());
            }
        }
        Ok(cleaned)
    }

    pub(crate) fn encode(voice: &BTreeMap<VoiceProvider, String>) -> String {
        serde_json::to_string(&Self {
            version: Self::CURRENT_VERSION,
            voice: voice.clone(),
        })
        .unwrap_or_else(|_| r#"{"version":1,"voice":{}}"#.to_string())
    }
}

pub const ERR_SEC_SUCCESS: i32 = 0;
pub const ERR_SEC_USER_CANCELED: i32 = -128;
pub const ERR_SEC_AUTH_FAILED: i32 = -25293;
pub const ERR_SEC_DUPLICATE_ITEM: i32 = -25299;
pub const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;
pub const ERR_SEC_INTERACTION_NOT_ALLOWED: i32 = -25308;
pub const ERR_SEC_MISSING_ENTITLEMENT: i32 = -34018;
pub const ERR_SEC_DECODE: i32 = -26275;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeychainPartition {
    LegacyFile,
    DataProtection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeychainStoragePolicy {
    pub primary_partition: KeychainPartition,
    pub data_protection_entitled: bool,
}

impl KeychainStoragePolicy {
    pub const fn legacy_default() -> Self {
        Self {
            primary_partition: KeychainPartition::LegacyFile,
            data_protection_entitled: false,
        }
    }

    pub fn detect_for_current_process() -> Self {
        let has_profile = Self::has_embedded_provisioning_profile();
        let has_entitlement = Self::has_keychain_access_groups_entitlement();
        if has_profile && has_entitlement {
            Self {
                primary_partition: KeychainPartition::DataProtection,
                data_protection_entitled: true,
            }
        } else {
            Self::legacy_default()
        }
    }

    fn has_embedded_provisioning_profile() -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        exe.ancestors().any(|ancestor| {
            ancestor.extension().and_then(|ext| ext.to_str()) == Some("app")
                && ancestor
                    .join("Contents")
                    .join("embedded.provisionprofile")
                    .is_file()
        })
    }

    fn has_keychain_access_groups_entitlement() -> bool {
        #[cfg(target_os = "macos")]
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let task = SecTaskCreateFromSelf(std::ptr::null());
            let mut entitled = false;
            if !task.is_null() {
                let key = SecurityFrameworkKeychain::ns_string("keychain-access-groups");
                let mut err: *const std::ffi::c_void = std::ptr::null();
                let val = SecTaskCopyValueForEntitlement(task, key, &mut err);
                if !val.is_null() {
                    if CFGetTypeID(val) == CFArrayGetTypeID() && CFArrayGetCount(val) > 0 {
                        entitled = true;
                    }
                    CFRelease(val);
                }
                if !err.is_null() {
                    CFRelease(err);
                }
                CFRelease(task);
            }
            objc_autoreleasePoolPop(pool);
            entitled
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeychainItemLocator {
    pub partition: KeychainPartition,
    pub service: String,
    pub account: String,
}

impl KeychainItemLocator {
    pub fn bundle(partition: KeychainPartition) -> Self {
        Self {
            partition,
            service: BUNDLE_SERVICE.to_string(),
            account: BUNDLE_ACCOUNT.to_string(),
        }
    }

    pub fn legacy_sonori_bundle(partition: KeychainPartition) -> Self {
        Self {
            partition,
            service: LEGACY_SONORI_BUNDLE_SERVICE.to_string(),
            account: BUNDLE_ACCOUNT.to_string(),
        }
    }

    pub fn legacy_voice(provider: VoiceProvider) -> Self {
        Self {
            partition: KeychainPartition::LegacyFile,
            service: format!("com.sonori.agentvoice.voice.{}", provider.slug()),
            account: "api-key".to_string(),
        }
    }

    pub fn legacy_text_service(id: &str) -> Self {
        Self {
            partition: KeychainPartition::LegacyFile,
            service: "com.sonori.agentvoice.text-service".to_string(),
            account: id.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeychainRecord {
    pub value: String,
    pub label: Option<String>,
}

pub trait KeychainBackend: Send + Sync {
    fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32>;
    fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32>;
    fn add(&self, locator: &KeychainItemLocator, label: &str, value: &str) -> Result<(), i32>;
    fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32>;
}

pub struct SecurityFrameworkKeychain {
    policy: KeychainStoragePolicy,
}

impl SecurityFrameworkKeychain {
    pub const fn new(policy: KeychainStoragePolicy) -> Self {
        Self { policy }
    }

    fn ensure_partition_permitted(&self, partition: KeychainPartition) -> Result<(), i32> {
        if partition == KeychainPartition::DataProtection && !self.policy.data_protection_entitled
        {
            Err(ERR_SEC_MISSING_ENTITLEMENT)
        } else {
            Ok(())
        }
    }
}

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

        let cls = unsafe { objc_getClass(c"NSString".as_ptr()) };
        let alloc_sel = unsafe { sel_registerName(c"alloc".as_ptr()) };
        let init_sel =
            unsafe { sel_registerName(c"initWithBytes:length:encoding:".as_ptr()) };
        let autorelease_sel = unsafe { sel_registerName(c"autorelease".as_ptr()) };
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
        let cls = unsafe { objc_getClass(c"NSData".as_ptr()) };
        let sel = unsafe { sel_registerName(c"dataWithBytes:length:".as_ptr()) };
        let msg: MsgSendBytesLen =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { msg(cls, sel, s.as_ptr().cast(), s.len()) }
    }

    unsafe fn new_mutable_dict() -> *const std::ffi::c_void {
        type MsgSendNoArg = unsafe extern "C" fn(
            *const std::ffi::c_void,
            *const std::ffi::c_void,
        ) -> *const std::ffi::c_void;
        let cls = unsafe { objc_getClass(c"NSMutableDictionary".as_ptr()) };
        let sel = unsafe { sel_registerName(c"dictionary".as_ptr()) };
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
            let sel = unsafe { sel_registerName(c"setObject:forKey:".as_ptr()) };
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
        let sel = unsafe { sel_registerName(c"objectForKey:".as_ptr()) };
        let msg: MsgSendGet =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { msg(dict, sel, key) }
    }

    unsafe fn base_query(locator: &KeychainItemLocator) -> *const std::ffi::c_void {
        let dict = unsafe { Self::new_mutable_dict() };
        unsafe {
            Self::dict_set(dict, kSecClass, kSecClassGenericPassword);
            Self::dict_set(dict, kSecAttrService, Self::ns_string(&locator.service));
            Self::dict_set(dict, kSecAttrAccount, Self::ns_string(&locator.account));
            if locator.partition == KeychainPartition::DataProtection {
                Self::dict_set(dict, kSecUseDataProtectionKeychain, kCFBooleanTrue);
            }
        }
        dict
    }
}

impl KeychainBackend for SecurityFrameworkKeychain {
    fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
        self.ensure_partition_permitted(locator.partition)?;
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
            let query = Self::base_query(locator);
            Self::dict_set(query, kSecReturnData, kCFBooleanTrue);
            Self::dict_set(query, kSecReturnAttributes, kCFBooleanTrue);
            Self::dict_set(query, kSecMatchLimit, kSecMatchLimitOne);

            let mut result: *const std::ffi::c_void = std::ptr::null();
            let status = SecItemCopyMatching(query, &mut result);
            if status != ERR_SEC_SUCCESS || result.is_null() {
                if !result.is_null() {
                    CFRelease(result);
                }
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
                let bytes_sel = sel_registerName(c"bytes".as_ptr());
                let len_sel = sel_registerName(c"length".as_ptr());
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
                let utf8_sel = sel_registerName(c"UTF8String".as_ptr());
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
            let _ = locator;
            Err(ERR_SEC_ITEM_NOT_FOUND)
        }
    }

    fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32> {
        self.ensure_partition_permitted(locator.partition)?;
        #[cfg(target_os = "macos")]
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let query = Self::base_query(locator);
            Self::dict_set(query, kSecReturnAttributes, kCFBooleanTrue);
            Self::dict_set(query, kSecMatchLimit, kSecMatchLimitOne);

            let mut result: *const std::ffi::c_void = std::ptr::null();
            let status = SecItemCopyMatching(query, &mut result);
            if !result.is_null() {
                CFRelease(result);
            }
            objc_autoreleasePoolPop(pool);
            match status {
                ERR_SEC_SUCCESS => Ok(true),
                ERR_SEC_ITEM_NOT_FOUND => Ok(false),
                other => Err(other),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = locator;
            Ok(false)
        }
    }

    fn add(&self, locator: &KeychainItemLocator, label: &str, value: &str) -> Result<(), i32> {
        self.ensure_partition_permitted(locator.partition)?;
        #[cfg(target_os = "macos")]
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let add_query = Self::base_query(locator);
            Self::dict_set(add_query, kSecAttrLabel, Self::ns_string(label));
            Self::dict_set(add_query, kSecValueData, Self::ns_data(value));

            let status = SecItemAdd(add_query, std::ptr::null_mut());
            objc_autoreleasePoolPop(pool);
            if status == ERR_SEC_SUCCESS {
                Ok(())
            } else {
                Err(status)
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (locator, label, value);
            Err(ERR_SEC_ITEM_NOT_FOUND)
        }
    }

    fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32> {
        self.ensure_partition_permitted(locator.partition)?;
        #[cfg(target_os = "macos")]
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let query = Self::base_query(locator);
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
            let _ = locator;
            Ok(())
        }
    }
}

/// Signal entry through the sender, then wait for the test to release the receiver.
type OperationGate = (mpsc::Sender<()>, mpsc::Receiver<()>);

#[derive(Default)]
pub struct InMemoryKeychainBackend {
    records: Mutex<BTreeMap<KeychainItemLocator, KeychainRecord>>,
    read_status_overrides: Mutex<BTreeMap<KeychainItemLocator, i32>>,
    add_status_overrides: Mutex<BTreeMap<KeychainItemLocator, i32>>,
    delete_status_overrides: Mutex<BTreeMap<KeychainItemLocator, i32>>,
    read_gates: Mutex<BTreeMap<KeychainItemLocator, OperationGate>>,
    write_gates: Mutex<BTreeMap<KeychainItemLocator, OperationGate>>,
}

impl InMemoryKeychainBackend {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn lock_or_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_override<T: Copy>(
        map: &Mutex<BTreeMap<KeychainItemLocator, T>>,
        locator: &KeychainItemLocator,
        value: Option<T>,
    ) {
        let mut guard = Self::lock_or_recover(map);
        if let Some(v) = value {
            guard.insert(locator.clone(), v);
        } else {
            guard.remove(locator);
        }
    }

    pub fn set_raw_record(
        &self,
        locator: &KeychainItemLocator,
        value: impl Into<String>,
        label: Option<&str>,
    ) {
        Self::lock_or_recover(&self.records).insert(
            locator.clone(),
            KeychainRecord {
                value: value.into(),
                label: label.map(str::to_string),
            },
        );
    }

    pub fn set_read_status_override(&self, locator: &KeychainItemLocator, status: Option<i32>) {
        Self::set_override(&self.read_status_overrides, locator, status);
    }

    pub fn set_add_status_override(&self, locator: &KeychainItemLocator, status: Option<i32>) {
        Self::set_override(&self.add_status_overrides, locator, status);
    }

    pub fn set_delete_status_override(&self, locator: &KeychainItemLocator, status: Option<i32>) {
        Self::set_override(&self.delete_status_overrides, locator, status);
    }

    fn hold_next(
        gates: &Mutex<BTreeMap<KeychainItemLocator, OperationGate>>,
        locator: &KeychainItemLocator,
    ) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered, ready) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        Self::lock_or_recover(gates).insert(locator.clone(), (entered, resume));
        (ready, release)
    }

    fn await_release(gates: &Mutex<BTreeMap<KeychainItemLocator, OperationGate>>, locator: &KeychainItemLocator) {
        let gate = Self::lock_or_recover(gates).remove(locator);
        if let Some((entered, resume)) = gate {
            let _ = entered.send(());
            // Dropping the sender also releases the gate during test cleanup.
            if let Err(mpsc::RecvTimeoutError::Timeout) =
                resume.recv_timeout(std::time::Duration::from_secs(5))
            {
                panic!("keychain operation was not released within 5s");
            }
        }
    }

    pub fn hold_next_read(&self, locator: &KeychainItemLocator) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        Self::hold_next(&self.read_gates, locator)
    }

    pub fn hold_next_write(&self, locator: &KeychainItemLocator) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        Self::hold_next(&self.write_gates, locator)
    }

    pub fn raw_record(&self, locator: &KeychainItemLocator) -> Option<KeychainRecord> {
        Self::lock_or_recover(&self.records).get(locator).cloned()
    }
}

impl KeychainBackend for InMemoryKeychainBackend {
    fn copy_matching(&self, locator: &KeychainItemLocator) -> Result<KeychainRecord, i32> {
        Self::await_release(&self.read_gates, locator);
        if let Some(code) = Self::lock_or_recover(&self.read_status_overrides)
            .get(locator)
            .copied()
        {
            return Err(code);
        }
        Self::lock_or_recover(&self.records)
            .get(locator)
            .cloned()
            .ok_or(ERR_SEC_ITEM_NOT_FOUND)
    }

    fn item_exists(&self, locator: &KeychainItemLocator) -> Result<bool, i32> {
        Ok(Self::lock_or_recover(&self.records).contains_key(locator))
    }

    fn add(&self, locator: &KeychainItemLocator, label: &str, value: &str) -> Result<(), i32> {
        Self::await_release(&self.write_gates, locator);
        if let Some(code) = Self::lock_or_recover(&self.add_status_overrides)
            .get(locator)
            .copied()
        {
            return Err(code);
        }
        let mut records = Self::lock_or_recover(&self.records);
        if records.contains_key(locator) {
            return Err(ERR_SEC_DUPLICATE_ITEM);
        }
        records.insert(
            locator.clone(),
            KeychainRecord {
                value: value.to_string(),
                label: Some(label.to_string()),
            },
        );
        Ok(())
    }

    fn delete(&self, locator: &KeychainItemLocator) -> Result<(), i32> {
        Self::await_release(&self.write_gates, locator);
        if let Some(code) = Self::lock_or_recover(&self.delete_status_overrides)
            .get(locator)
            .copied()
        {
            return Err(code);
        }
        Self::lock_or_recover(&self.records).remove(locator);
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
