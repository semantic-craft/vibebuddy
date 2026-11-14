use std::{ffi::{c_char, c_void, CString}, fmt, path::Path, ptr::NonNull, sync::Mutex};

type SonoriFsEventCallback = Option<unsafe extern "C" fn(*mut c_void)>;
type SonoriFsEventDispose = Option<unsafe extern "C" fn(*mut c_void)>;

unsafe extern "C" {
    fn sonori_fsevents_start(path_utf8: *const c_char, latency_secs: f64, ctx: *mut c_void, cb: SonoriFsEventCallback, dispose_cb: SonoriFsEventDispose) -> *mut c_void;
    fn sonori_fsevents_stop_and_release(handle: *mut c_void);
}

struct FsEventCallbackCtx {
    callback: Mutex<Box<dyn FnMut() + Send>>,
}

unsafe extern "C" fn on_fs_event(ctx: *mut c_void) {
    if ctx.is_null() { return; }
    let state = &*(ctx as *const FsEventCallbackCtx);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Ok(mut guard) = state.callback.lock() { (*guard)(); }
    }));
}

unsafe extern "C" fn dispose_fs_event(ctx: *mut c_void) {
    if !ctx.is_null() { drop(Box::from_raw(ctx as *mut FsEventCallbackCtx)); }
}

pub struct MacosFsEventWatcher {
    handle: NonNull<c_void>,
}

unsafe impl Send for MacosFsEventWatcher {}

impl fmt::Debug for MacosFsEventWatcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MacosFsEventWatcher").field("handle", &self.handle).finish()
    }
}

impl MacosFsEventWatcher {
    pub fn start(path: &Path, callback: impl FnMut() + Send + 'static) -> Result<Self, String> {
        let path_str = path.to_str().ok_or_else(|| "watch path is not valid UTF-8".to_string())?;
        if path_str.is_empty() { return Err("watch path is empty".to_string()); }
        let c_path = CString::new(path_str).map_err(|_| "watch path contains NUL byte".to_string())?;
        let raw_ctx = Box::into_raw(Box::new(FsEventCallbackCtx { callback: Mutex::new(Box::new(callback)) }));
        let handle = unsafe { sonori_fsevents_start(c_path.as_ptr(), 0.20, raw_ctx.cast(), Some(on_fs_event), Some(dispose_fs_event)) };
        match NonNull::new(handle) {
            Some(handle) => Ok(Self { handle }),
            None => {
                unsafe { drop(Box::from_raw(raw_ctx)); }
                Err(format!("failed to start FSEvents stream for {path_str}"))
            }
        }
    }
}

impl Drop for MacosFsEventWatcher {
    fn drop(&mut self) {
        unsafe { sonori_fsevents_stop_and_release(self.handle.as_ptr()); }
    }
}

#[cfg(test)]
mod tests {
    use super::MacosFsEventWatcher;
    use std::{fs, path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering}, mpsc, Arc}, time::{Duration, Instant}};

    struct TempDirGuard { path: PathBuf }
    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(1);
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("sonori-{prefix}-{}-{seq}", std::process::id()));
            fs::create_dir_all(&path).expect("create temp watch dir");
            Self { path }
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.path); }
    }

    #[test]
    fn fsevents_watcher_fires_on_file_write_and_stops_cleanly() {
        assert!(MacosFsEventWatcher::start(Path::new("/tmp/bad\0path"), || {}).is_err());
        let dir = TempDirGuard::new("fsevents");
        let calls = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        let calls_cb = Arc::clone(&calls);
        let watcher = MacosFsEventWatcher::start(&dir.path, move || {
            calls_cb.fetch_add(1, Ordering::SeqCst);
            let _ = tx.send(());
        }).expect("start FSEvents watcher");

        std::thread::sleep(Duration::from_millis(50));
        fs::write(dir.path.join("a.txt"), b"first").expect("write file a");
        let deadline = Instant::now() + Duration::from_secs(3);
        while calls.load(Ordering::SeqCst) == 0 {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero(), "timed out waiting for FSEvents callback");
            let _ = rx.recv_timeout(rem.min(Duration::from_millis(200)));
        }

        drop(watcher);
        std::thread::sleep(Duration::from_millis(50));
        let count_after_drop = calls.load(Ordering::SeqCst);
        fs::write(dir.path.join("b.txt"), b"second").expect("write file b");
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(calls.load(Ordering::SeqCst), count_after_drop, "callbacks must stop cleanly after drop");
    }
}
