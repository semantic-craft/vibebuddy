pub mod bootstrap;

use bootstrap::StateBootstrap;
use crate::messages::{EventSender, RuntimeEvent};
use sonori_domain::DomainSettings;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const DEFAULT_PERSIST_DEBOUNCE: Duration = Duration::from_millis(250);
pub const MAX_PERSIST_DEFER: Duration = Duration::from_millis(1000);

struct PersisterSlot {
    dirty: Option<DomainSettings>,
    origin: Instant,
    #[cfg(test)]
    manual_time: Option<Duration>,
    #[cfg(test)]
    waiting_at: Option<Duration>,
    first_dirty_at: Option<Duration>,
    due_at: Option<Duration>,
    flush_through_gen: u64,
    shutdown: bool,
    worker_exited: bool,
    write_gen: u64,
    flushed_gen: u64,
    last_result: Result<(), String>,
}

impl PersisterSlot {
    fn now(&self) -> Duration {
        #[cfg(test)]
        if let Some(now) = self.manual_time {
            return now;
        }
        self.origin.elapsed()
    }
}

struct WorkerExitGuard(Arc<(Mutex<PersisterSlot>, Condvar)>);

impl Drop for WorkerExitGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.0;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.worker_exited = true;
        cvar.notify_all();
    }
}

pub struct SettingsPersister {
    state: Arc<(Mutex<PersisterSlot>, Condvar)>,
    debounce: Duration,
    max_defer: Duration,
    join_handle: Option<JoinHandle<()>>,
}

impl SettingsPersister {
    pub fn spawn(
        path: PathBuf,
        debounce: Duration,
        max_defer: Duration,
        event_tx: EventSender,
    ) -> Self {
        let state = Arc::new((
            Mutex::new(PersisterSlot {
                dirty: None,
                origin: Instant::now(),
                #[cfg(test)]
                manual_time: None,
                #[cfg(test)]
                waiting_at: None,
                first_dirty_at: None,
                due_at: None,
                flush_through_gen: 0,
                shutdown: false,
                worker_exited: false,
                write_gen: 0,
                flushed_gen: 0,
                last_result: Ok(()),
            }),
            Condvar::new(),
        ));
        let worker_state = Arc::clone(&state);
        let spawn_res = thread::Builder::new()
            .name("sonori-settings-saver".to_string())
            .spawn(move || {
                let _exit_guard = WorkerExitGuard(Arc::clone(&worker_state));
                let (lock, cvar) = &*worker_state;
                let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    while slot.dirty.is_none() {
                        if slot.shutdown {
                            return;
                        }
                        slot = cvar.wait(slot).unwrap_or_else(|e| e.into_inner());
                    }
                    while !slot.shutdown && slot.flush_through_gen <= slot.flushed_gen {
                        let now = slot.now();
                        let due = slot.due_at.unwrap_or(now);
                        if now >= due {
                            break;
                        }
                        #[cfg(test)]
                        if slot.manual_time.is_some() {
                            slot.waiting_at = Some(now);
                            cvar.notify_all();
                            slot = cvar.wait(slot).unwrap_or_else(|e| e.into_inner());
                            continue;
                        }
                        let (next, _) = cvar
                            .wait_timeout(slot, due - now)
                            .unwrap_or_else(|e| e.into_inner());
                        slot = next;
                    }
                    let Some(settings) = slot.dirty.take() else {
                        continue;
                    };
                    let target_gen = slot.write_gen;
                    slot.first_dirty_at = None;
                    slot.due_at = None;
                    drop(slot);

                    let res = StateBootstrap::save_domain_settings_atomically(&path, &settings);

                    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    guard.flushed_gen = guard.flushed_gen.max(target_gen);
                    guard.last_result = res.clone();
                    cvar.notify_all();
                    drop(guard);

                    let _ = event_tx.send(RuntimeEvent::SettingsPersisted { error: res.err() });

                    slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                }
            });
        let join_handle = match spawn_res {
            Ok(handle) => Some(handle),
            Err(err) => {
                let (lock, cvar) = &*state;
                let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                slot.worker_exited = true;
                slot.last_result = Err(format!("failed to spawn settings saver: {err}"));
                cvar.notify_all();
                None
            }
        };
        Self {
            state,
            debounce,
            max_defer,
            join_handle,
        }
    }

    pub fn schedule(&self, settings: DomainSettings) {
        let (lock, cvar) = &*self.state;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        let now = slot.now();
        let first = *slot.first_dirty_at.get_or_insert(now);
        slot.due_at = Some((now + self.debounce).min(first + self.max_defer));
        slot.dirty = Some(settings);
        slot.write_gen = slot.write_gen.saturating_add(1);
        cvar.notify_all();
    }

    pub fn flush(&self) -> Option<Result<(), String>> {
        let (lock, cvar) = &*self.state;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        if slot.write_gen == 0 {
            return None;
        }
        let target = slot.write_gen;
        if slot.flushed_gen < target {
            slot.flush_through_gen = slot.flush_through_gen.max(target);
            cvar.notify_all();
            while slot.flushed_gen < target && !slot.worker_exited {
                slot = cvar.wait(slot).unwrap_or_else(|e| e.into_inner());
            }
        }
        Some(slot.last_result.clone())
    }

    pub fn shutdown(&mut self) -> Option<Result<(), String>> {
        if let Some(handle) = self.join_handle.take() {
            {
                let (lock, cvar) = &*self.state;
                let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                slot.shutdown = true;
                slot.flush_through_gen = slot.flush_through_gen.max(slot.write_gen);
                cvar.notify_all();
            }
            let _ = handle.join();
        }
        let slot = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        (slot.write_gen > 0).then(|| slot.last_result.clone())
    }
}

