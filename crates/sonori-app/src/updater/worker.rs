use super::{
    cleanup_staged_bundle, detect_bundle_environment, download_and_stage_release_in,
    parse_latest_release, prepare_relaunch_and_spawn_helper, reap_dead_pid_stages_in,
    IsolatedStubTransport, ReleaseStageSpec, SafeHttpsTransport, UpdateTransport, GITHUB_API_URL,
    MAX_JSON_BYTES,
};
use sonori_contract::{SemanticVersion, UpdatePhase, UpdateSnapshotState, SONORI_BUILD_NUMBER};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub enum UpdaterCommand {
    CheckForUpdates,
    DownloadUpdate,
    InstallUpdateAndRelaunch,
    SetAutoCheckUpdates(bool),
    DismissUpdateError,
    Shutdown,
}

pub fn spawn_updater_worker(
    is_isolated: bool,
    auto_check_initial: bool,
    shutdown: Arc<AtomicBool>,
    cmd_rx: mpsc::Receiver<UpdaterCommand>,
    event_tx: impl Into<crate::runtime::EventSender>,
) -> std::io::Result<JoinHandle<()>> {
    let event_tx: crate::runtime::EventSender = event_tx.into();
    thread::Builder::new()
        .name("sonori-updater-worker".to_string())
        .spawn(move || {
            if !is_isolated {
                reap_dead_pid_stages_in(&std::env::temp_dir());
            }
            let (channel, eligibility, bundle_path) = detect_bundle_environment(is_isolated);
            let arch = if cfg!(target_arch = "aarch64") {
                "arm64"
            } else {
                "x86_64"
            };
            let mut state = UpdateSnapshotState {
                auto_check_enabled: auto_check_initial,
                eligibility,
                channel,
                current_version: env!("CARGO_PKG_VERSION").to_string(),
                current_build: SONORI_BUILD_NUMBER.to_string(),
                current_architecture: arch.to_string(),
                bundle_path,
                phase: UpdatePhase::Idle,
                last_checked_secs: None,
            };

            let transport: Box<dyn UpdateTransport> = if is_isolated {
                Box::new(IsolatedStubTransport)
            } else {
                Box::new(SafeHttpsTransport)
            };
            let mut next_periodic = if !is_isolated
                && state.auto_check_enabled
                && state.eligibility.allows_network_check()
            {
                Some(Instant::now() + Duration::from_secs(15))
            } else {
                None
            };

            while !shutdown.load(Ordering::SeqCst) {
                if let Some(deadline) = next_periodic {
                    if Instant::now() >= deadline {
                        next_periodic = Some(Instant::now() + Duration::from_secs(12 * 3600));
                        if state.auto_check_enabled && state.eligibility.allows_network_check() {
                            run_check(transport.as_ref(), &mut state, &event_tx, &|| {
                                shutdown.load(Ordering::SeqCst)
                            });
                        }
                    }
                }

                let recv_res = match next_periodic {
                    Some(deadline) => {
                        cmd_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    }
                    None => cmd_rx
                        .recv()
                        .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
                };

                match recv_res {
                    Ok(UpdaterCommand::CheckForUpdates) => {
                        if state.eligibility.allows_network_check()
                            && !matches!(
                                state.phase,
                                UpdatePhase::Checking
                                    | UpdatePhase::Downloading { .. }
                                    | UpdatePhase::Verifying { .. }
                                    | UpdatePhase::Installing { .. }
                            )
                        {
                            run_check(transport.as_ref(), &mut state, &event_tx, &|| {
                                shutdown.load(Ordering::SeqCst)
                            });
                        }
                    }
                    Ok(UpdaterCommand::DownloadUpdate) => run_download(
                        transport.as_ref(),
                        &mut state,
                        &event_tx,
                        &|| shutdown.load(Ordering::SeqCst),
                    ),
                    Ok(UpdaterCommand::InstallUpdateAndRelaunch) => {
                        run_install(&mut state, &event_tx)
                    }
                    Ok(UpdaterCommand::SetAutoCheckUpdates(enabled)) => {
                        state.auto_check_enabled = enabled;
                        if enabled && next_periodic.is_none() && !is_isolated {
                            next_periodic = Some(Instant::now() + Duration::from_secs(15));
                        }
                    }
                    Ok(UpdaterCommand::DismissUpdateError) => {
                        if matches!(state.phase, UpdatePhase::Failed { .. }) {
                            state.phase = UpdatePhase::Idle;
                            let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(
                                Box::new(state.clone()),
                            ));
                        }
                    }
                    Ok(UpdaterCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        break
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
            if let UpdatePhase::ReadyToInstall {
                ref staged_bundle_path,
                ..
            } = state.phase
            {
                cleanup_staged_bundle(Path::new(staged_bundle_path));
            }
        })
}

fn run_check(
    transport: &dyn UpdateTransport,
    state: &mut UpdateSnapshotState,
    event_tx: &crate::runtime::EventSender,
    should_stop: &dyn Fn() -> bool,
) {
    if let UpdatePhase::ReadyToInstall {
        ref staged_bundle_path,
        ..
    } = state.phase
    {
        cleanup_staged_bundle(Path::new(staged_bundle_path));
    }
    state.phase = UpdatePhase::Checking;
    let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
        state.clone(),
    )));
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let current_ver =
        SemanticVersion::parse(&state.current_version).unwrap_or(SemanticVersion::new(0, 18, 0));

    match transport.fetch(
        GITHUB_API_URL,
        "application/vnd.github+json",
        MAX_JSON_BYTES,
        should_stop,
    ) {
        Ok((_, body)) => match parse_latest_release(&body, current_ver, now_secs) {
            Ok(phase) => {
                state.phase = phase;
                state.last_checked_secs = Some(now_secs);
            }
            Err(err) => {
                state.phase = UpdatePhase::Failed {
                    message: err,
                    retryable: true,
                    occurred_at_secs: now_secs,
                };
            }
        },
        Err(err) => {
            state.phase = UpdatePhase::Failed {
                message: err,
                retryable: true,
                occurred_at_secs: now_secs,
            };
        }
    }
    let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
        state.clone(),
    )));
}

