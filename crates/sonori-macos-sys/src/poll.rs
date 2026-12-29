use std::{io, os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd}, sync::Arc};
#[cfg(target_os = "macos")]
use std::ffi::{c_int, c_uint};

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sonori_pipe_nonblocking(fds: *mut c_int) -> c_int;
    fn sonori_pipe_write_wake(fd: c_int) -> c_int;
    fn sonori_pipe_drain(fd: c_int);
    fn sonori_poll_fds(fds: *const c_int, req_masks: *const c_uint, out_masks: *mut c_uint, count: c_int, timeout_ms: c_int) -> c_int;
}

#[derive(Clone, Debug)]
pub struct WakeSender(Arc<OwnedFd>);

impl WakeSender {
    pub fn wake(&self) {
        #[cfg(target_os = "macos")]
        unsafe { let _ = sonori_pipe_write_wake(self.0.as_raw_fd()); }
    }
}

pub struct WakePipe {
    read_fd: OwnedFd,
    sender: WakeSender,
}

impl WakePipe {
    pub fn new() -> io::Result<Self> {
        #[cfg(target_os = "macos")]
        {
            let mut fds = [-1 as c_int; 2];
            if unsafe { sonori_pipe_nonblocking(fds.as_mut_ptr()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                read_fd: unsafe { OwnedFd::from_raw_fd(fds[0]) },
                sender: WakeSender(Arc::new(unsafe { OwnedFd::from_raw_fd(fds[1]) })),
            })
        }
        #[cfg(not(target_os = "macos"))]
        Err(io::Error::new(io::ErrorKind::Unsupported, "WakePipe requires macOS"))
    }

    pub fn sender(&self) -> WakeSender { self.sender.clone() }
    pub fn read_raw_fd(&self) -> RawFd { self.read_fd.as_raw_fd() }
    pub fn drain(&self) {
        #[cfg(target_os = "macos")]
        unsafe { sonori_pipe_drain(self.read_fd.as_raw_fd()); }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollInterest { pub fd: RawFd, pub read: bool, pub write: bool }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollResult { pub readable: bool, pub writable: bool, pub hangup_or_err: bool }

pub fn poll_fds(entries: &[PollInterest], timeout_ms: i32) -> io::Result<Vec<PollResult>> {
    #[cfg(target_os = "macos")]
    {
        let fds: Vec<c_int> = entries.iter().map(|e| e.fd as c_int).collect();
        let req_masks: Vec<c_uint> = entries.iter().map(|e| u32::from(e.read) | (u32::from(e.write) << 1)).collect();
        let mut out_masks = vec![0 as c_uint; entries.len()];
        let count = c_int::try_from(entries.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "poll fd count overflow"))?;
        let rc = unsafe { sonori_poll_fds(fds.as_ptr(), req_masks.as_ptr(), out_masks.as_mut_ptr(), count, timeout_ms as c_int) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(out_masks.into_iter().map(|m| PollResult { readable: (m & 1) != 0, writable: (m & 2) != 0, hangup_or_err: (m & 4) != 0 }).collect())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (entries, timeout_ms);
        Err(io::Error::new(io::ErrorKind::Unsupported, "poll_fds requires macOS"))
    }
}

/// Retry a drain operation only when its descriptor signals. A separate
/// wake pipe caps the entire wait, including streams of unrelated events.
pub fn poll_until(fd: RawFd, limit: std::time::Duration, mut drain: impl FnMut() -> bool) -> bool {
    if drain() {
        return true;
    }
    let Ok(timer) = WakePipe::new() else { return false };
    let interests = [fd, timer.read_raw_fd()].map(|fd| PollInterest { fd, read: true, write: false });
    let (done, rx) = std::sync::mpsc::channel::<()>();
    let wake = timer.sender();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            if rx.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                wake.wake();
            }
        });
        // Dropping the sender disarms the timer before the scope joins it.
        let _done = done;
        loop {
            let Ok(ready) = poll_fds(&interests, -1) else { return false };
            if ready[1].readable || ready.iter().any(|r| r.hangup_or_err) {
                return false;
            }
            if ready[0].readable && drain() {
                return true;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn poll_until_rechecks_only_on_wake_and_bounds_a_quiet_pipe() {
        use std::time::Duration;
        let pipe = WakePipe::new().unwrap();
        let mut drains = 0;
        assert!(poll_until(pipe.read_raw_fd(), Duration::from_secs(1), || {
            pipe.drain();
            drains += 1;
            if drains < 3 {
                pipe.sender().wake();
            }
            drains == 3
        }));
        assert!(!poll_until(pipe.read_raw_fd(), Duration::ZERO, || {
            drains += 1;
            false
        }));
        assert_eq!(drains, 4);
    }

    #[test]
    fn wake_pipe_wakes_poll_from_other_thread_and_drains_cleanly() {
        let pipe = WakePipe::new().expect("create wake pipe");
        let interest = [PollInterest { fd: pipe.read_raw_fd(), read: true, write: false }];
        assert_eq!(poll_fds(&interest, 0).expect("zero timeout poll"), vec![PollResult { readable: false, writable: false, hangup_or_err: false }]);

        let sender = pipe.sender();
        let t = thread::spawn(move || sender.wake());
        let ready = poll_fds(&interest, 100).expect("blocking poll");
        t.join().expect("join waker thread");

        assert!(ready[0].readable);

        pipe.drain();
        assert_eq!(poll_fds(&interest, 0).expect("poll after drain"), vec![PollResult { readable: false, writable: false, hangup_or_err: false }]);

        let sender_after_drop = pipe.sender();
        drop(pipe);
        sender_after_drop.wake();
    }
}