impl Drop for SettingsPersister {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
#[path = "../../../../Tests/support/deadline.rs"]
mod deadline;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AsyncResidentRuntime, AsyncResidentRuntimeConfig, LiveHostSession};
    use sonori_contract::UserIntent;
    use sonori_domain::CoreState;
    use deadline::Deadline;
    use std::path::Path;
    use std::sync::mpsc;

    impl SettingsPersister {
        fn freeze(&self) {
            self.state.0.lock().unwrap().manual_time = Some(Duration::ZERO);
        }

        // Acknowledge the worker's decision, so a negative assertion cannot
        // pass just because the saving thread hasn't run yet.
        fn advance_to(&self, millis: u64, due: bool) {
            let (lock, cv) = &*self.state;
            let mut slot = lock.lock().unwrap();
            let now = Duration::from_millis(millis);
            assert!(slot.manual_time.unwrap() < now);
            slot.manual_time = Some(now);
            cv.notify_all();
            let (slot, wait) = cv.wait_timeout_while(slot, Duration::from_secs(2), |s| {
                s.waiting_at != Some(now) && s.flushed_gen < s.write_gen
            }).unwrap();
            assert!(!wait.timed_out(), "no worker decision at {millis}ms");
            assert_eq!(slot.flushed_gen == slot.write_gen, due, "at {millis}ms");
        }
    }

    struct TempDir(PathBuf);

    impl std::ops::Deref for TempDir {
        type Target = Path;
        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_dir(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    #[test]
    fn debounce_timeout_flushes_to_disk_without_another_wakeup() {
        let root = temp_dir("sonori-persist-auto-flush");
        let state_path = root.join("state.json");
        let (raw_tx, event_rx) = mpsc::channel();
        let persister = SettingsPersister::spawn(
            state_path.clone(),
            Duration::from_millis(25),
            MAX_PERSIST_DEFER,
            EventSender::from(raw_tx),
        );
        let mut settings = DomainSettings::default();
        settings.playback.custom_prefix = "auto-flush".to_string();
        persister.schedule(settings);

        let event = event_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("debounce timeout did not trigger a save");
        assert!(
            matches!(event, RuntimeEvent::SettingsPersisted { error: None }),
            "{event:?}"
        );

        let mut reloaded = CoreState::default();
        assert!(StateBootstrap::load_from_path_if_exists(&state_path, &mut reloaded).unwrap());
        assert_eq!(reloaded.settings.playback.custom_prefix, "auto-flush");
    }

    #[test]
    fn coalesces_rapid_schedules_to_final_value_on_debounce() {
        let root = temp_dir("sonori-persist-coalesce");
        let state_path = root.join("state.json");
        let (raw_tx, event_rx) = mpsc::channel();
        let mut persister = SettingsPersister::spawn(
            state_path.clone(),
            Duration::from_millis(40),
            Duration::from_millis(200),
            EventSender::from(raw_tx),
        );
        persister.freeze();

        let budget = Deadline::start(Duration::from_millis(30));
        for i in 0..30 {
            let mut settings = DomainSettings::default();
            settings.playback.custom_prefix = format!("p-{i}");
            persister.schedule(settings);
        }
        budget.finish();
        persister.advance_to(39, false);
        assert!(event_rx.try_recv().is_err());
        persister.advance_to(40, true);

        let ev = event_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("expected SettingsPersisted event after debounce");
        match ev {
            RuntimeEvent::SettingsPersisted { error } => assert_eq!(error, None),
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(event_rx.try_recv().is_err());
        assert_eq!(persister.flush(), Some(Ok(())));

        let mut reloaded = CoreState::default();
        assert!(StateBootstrap::load_from_path_if_exists(&state_path, &mut reloaded).unwrap());
        assert_eq!(reloaded.settings.playback.custom_prefix, "p-29");

        let _ = persister.shutdown();
    }

    #[test]
    fn shutdown_flushes_immediately_without_waiting_full_debounce() {
        let root = temp_dir("sonori-persist-shutdown");
        let state_path = root.join("state.json");
        let (raw_tx, _event_rx) = mpsc::channel();
        let mut persister = SettingsPersister::spawn(
            state_path.clone(),
            DEFAULT_PERSIST_DEBOUNCE,
            MAX_PERSIST_DEFER,
            EventSender::from(raw_tx),
        );
        persister.freeze();

        let mut settings = DomainSettings::default();
        settings.playback.custom_prefix = "immediate-shutdown".to_string();
        persister.schedule(settings);

        let budget = Deadline::start(Duration::from_millis(200));
        assert_eq!(persister.shutdown(), Some(Ok(())));
        budget.finish();

        let mut reloaded = CoreState::default();
        assert!(StateBootstrap::load_from_path_if_exists(&state_path, &mut reloaded).unwrap());
        assert_eq!(
            reloaded.settings.playback.custom_prefix,
            "immediate-shutdown"
        );
    }

    #[test]
    fn bounded_deferral_flushes_before_max_defer_under_continuous_schedules() {
        let root = temp_dir("sonori-persist-max-defer");
        let state_path = root.join("state.json");
        let (raw_tx, event_rx) = mpsc::channel();
        let mut persister = SettingsPersister::spawn(
            state_path.clone(),
            Duration::from_millis(60),
            Duration::from_millis(120),
            EventSender::from(raw_tx),
        );
        persister.freeze();

        let budget = Deadline::start(Duration::from_millis(350));
        for i in 0..12 {
            let mut settings = DomainSettings::default();
            settings.playback.custom_prefix = format!("stream-{i}");
            persister.schedule(settings);
            persister.advance_to((i + 1) * 10, i == 11);
        }
        let event = event_rx.recv_timeout(Duration::from_millis(350))
            .expect("expected max_defer to force a flush under continuous schedules");
        budget.finish();
        assert!(matches!(event, RuntimeEvent::SettingsPersisted { error: None }));
        assert!(event_rx.try_recv().is_err());
        let mut reloaded = CoreState::default();
        assert!(StateBootstrap::load_from_path_if_exists(&state_path, &mut reloaded).unwrap());
        assert_eq!(reloaded.settings.playback.custom_prefix, "stream-11");

        let _ = persister.shutdown();
    }

    #[test]
    fn inflight_flush_does_not_disable_subsequent_debounce() {
        let root = temp_dir("sonori-persist-inflight-flush");
        let state_path = root.join("state.json");
        let (raw_tx, event_rx) = mpsc::channel();
        let mut persister = SettingsPersister::spawn(
            state_path.clone(),
            Duration::from_millis(120),
            Duration::from_millis(500),
            EventSender::from(raw_tx),
        );
        persister.freeze();

        let mut s1 = DomainSettings::default();
        s1.playback.custom_prefix = "first".to_string();
        persister.schedule(s1);
        assert_eq!(persister.flush(), Some(Ok(())));

        let mut s2 = DomainSettings::default();
        s2.playback.custom_prefix = "second".to_string();
        persister.schedule(s2);

        let ev1 = event_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("expected SettingsPersisted for s1");
        assert!(matches!(ev1, RuntimeEvent::SettingsPersisted { error: None }));
        persister.advance_to(119, false);
        assert!(event_rx.try_recv().is_err());
        persister.advance_to(120, true);
        let ev2 = event_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("expected debounced SettingsPersisted for s2");
        assert!(matches!(ev2, RuntimeEvent::SettingsPersisted { error: None }));

        let mut reloaded = CoreState::default();
        assert!(StateBootstrap::load_from_path_if_exists(&state_path, &mut reloaded).unwrap());
        assert_eq!(reloaded.settings.playback.custom_prefix, "second");

        let _ = persister.shutdown();
    }

    #[test]
    fn async_save_error_wakes_event_fd_and_surfaces_via_drain_without_flush() {
        let root = temp_dir("sonori-persist-async-err");
        let blocked_dir = root.join("not-a-directory");
        std::fs::write(&blocked_dir, b"occupied").unwrap();
        let unsaveable_path = blocked_dir.join("state.json");

        let runtime = AsyncResidentRuntime::start(AsyncResidentRuntimeConfig {
            is_isolated: true,
            preview_mode: true,
            ..Default::default()
        });
        let mut session = LiveHostSession::new(
            CoreState::default(),
            runtime,
            Some(unsaveable_path.clone()),
        );
        session.override_persister_for_test(
            unsaveable_path,
            Duration::from_millis(15),
            Duration::from_millis(50),
        );
        let _ = session.drain_runtime_events();
        assert!(session.last_error.is_none());

        let fd = session
            .runtime
            .event_wakeup_fd()
            .expect("wakeup fd available");
        session.settings_persister.as_ref().unwrap().freeze();
        session.apply_user_intent(UserIntent::SetAutomaticSpeech { enabled: false });
        assert!(session.last_error.is_none());

        let persister = session.settings_persister.as_ref().unwrap();
        persister.advance_to(14, false);
        persister.advance_to(15, true);
        let interest = sonori_macos_sys::PollInterest { fd, read: true, write: false };
        assert!(sonori_macos_sys::poll_fds(&[interest], 2000).unwrap()[0].readable);
        assert!(session.drain_runtime_events());
        assert!(
            session.last_error.is_some(),
            "expected async SettingsPersisted error to wake fd and populate last_error"
        );

        session.shutdown();
    }
}
