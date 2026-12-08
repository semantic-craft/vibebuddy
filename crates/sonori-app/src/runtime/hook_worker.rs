use super::{AsyncResidentRuntimeConfig, EventSender, RuntimeEvent};
use crate::source_watchers::SourceCoordinatorState;
use sonori_ingest::HookEndpoint;
use sonori_macos_sys::{PollInterest, WakePipe, WakeSender};
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::net::TcpListener;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_HOOK_KNOWN_IDS: usize = 4096;

pub(super) fn bound_known_ids(
    known_ids: &mut BTreeSet<String>,
    known_order: &mut VecDeque<String>,
    new_ids: impl IntoIterator<Item = String>,
) {
    for id in new_ids {
        known_order.push_back(id);
    }
    while known_ids.len() > MAX_HOOK_KNOWN_IDS {
        if let Some(oldest) = known_order.pop_front() {
            known_ids.remove(&oldest);
        } else if let Some(first) = known_ids.pop_first() {
            let _ = first;
        } else {
            break;
        }
    }
}

pub(super) fn spawn_hook_worker(
    listener: TcpListener,
    config: &AsyncResidentRuntimeConfig,
    hook_shutdown: Arc<AtomicBool>,
    hook_event_tx: EventSender,
    hook_source_state: Arc<Mutex<SourceCoordinatorState>>,
) -> (Option<JoinHandle<()>>, Option<WakeSender>) {
    let _ = listener.set_nonblocking(true);
    let hook_wake_pipe = WakePipe::new().ok();
    let hook_waker = hook_wake_pipe.as_ref().map(WakePipe::sender);

    let mut token_paths = Vec::new();
    if let Some(explicit) = &config.hook_token_file {
        token_paths.push(explicit.clone());
    }
    if let Some(d) = &config.data_directory {
        token_paths.push(d.join("hook-token"));
        token_paths.push(d.join("Library/Application Support/VibeBuddy/hook-token"));
        token_paths.push(d.join("Library/Application Support/Sonori/hook-token"));
    } else if !config.is_isolated {
        if let Some(h) = std::env::var_os("HOME") {
            let home = PathBuf::from(h);
            token_paths.push(home.join("Library/Application Support/VibeBuddy/hook-token"));
            token_paths.push(home.join("Library/Application Support/Sonori/hook-token"));
        }
    }

    let preview_mode = config.preview_mode;
    let hook_is_isolated = config.is_isolated;
    let hook_data_dir = config.data_directory.clone();

    let handle = thread::Builder::new()
        .name("sonori-hook-worker".to_string())
        .spawn(move || {
            let home_dir = if hook_is_isolated {
                hook_data_dir
                    .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
                    .unwrap_or_else(|| PathBuf::from("/Users/test"))
            } else {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .or(hook_data_dir)
                    .unwrap_or_else(|| PathBuf::from("/Users/test"))
            };
            let mut endpoint = HookEndpoint {
                context: sonori_ingest::HookDecodeContext {
                    home_dir,
                    ..Default::default()
                },
                preview_mode,
                ..Default::default()
            };
            let mut known_ids = BTreeSet::new();
            let mut known_order = VecDeque::new();

            while !hook_shutdown.load(Ordering::SeqCst) {
                loop {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                            let now_secs = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs() as i64;
                            endpoint.tokens = token_paths
                                .iter()
                                .filter_map(|path| fs::read_to_string(path).ok())
                                .map(|raw| raw.trim().to_string())
                                .filter(|token| !token.is_empty())
                                .collect();
                            let live_prefs = hook_source_state
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .prefs
                                .clone();
                            if let Ok((_, events)) = endpoint.handle_stream(
                                &mut stream,
                                &live_prefs,
                                &mut known_ids,
                                now_secs,
                            ) {
                                if !events.is_empty() {
                                    let ids: Vec<String> =
                                        events.iter().map(|e| e.report_id.clone()).collect();
                                    bound_known_ids(&mut known_ids, &mut known_order, ids);
                                    let _ = hook_event_tx.send(RuntimeEvent::HookIngest(events));
                                } else {
                                    bound_known_ids(&mut known_ids, &mut known_order, std::iter::empty());
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => break,
                    }
                }
                if hook_shutdown.load(Ordering::SeqCst) {
                    break;
                }
                if let Some(ref wp) = hook_wake_pipe {
                    let interests = [
                        PollInterest {
                            fd: listener.as_raw_fd(),
                            read: true,
                            write: false,
                        },
                        PollInterest {
                            fd: wp.read_raw_fd(),
                            read: true,
                            write: false,
                        },
                    ];
                    match sonori_macos_sys::poll_fds(&interests, -1) {
                        Ok(results) => {
                            if results.len() > 1 && results[1].readable {
                                wp.drain();
                            }
                        }
                        Err(_) => thread::sleep(Duration::from_millis(25)),
                    }
                } else {
                    thread::sleep(Duration::from_millis(25));
                }
            }
        })
        .ok();

    (handle, hook_waker)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bound_known_ids_caps_at_max_hook_known_ids() {
        let mut known_ids = BTreeSet::new();
        let mut known_order = VecDeque::new();
        for i in 0..(MAX_HOOK_KNOWN_IDS + 50) {
            let id = format!("hook-{i}");
            known_ids.insert(id.clone());
            bound_known_ids(&mut known_ids, &mut known_order, [id]);
        }
        assert_eq!(known_ids.len(), MAX_HOOK_KNOWN_IDS);
        assert!(!known_ids.contains("hook-0"));
        assert!(known_ids.contains(&format!("hook-{}", MAX_HOOK_KNOWN_IDS + 49)));
    }
}
