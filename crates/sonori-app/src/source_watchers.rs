use crate::grok_watcher::GrokBotWatcherHandle;
use crate::runtime::RuntimeEvent;
use sonori_contract::{canonical_platforms, SourcePreferences};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceRootsOverride {
    pub grok_bot_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceRunState {
    Disabled,
    Starting,
    Ready,
    MissingSource { detail: String },
    Disconnected { detail: String },
    Failed { detail: String },
}

pub(crate) enum SourceCoordinatorCommand {
    Reconcile,
    Shutdown,
}

enum TargetResolution {
    Unmanaged,
    Managed { dir: PathBuf, home_base: Option<PathBuf> },
    Unavailable(String),
}

pub fn is_platform_enabled_in_prefs(prefs: &SourcePreferences, platform_id: &str) -> bool {
    canonical_platforms().into_iter().find(|p| p.id == platform_id).is_some_and(|p| {
        !prefs.hook_disabled_sources.contains(&p.id) && (!p.requires_opt_in || prefs.hook_enabled_sources.contains(&p.id))
    })
}

pub fn is_platform_watcher_managed(platform_id: &str, is_isolated: bool, roots: &SourceRootsOverride) -> bool {
    platform_id == "grok-bot" && (!is_isolated || roots.grok_bot_dir.is_some())
}

fn resolve_grok_bot_target(is_isolated: bool, roots: &SourceRootsOverride) -> TargetResolution {
    if let Some(dir) = roots.grok_bot_dir.as_ref() {
        return TargetResolution::Managed { dir: dir.clone(), home_base: None };
    }
    if is_isolated {
        return TargetResolution::Unmanaged;
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return TargetResolution::Unavailable("无法定位主目录".to_string());
    };
    let dir = home.join("Library").join("Application Support").join("Grok Bot").join("sand-client-persistence");
    TargetResolution::Managed { dir, home_base: Some(home) }
}

pub(crate) fn spawn_source_watch_coordinator(
    shutdown: Arc<AtomicBool>,
    is_isolated: bool,
    roots: SourceRootsOverride,
    prefs: Arc<Mutex<SourcePreferences>>,
    epochs: Arc<Mutex<BTreeMap<String, u64>>>,
    coord_rx: mpsc::Receiver<SourceCoordinatorCommand>,
    tx: mpsc::Sender<RuntimeEvent>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new().name("sonori-source-coordinator".to_string()).spawn(move || {
        let mut active: Option<GrokBotWatcherHandle> = None;
        loop {
            reconcile_grok_watcher(&shutdown, is_isolated, &roots, &prefs, &epochs, &tx, &mut active);
            if shutdown.load(Ordering::SeqCst) { break; }
            match coord_rx.recv() {
                Ok(SourceCoordinatorCommand::Reconcile) => continue,
                _ => break,
            }
        }
        if let Some(mut handle) = active.take() { handle.stop_and_join(); }
    })
}

fn stop_active(active: &mut Option<GrokBotWatcherHandle>) {
    if let Some(mut handle) = active.take() { handle.stop_and_join(); }
}

fn reconcile_grok_watcher(shutdown: &Arc<AtomicBool>, is_isolated: bool, roots: &SourceRootsOverride, prefs: &Arc<Mutex<SourcePreferences>>, epochs: &Arc<Mutex<BTreeMap<String, u64>>>, tx: &mpsc::Sender<RuntimeEvent>, active: &mut Option<GrokBotWatcherHandle>) {
    let enabled = prefs.lock().map(|p| is_platform_enabled_in_prefs(&p, "grok-bot")).unwrap_or(false);
    let epoch = epochs.lock().map(|e| e.get("grok-bot").copied().unwrap_or(0)).unwrap_or(0);
    if shutdown.load(Ordering::SeqCst) || !enabled {
        stop_active(active);
        if !enabled && is_platform_watcher_managed("grok-bot", is_isolated, roots) {
            let _ = tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: "grok-bot".to_string(), epoch, state: SourceRunState::Disabled });
        }
        return;
    }
    match resolve_grok_bot_target(is_isolated, roots) {
        TargetResolution::Unmanaged => stop_active(active),
        TargetResolution::Unavailable(detail) => {
            stop_active(active);
            let _ = tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: "grok-bot".to_string(), epoch, state: SourceRunState::MissingSource { detail } });
        }
        TargetResolution::Managed { dir, home_base } => {
            if active.as_ref().is_some_and(|h| h.epoch == epoch) { return; }
            stop_active(active);
            let _ = tx.send(RuntimeEvent::SourceStatusUpdated { platform_id: "grok-bot".to_string(), epoch, state: SourceRunState::Starting });
            *active = Some(GrokBotWatcherHandle::start(dir, home_base, epoch, Arc::clone(shutdown), tx.clone()));
        }
    }
}
