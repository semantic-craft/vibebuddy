use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Check latency on the calling thread (including non-Send native handles).
/// The observer starts before the operation and never drives its progress.
pub struct Deadline {
    done: mpsc::SyncSender<()>,
    observer: thread::JoinHandle<bool>,
    limit: Duration,
}

impl Deadline {
    pub fn start(limit: Duration) -> Self {
        let (armed, ready) = mpsc::sync_channel(0);
        let (done, rx) = mpsc::sync_channel(0);
        let observer = thread::spawn(move || {
            armed.send(()).unwrap();
            rx.recv_timeout(limit).is_ok()
        });
        ready.recv().unwrap();
        Self {
            done,
            observer,
            limit,
        }
    }

    #[track_caller]
    pub fn finish(self) {
        let _ = self.done.send(());
        assert!(self.observer.join().unwrap(), "exceeded {:?}", self.limit);
    }
}