pub fn run_download_in(
    transport: &dyn UpdateTransport,
    temp_base: &Path,
    state: &mut UpdateSnapshotState,
    event_tx: &crate::runtime::EventSender,
    should_stop: &dyn Fn() -> bool,
) {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    if !state.eligibility.is_in_app_install_eligible() {
        state.phase = UpdatePhase::Failed {
            message: format!(
                "当前安装不支持应用内自动替换（{}）。请前往 GitHub Releases 页面下载安装包，或使用 scripts/build-app.sh 本地构建。",
                state.eligibility.status_label()
            ),
            retryable: false,
            occurred_at_secs: now_secs,
        };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
            state.clone(),
        )));
        return;
    }

    if let UpdatePhase::UpdateAvailable {
        target_version,
        archive_asset,
        checksum_asset,
        release_notes,
        release_url,
        ..
    } = state.phase.clone()
    {
        state.phase = UpdatePhase::Downloading {
            target_version: target_version.clone(),
        };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
            state.clone(),
        )));

        let target_ver_for_cb = target_version.clone();
        let tx = event_tx.clone();
        let state_for_cb = Arc::new(std::sync::Mutex::new(state.clone()));
        let state_for_cb_inner = Arc::clone(&state_for_cb);
        let on_verifying = move || {
            if let Ok(mut st) = state_for_cb_inner.lock() {
                st.phase = UpdatePhase::Verifying {
                    target_version: target_ver_for_cb.clone(),
                };
                let _ = tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
                    st.clone(),
                )));
            }
        };

        let spec = ReleaseStageSpec {
            target_version: &target_version,
            archive_asset: &archive_asset,
            checksum_asset: &checksum_asset,
            release_notes: &release_notes,
            release_url: &release_url,
        };
        match download_and_stage_release_in(
            transport,
            Path::new(&state.bundle_path),
            temp_base,
            &spec,
            should_stop,
            &on_verifying,
        ) {
            Ok(phase) => state.phase = phase,
            Err(err) => {
                state.phase = UpdatePhase::Failed {
                    message: err,
                    retryable: true,
                    occurred_at_secs: now_secs,
                };
            }
        }
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
            state.clone(),
        )));
    }
}

fn run_download(
    transport: &dyn UpdateTransport,
    state: &mut UpdateSnapshotState,
    event_tx: &crate::runtime::EventSender,
    should_stop: &dyn Fn() -> bool,
) {
    run_download_in(
        transport,
        &std::env::temp_dir(),
        state,
        event_tx,
        should_stop,
    );
}

fn run_install(state: &mut UpdateSnapshotState, event_tx: &crate::runtime::EventSender) {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    if let UpdatePhase::ReadyToInstall {
        target_version,
        staged_bundle_path,
        ..
    } = state.phase.clone()
    {
        state.phase = UpdatePhase::Installing { target_version };
        let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
            state.clone(),
        )));
        match prepare_relaunch_and_spawn_helper(
            Path::new(&state.bundle_path),
            Path::new(&staged_bundle_path),
        ) {
            Ok(()) => {
                let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateRelaunchReady);
            }
            Err(err) => {
                cleanup_staged_bundle(Path::new(&staged_bundle_path));
                state.phase = UpdatePhase::Failed {
                    message: err,
                    retryable: false,
                    occurred_at_secs: now_secs,
                };
                let _ = event_tx.send(crate::runtime::RuntimeEvent::UpdateStateChanged(Box::new(
                    state.clone(),
                )));
            }
        }
    }
}
