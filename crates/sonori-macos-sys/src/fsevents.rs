use std::{ffi::CString, fmt, fs::File, io, path::Path, ptr::NonNull};
#[cfg(target_os = "macos")]
use std::{ffi::{c_char, c_int, c_void}, os::fd::FromRawFd, sync::Mutex};

#[cfg(target_os = "macos")]
type SonoriFsEventCallback = Option<unsafe extern "C" fn(*mut c_void)>;
#[cfg(target_os = "macos")]
type SonoriFsEventDispose = Option<unsafe extern "C" fn(*mut c_void)>;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sonori_fsevents_start(path_utf8: *const c_char, latency_secs: f64, ctx: *mut c_void, cb: SonoriFsEventCallback, dispose_cb: SonoriFsEventDispose) -> *mut c_void;
    fn sonori_fsevents_stop_and_release(handle: *mut c_void);
    fn sonori_open_readonly_nofollow(path_utf8: *const c_char) -> c_int;
    fn sonori_open_child_readonly_nofollow(dir_utf8: *const c_char, name_utf8: *const c_char) -> c_int;
}

#[cfg(target_os = "macos")]
struct FsEventCallbackCtx {
    callback: Mutex<Box<dyn FnMut() + Send>>,
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn on_fs_event(ctx: *mut c_void) {
    if ctx.is_null() { return; }
    let state = &*(ctx as *const FsEventCallbackCtx);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Ok(mut guard) = state.callback.lock() { (*guard)(); }
    }));
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn dispose_fs_event(ctx: *mut c_void) {
    if !ctx.is_null() { drop(Box::from_raw(ctx as *mut FsEventCallbackCtx)); }
}

fn validate_c_path(path: &Path) -> Result<CString, String> {
    let s = path.to_str().ok_or_else(|| "watch path is not valid UTF-8".to_string())?;
    if s.is_empty() { return Err("watch path is empty".to_string()); }
    CString::new(s).map_err(|_| "watch path contains NUL byte".to_string())
}

#[cfg(target_os = "macos")]
fn file_from_regular_fd(fd: c_int) -> io::Result<File> {
    if fd < 0 { return Err(io::Error::last_os_error()); }
    let file = unsafe { File::from_raw_fd(fd) };
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path is not a regular file"));
    }
    Ok(file)
}

pub fn open_regular_file_nofollow(path: &Path) -> io::Result<File> {
    let c_path = validate_c_path(path).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    #[cfg(target_os = "macos")]
    { file_from_regular_fd(unsafe { sonori_open_readonly_nofollow(c_path.as_ptr()) }) }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = c_path;
        Err(io::Error::new(io::ErrorKind::Unsupported, "FSEvents bridge requires macOS"))
    }
}

pub fn open_child_regular_file_nofollow(dir: &Path, name: &str) -> io::Result<File> {
    if name.is_empty() || name.contains('/') || matches!(name, "." | "..") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid child file name"));
    }
    let c_dir = validate_c_path(dir).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let c_name = CString::new(name).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "child name contains NUL byte"))?;
    #[cfg(target_os = "macos")]
    { file_from_regular_fd(unsafe { sonori_open_child_readonly_nofollow(c_dir.as_ptr(), c_name.as_ptr()) }) }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (c_dir, c_name);
        Err(io::Error::new(io::ErrorKind::Unsupported, "FSEvents bridge requires macOS"))
    }
}

pub struct MacosFsEventWatcher {
    #[cfg(target_os = "macos")]
    handle: NonNull<c_void>,
    #[cfg(not(target_os = "macos"))]
    handle: NonNull<()>,
}

unsafe impl Send for MacosFsEventWatcher {}

impl fmt::Debug for MacosFsEventWatcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MacosFsEventWatcher").field("handle", &self.handle).finish()
    }
}

impl MacosFsEventWatcher {
    pub fn start(path: &Path, callback: impl FnMut() + Send + 'static) -> Result<Self, String> {
        let c_path = validate_c_path(path)?;
        #[cfg(target_os = "macos")]
        {
            let raw_ctx = Box::into_raw(Box::new(FsEventCallbackCtx { callback: Mutex::new(Box::new(callback)) }));
            let handle = unsafe { sonori_fsevents_start(c_path.as_ptr(), 0.20, raw_ctx.cast(), Some(on_fs_event), Some(dispose_fs_event)) };
            match NonNull::new(handle) {
                Some(handle) => Ok(Self { handle }),
                None => {
                    unsafe { drop(Box::from_raw(raw_ctx)); }
                    Err(format!("failed to start FSEvents stream for {}", path.display()))
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (c_path, callback);
            Err("FSEvents watcher requires macOS".to_string())
        }
    }
}

impl Drop for MacosFsEventWatcher {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        unsafe { sonori_fsevents_stop_and_release(self.handle.as_ptr()); }
    }
}
