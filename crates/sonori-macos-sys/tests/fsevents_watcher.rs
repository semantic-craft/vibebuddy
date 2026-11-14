#![cfg(target_os = "macos")]

use sonori_macos_sys::{
    open_child_regular_file_nofollow, open_regular_file_nofollow,
    open_relpath_regular_file_nofollow, MacosFsEventWatcher,
};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

struct TempDirGuard {
    path: PathBuf,
}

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
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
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
    })
    .expect("start FSEvents watcher");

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

#[test]
fn dropping_watcher_inside_callback_and_nofollow_open_work_safely() {
    let dir = TempDirGuard::new("fsevents-reentrant");
    let real = dir.path.join("real.txt");
    let link = dir.path.join("link.txt");
    fs::write(&real, b"ok").expect("write real file");
    symlink(&real, &link).expect("create symlink");
    assert!(open_regular_file_nofollow(&real).is_ok());
    assert!(open_regular_file_nofollow(&link).is_err());
    assert!(open_regular_file_nofollow(&dir.path).is_err());
    let sym_dir = dir.path.join("sym-dir");
    symlink(&dir.path, &sym_dir).expect("create symlinked dir");
    assert!(open_child_regular_file_nofollow(&dir.path, "real.txt").is_ok());
    assert!(open_child_regular_file_nofollow(&dir.path, "link.txt").is_err());
    assert!(open_child_regular_file_nofollow(&sym_dir, "real.txt").is_err());
    assert!(open_child_regular_file_nofollow(&dir.path, "../real.txt").is_err());
    assert!(open_child_regular_file_nofollow(&dir.path, "..").is_err());

    let nested = dir.path.join("a").join("b");
    fs::create_dir_all(&nested).expect("create nested");
    let nested_file = nested.join("leaf.txt");
    fs::write(&nested_file, b"ok").expect("write nested");
    let sub_link = dir.path.join("a").join("sym-b");
    symlink(&nested, &sub_link).expect("create intermediate symlink");
    let nested_leaf_link = nested.join("sym-leaf.txt");
    symlink(&nested_file, &nested_leaf_link).expect("create nested leaf symlink");
    assert!(open_relpath_regular_file_nofollow(&dir.path, Path::new("a/b/leaf.txt")).is_ok());
    assert!(open_relpath_regular_file_nofollow(&dir.path, Path::new("a/sym-b/leaf.txt")).is_err());
    assert!(open_relpath_regular_file_nofollow(&dir.path, Path::new("a/b/sym-leaf.txt")).is_err());
    assert!(open_relpath_regular_file_nofollow(&dir.path, Path::new("a/../a/b/leaf.txt")).is_err());
    assert!(open_relpath_regular_file_nofollow(&dir.path, Path::new("/etc/passwd")).is_err());
    assert!(open_relpath_regular_file_nofollow(&dir.path, Path::new("")).is_err());
    let deep = "d/".repeat(16) + "leaf.txt";
    assert!(open_relpath_regular_file_nofollow(&dir.path, Path::new(&deep)).is_err());

    let slot: Arc<Mutex<Option<MacosFsEventWatcher>>> = Arc::new(Mutex::new(None));
    let fired = Arc::new(AtomicUsize::new(0));
    let (done_tx, done_rx) = mpsc::channel();
    let slot_cb = Arc::clone(&slot);
    let fired_cb = Arc::clone(&fired);
    let watcher = MacosFsEventWatcher::start(&dir.path, move || {
        fired_cb.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = slot_cb.lock() {
            drop(guard.take());
        }
        let _ = done_tx.send(());
    })
    .expect("start reentrant FSEvents watcher");
    *slot.lock().expect("lock slot") = Some(watcher);

    std::thread::sleep(Duration::from_millis(50));
    fs::write(dir.path.join("trigger.txt"), b"x").expect("write trigger");
    done_rx.recv_timeout(Duration::from_secs(3)).expect("reentrant drop must not deadlock");
    assert_eq!(fired.load(Ordering::SeqCst), 1);
    fs::write(dir.path.join("after.txt"), b"y").expect("write after");
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(fired.load(Ordering::SeqCst), 1);
}

#[test]
fn fsevents_watcher_fires_on_empty_dir_removal() {
    let dir = TempDirGuard::new("fsevents-watchroot");
    let empty_dir = dir.path.join("empty");
    fs::create_dir_all(&empty_dir).expect("create empty watch dir");
    let calls = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();
    let calls_cb = Arc::clone(&calls);
    let _watcher = MacosFsEventWatcher::start(&empty_dir, move || {
        calls_cb.fetch_add(1, Ordering::SeqCst);
        let _ = tx.send(());
    })
    .expect("start FSEvents watcher on empty dir");

    std::thread::sleep(Duration::from_millis(50));
    fs::remove_dir(&empty_dir).expect("remove empty watched dir");
    let deadline = Instant::now() + Duration::from_secs(3);
    while calls.load(Ordering::SeqCst) == 0 {
        let rem = deadline.saturating_duration_since(Instant::now());
        assert!(!rem.is_zero(), "timed out waiting for FSEvents WatchRoot callback");
        let _ = rx.recv_timeout(rem.min(Duration::from_millis(200)));
    }
}
