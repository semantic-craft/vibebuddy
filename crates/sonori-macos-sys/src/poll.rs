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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread, time::{Duration, Instant}};

    #[test]
    fn wake_pipe_wakes_poll_from_other_thread_and_drains_cleanly() {
        let pipe = WakePipe::new().expect("create wake pipe");
        let interest = [PollInterest { fd: pipe.read_raw_fd(), read: true, write: false }];
        assert_eq!(poll_fds(&interest, 0).expect("zero timeout poll"), vec![PollResult { readable: false, writable: false, hangup_or_err: false }]);

        let sender = pipe.sender();
        let start = Instant::now();
        let t = thread::spawn(move || { thread::sleep(Duration::from_millis(10)); sender.wake(); });
        let ready = poll_fds(&interest, 1000).expect("blocking poll");
        let elapsed = start.elapsed();
        t.join().expect("join waker thread");

        assert!(elapsed < Duration::from_millis(100), "wake took {:?}", elapsed);
        assert!(ready[0].readable);

        pipe.drain();
        assert_eq!(poll_fds(&interest, 0).expect("poll after drain"), vec![PollResult { readable: false, writable: false, hangup_or_err: false }]);

        let sender_after_drop = pipe.sender();
        drop(pipe);
        sender_after_drop.wake();
    }
}
