use sonori_app::{EventSender, RuntimeEvent};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Default)]
struct ProbeState {
    cache: BTreeMap<String, bool>,
    pending: BTreeSet<String>,
    in_flight: BTreeSet<String>,
    scheduled_gen: u64,
    completed_gen: u64,
    worker_spawned: bool,
    worker_exited: bool,
    shutdown: bool,
}

pub struct PathProber {
    shared: Arc<(Mutex<ProbeState>, Condvar)>,
    event_tx: Option<EventSender>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl PathProber {
    pub fn new(event_tx: Option<EventSender>) -> Self {
        Self {
            shared: Arc::new((Mutex::new(ProbeState::default()), Condvar::new())),
            event_tx,
            worker: Mutex::new(None),
        }
    }

    pub fn is_alive(&self, path: &str) -> bool {
        self.shared
            .0
            .lock()
            .ok()
            .and_then(|st| st.cache.get(path).copied())
            .unwrap_or(true)
    }

    pub fn enqueue_paths<I>(&self, paths: I)
    where
        I: IntoIterator<Item = String>,
    {
        self.enqueue_filtered(paths, false);
    }

    pub fn enqueue_uncached_paths<I>(&self, paths: I)
    where
        I: IntoIterator<Item = String>,
    {
        self.enqueue_filtered(paths, true);
    }

    fn enqueue_filtered<I>(&self, paths: I, only_uncached: bool)
    where
        I: IntoIterator<Item = String>,
    {
        let (lock, cvar) = &*self.shared;
        let need_spawn = {
            let mut st = match lock.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if st.shutdown {
                return;
            }
            let mut added = false;
            for path in paths {
                if !path.starts_with('/') {
                    continue;
                }
                if only_uncached
                    && (st.cache.contains_key(&path)
                        || st.pending.contains(&path)
                        || st.in_flight.contains(&path))
                {
                    continue;
                }
                if st.pending.insert(path) {
                    added = true;
                }
            }
            if !added || st.pending.is_empty() {
                return;
            }
            st.scheduled_gen = st.scheduled_gen.saturating_add(1);
            if !st.worker_spawned {
                st.worker_spawned = true;
                true
            } else {
                false
            }
        };

        if need_spawn {
            let shared = Arc::clone(&self.shared);
            let event_tx = self.event_tx.clone();
            match thread::Builder::new()
                .name("sonori-path-prober".to_string())
                .spawn(move || run_probe_worker(shared, event_tx))
            {
                Ok(handle) => {
                    if let Ok(mut guard) = self.worker.lock() {
                        *guard = Some(handle);
                    }
                }
                Err(_) => {
                    if let Ok(mut st) = lock.lock() {
                        st.worker_spawned = false;
                        st.worker_exited = true;
                        st.completed_gen = st.scheduled_gen;
                        cvar.notify_all();
                    }
                }
            }
        } else {
            cvar.notify_one();
        }
    }

    pub fn wait_settled(&self, timeout: Duration) {
        let (lock, cvar) = &*self.shared;
        let mut st = match lock.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let target_gen = st.scheduled_gen;
        if st.completed_gen >= target_gen || st.shutdown || !st.worker_spawned {
            return;
        }
        let deadline = Instant::now() + timeout;
        while st.completed_gen < target_gen && !st.shutdown {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            match cvar.wait_timeout(st, rem) {
                Ok((g, res)) => {
                    st = g;
                    if res.timed_out() {
                        break;
                    }
                }
                Err(_) => return,
            }
        }
    }

    pub fn shutdown(&self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.shutdown = true;
            cvar.notify_all();
        }
        let Some(handle) = self.worker.lock().ok().and_then(|mut g| g.take()) else {
            return;
        };
        let exited = if let Ok(mut st) = lock.lock() {
            let deadline = Instant::now() + Duration::from_millis(100);
            while !st.worker_exited {
                let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                    break;
                };
                match cvar.wait_timeout(st, rem) {
                    Ok((g, res)) => {
                        st = g;
                        if res.timed_out() {
                            break;
                        }
                    }
                    Err(_) => return,
                }
            }
            st.worker_exited
        } else {
            false
        };
        if exited {
            let _ = handle.join();
        }
    }
}

impl Drop for PathProber {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct WorkerExitGuard {
    shared: Arc<(Mutex<ProbeState>, Condvar)>,
}

impl Drop for WorkerExitGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.worker_exited = true;
            cvar.notify_all();
        }
    }
}

fn run_probe_worker(
    shared: Arc<(Mutex<ProbeState>, Condvar)>,
    event_tx: Option<EventSender>,
) {
    let _exit_guard = WorkerExitGuard {
        shared: Arc::clone(&shared),
    };
    let (lock, cvar) = &*shared;
    loop {
        let (batch, batch_gen) = {
            let mut st = match lock.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            while st.pending.is_empty() && !st.shutdown {
                st = match cvar.wait(st) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
            if st.shutdown {
                return;
            }
            let items: Vec<String> = st.pending.iter().cloned().collect();
            st.pending.clear();
            st.in_flight.extend(items.iter().cloned());
            (items, st.scheduled_gen)
        };

        let mut results = Vec::with_capacity(batch.len());
        for path in batch {
            if lock.lock().map(|st| st.shutdown).unwrap_or(true) {
                return;
            }
            let exists = Path::new(&path).exists();
            results.push((path, exists));
        }

        let emit_event = {
            let mut st = match lock.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let mut any_changed = false;
            for (path, exists) in results {
                st.in_flight.remove(&path);
                let prev = st.cache.get(&path).copied().unwrap_or(true);
                st.cache.insert(path, exists);
                if prev != exists {
                    any_changed = true;
                }
            }
            if st.pending.is_empty() && st.in_flight.is_empty() {
                st.completed_gen = st.scheduled_gen;
            } else {
                st.completed_gen = st.completed_gen.max(batch_gen);
            }
            cvar.notify_all();
            if st.shutdown {
                return;
            }
            any_changed
        };

        if emit_event {
            if let Some(ref tx) = event_tx {
                let _ = tx.send(RuntimeEvent::SpeakerPathsProbed);
            }
        }
    }
}
