pub mod actions;
mod intent;
mod presentation;
pub mod path_probe;
pub mod projection;
pub mod snapshot;
pub mod snapshot_bulletin;
pub mod snapshot_lineup;
pub mod snapshot_patch;
pub mod snapshot_settings;
pub mod state;

pub use actions::{
    apply_credential_action, apply_host_intent, CredentialAction, HostIntentEnvelope,
    WorkbenchUiIntent,
};
pub use path_probe::PathProber;
pub use projection::{project_workbench, DEFAULT_SYSTEM_VOICE};
pub use snapshot::{
    MenuBarSnapshot, MenuBarUpdatePillSnapshot, NowPlayingSnapshot, PersonaChipSnapshot,
    RecentDeliverySnapshot, StyleGroupSnapshot, WorkbenchSnapshot,
};
pub use snapshot_bulletin::{
    BulletinOverlaySnapshot, BulletinSettingsSnapshot, BulletinSlipSnapshot,
};
pub use snapshot_lineup::{
    ComboRowSnapshot, ComboSampleSnapshot, LineupPlatformRowSnapshot, LineupSpeakerCardSnapshot,
    LineupWallSnapshot, VoiceCatalogItemSnapshot, VoiceDrawerSnapshot, VoicePickerSnapshot,
};
pub use snapshot_patch::{
    project_workbench_patch, ShellStatePatch, SurfaceRevisions, WorkbenchSurfacePatch,
};
pub use snapshot_settings::{
    AnnounceSettingsSnapshot, GeneralSettingsSnapshot, OnboardingSnapshot,
    OnboardingSourceRowSnapshot, PersonasSettingsSnapshot, PlatformDetailSettingSnapshot,
    PlatformEvidenceRowSnapshot, PlatformsSettingsSnapshot, ProviderRowSnapshot,
    SettingsSidebarItemSnapshot, ShellSettingsSnapshot, StatusSettingsSnapshot,
    VoicesSettingsSnapshot,
};
pub use sonori_contract::{
    CapsulePanelState, HostShellMachine, LaunchPolicySnapshot, ScreenRect, SettingsTabId,
};
pub use state::{
    BrandTileSpec, CliConfigEnvelope, CliConfigObject, DrawerComboField, DrawerTabId,
    HostRuntimeCore, LineupLifecycleFilter, SonoriRuntime, StatusFilterId, SuzuBellState,
    WorkbenchState,
};

use sonori_app::CliArgs;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::Mutex;
use std::time::Duration;

pub const SONORI_HOST_API_VERSION: u32 = 1;
pub const SONORI_STATUS_OK: i32 = 0;
pub const SONORI_STATUS_ERR_NULL_PTR: i32 = -1;
pub const SONORI_STATUS_ERR_UTF8: i32 = -2;
pub const SONORI_STATUS_ERR_JSON: i32 = -3;
pub const SONORI_STATUS_ERR_PANIC: i32 = -4;
pub const SONORI_STATUS_ERR_VALIDATION: i32 = -5;

fn parse_c_str<'a>(raw: *const c_char) -> Result<&'a str, i32> {
    if raw.is_null() {
        return Err(SONORI_STATUS_ERR_NULL_PTR);
    }
    unsafe { CStr::from_ptr(raw) }
        .to_str()
        .map_err(|_| SONORI_STATUS_ERR_UTF8)
}

#[no_mangle]
pub extern "C" fn sonori_host_api_version() -> u32 {
    SONORI_HOST_API_VERSION
}

/// # Safety
/// `cli_json` must be either null (for default isolated config) or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_create_with_cli_json(
    cli_json: *const c_char,
) -> *mut SonoriRuntime {
    let result = catch_unwind(|| {
        let cli_args = if cli_json.is_null() {
            CliArgs {
                ui_smoke_test: true,
                ..CliArgs::default()
            }
        } else {
            let raw = unsafe { CStr::from_ptr(cli_json) }.to_str().ok()?;
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                CliArgs {
                    ui_smoke_test: true,
                    ..CliArgs::default()
                }
            } else {
                let env: CliConfigEnvelope = serde_json::from_str(trimmed).ok()?;
                env.into_cli_args().ok()?
            }
        };
        let core = HostRuntimeCore::from_cli_args(cli_args).ok()?;
        let wakeup_fd = core.session.runtime.event_wakeup_fd().unwrap_or(-1);
        Some(Box::into_raw(Box::new(SonoriRuntime {
            inner: Mutex::new(core),
            wakeup_fd,
        })))
    });
    match result {
        Ok(Some(ptr)) => ptr,
        _ => ptr::null_mut(),
    }
}

/// # Safety
/// `runtime` must be either null or a pointer previously returned by `sonori_runtime_create_with_cli_json`.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_destroy(runtime: *mut SonoriRuntime) {
    if runtime.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let boxed = unsafe { Box::from_raw(runtime) };
        if let Ok(mut core) = boxed.inner.into_inner() {
            core.path_prober.shutdown();
            core.session.shutdown();
            if let Some(mut vs) = core.verification_session.take() {
                let _ = vs.cleanup();
            }
        }
    }));
}

/// # Safety
/// `runtime` must be either null or a valid `SonoriRuntime` pointer.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_wakeup_fd(runtime: *mut SonoriRuntime) -> i32 {
    if runtime.is_null() {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe { (*runtime).wakeup_fd })).unwrap_or(-1)
}

/// # Safety
/// `runtime` must be either null or a valid `SonoriRuntime` pointer.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_poll_revision(runtime: *mut SonoriRuntime) -> u64 {
    if runtime.is_null() {
        return 0;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let rt = unsafe { &*runtime };
        let mut core = rt.inner.lock().ok()?;
        Some(core.poll_and_advance())
    }));
    match res {
        Ok(Some(rev)) => rev,
        _ => 0,
    }
}

/// # Safety
/// `runtime` must be either null or a valid `SonoriRuntime` pointer.
/// The returned string must be freed with `sonori_string_free`.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_snapshot_json(runtime: *mut SonoriRuntime) -> *mut c_char {
    if runtime.is_null() {
        return ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let rt = unsafe { &*runtime };
        let mut core = rt.inner.lock().ok()?;
        if !core.is_isolated {
            if core.was_isolated {
                core.was_isolated = false;
                core.enqueue_all_speaker_paths();
            } else {
                core.enqueue_uncached_speaker_paths();
            }
            core.path_prober.wait_settled(Duration::from_millis(200));
        }
        let _ = core.poll_and_advance();
        let snap = project_workbench(&core);
        let json = serde_json::to_string(&snap).ok()?;
        CString::new(json).ok().map(CString::into_raw)
    }));
    match res {
        Ok(Some(ptr)) => ptr,
        _ => ptr::null_mut(),
    }
}

/// # Safety
/// `runtime` must be either null or a valid `SonoriRuntime` pointer.
/// The returned string must be freed with `sonori_string_free`.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_poll_surface_patch_json(
    runtime: *mut SonoriRuntime,
    since_revision: u64,
) -> *mut c_char {
    if runtime.is_null() {
        return ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let rt = unsafe { &*runtime };
        let mut core = rt.inner.lock().ok()?;
        let _ = core.poll_and_advance();
        let patch = project_workbench_patch(&core, since_revision);
        let json = serde_json::to_string(&patch).ok()?;
        CString::new(json).ok().map(CString::into_raw)
    }));
    match res {
        Ok(Some(ptr)) => ptr,
        _ => ptr::null_mut(),
    }
}

/// # Safety
/// `ptr` must be either null or a pointer returned by `sonori_runtime_snapshot_json` or
/// `sonori_runtime_poll_surface_patch_json`.
#[no_mangle]
pub unsafe extern "C" fn sonori_string_free(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    let _ = catch_unwind(|| {
        unsafe {
            let _ = CString::from_raw(ptr);
        };
    });
}

/// # Safety
/// `runtime` and `intent_json` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_dispatch_intent_json(
    runtime: *mut SonoriRuntime,
    intent_json: *const c_char,
) -> i32 {
    if runtime.is_null() || intent_json.is_null() {
        return SONORI_STATUS_ERR_NULL_PTR;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let raw = match parse_c_str(intent_json) {
            Ok(s) => s,
            Err(code) => return code,
        };
        let envelope: HostIntentEnvelope = match serde_json::from_str(raw) {
            Ok(v) => v,
            Err(_) => return SONORI_STATUS_ERR_JSON,
        };
        let rt = unsafe { &*runtime };
        let mut core = match rt.inner.lock() {
            Ok(guard) => guard,
            Err(_) => return SONORI_STATUS_ERR_PANIC,
        };
        apply_host_intent(&mut core, envelope);
        SONORI_STATUS_OK
    }));
    res.unwrap_or(SONORI_STATUS_ERR_PANIC)
}

/// # Safety
/// `runtime` and `action_json` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_credential_action_json(
    runtime: *mut SonoriRuntime,
    action_json: *const c_char,
) -> i32 {
    if runtime.is_null() || action_json.is_null() {
        return SONORI_STATUS_ERR_NULL_PTR;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let raw = match parse_c_str(action_json) {
            Ok(s) => s,
            Err(code) => return code,
        };
        let action: CredentialAction = match serde_json::from_str(raw) {
            Ok(v) => v,
            Err(_) => return SONORI_STATUS_ERR_JSON,
        };
        let rt = unsafe { &*runtime };
        let mut core = match rt.inner.lock() {
            Ok(guard) => guard,
            Err(_) => return SONORI_STATUS_ERR_PANIC,
        };
        match apply_credential_action(&mut core, action) {
            Ok(()) => SONORI_STATUS_OK,
            Err(_) => SONORI_STATUS_ERR_VALIDATION,
        }
    }));
    res.unwrap_or(SONORI_STATUS_ERR_PANIC)
}

/// # Safety
/// `runtime` must be either null or a valid `SonoriRuntime` pointer.
/// The returned string must be freed with `sonori_string_free`.
#[no_mangle]
pub unsafe extern "C" fn sonori_runtime_drain_mobile_broadcasts_json(
    runtime: *mut SonoriRuntime,
) -> *mut c_char {
    if runtime.is_null() {
        return ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let rt = unsafe { &*runtime };
        let mut core = rt.inner.lock().ok()?;
        let _ = core.poll_and_advance();
        let events = core.session.drain_mobile_broadcasts();
        let json = serde_json::to_string(&events).ok()?;
        CString::new(json).ok().map(CString::into_raw)
    }));
    match res {
        Ok(Some(ptr)) => ptr,
        _ => ptr::null_mut(),
    }
}
