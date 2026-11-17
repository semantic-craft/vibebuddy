use super::*;
use sonori_macos_sys::{poll_fds, PollInterest};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

fn read_surface_patch(
    runtime: *mut sonori_host_api::SonoriRuntime,
    since_revision: u64,
) -> (String, WorkbenchSurfacePatch) {
    let raw_ptr = unsafe { sonori_runtime_poll_surface_patch_json(runtime, since_revision) };
    assert!(!raw_ptr.is_null(), "surface patch pointer must not be null");
    let json_str = unsafe { CStr::from_ptr(raw_ptr) }
        .to_str()
        .expect("valid UTF-8 surface patch JSON")
        .to_owned();
    unsafe { sonori_string_free(raw_ptr) };
    let patch: WorkbenchSurfacePatch =
        serde_json::from_str(&json_str).expect("valid WorkbenchSurfacePatch schema");
    (json_str, patch)
}

struct PatchTempDir(PathBuf);

impl PatchTempDir {
    fn new(prefix: &str) -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(1);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for PatchTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn surface_patch_omits_untouched_surfaces_on_toggle_quiet_and_reconciles_hidden_lineup_on_open() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    for idx in 0..50 {
        let speaker = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: format!("project:/Users/dev/patch-proj-{idx}"),
        };
        assert_eq!(
            dispatch_json(
                rt,
                json!({
                    "intent": "setSpeakerRate",
                    "speaker": speaker,
                    "rateMilli": 1000 + (idx % 5) * 50
                })
            ),
            SONORI_STATUS_OK
        );
    }

    let full_before = read_snapshot(rt);
    assert!(full_before
        .settings
        .about
        .license_text
        .as_deref()
        .is_some_and(|t| t.contains("MIT")));
    let mut since_rev = full_before.revision;

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "toggleQuiet", "enabled": true })),
        SONORI_STATUS_OK
    );
    let (quiet_json, quiet_patch) = read_surface_patch(rt, since_rev);
    assert!(
        quiet_json.len() < 1500,
        "expected toggleQuiet patch < 1500 bytes with 50 speakers, got {} bytes",
        quiet_json.len()
    );
    assert!(quiet_patch.revision > since_rev);
    assert!(quiet_patch.menu_bar.is_some());
    assert!(quiet_patch
        .menu_bar
        .as_ref()
        .unwrap()
        .persona_chips
        .is_none());
    assert_eq!(
        quiet_patch.menu_bar.as_ref().unwrap().bell_state,
        SuzuBellState::DoNotDisturb
    );
    assert!(quiet_patch.lineup_wall.is_none());
    assert!(quiet_patch.settings.is_none());
    assert!(quiet_patch.voice_drawer.is_none());
    assert!(quiet_patch.onboarding.is_none());
    assert!(quiet_patch.shell.is_none());
    since_rev = quiet_patch.revision;

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "setAutomaticSpeech", "enabled": false })),
        SONORI_STATUS_OK
    );
    let (_, settings_patch) = read_surface_patch(rt, since_rev);
    assert!(settings_patch.settings.is_some());
    assert!(
        settings_patch
            .settings
            .as_ref()
            .unwrap()
            .about
            .license_text
            .is_none(),
        "incremental settings patch must omit static license_text"
    );
    assert!(settings_patch.lineup_wall.is_none());
    assert!(settings_patch.menu_bar.is_none());
    since_rev = settings_patch.revision;

    let mutated = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/dev/patch-proj-17".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setSpeakerVoice",
                "speaker": mutated,
                "voiceId": "openai:marin"
            })
        ),
        SONORI_STATUS_OK
    );
    let (_, hidden_mut_patch) = read_surface_patch(rt, since_rev);
    assert!(
        hidden_mut_patch.lineup_wall.is_none(),
        "hidden lineup window must not project lineupWall"
    );
    assert!(hidden_mut_patch.voice_drawer.is_none());
    assert!(hidden_mut_patch.settings.is_none());
    since_rev = hidden_mut_patch.revision;

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "openWindow", "window": "lineup" })),
        SONORI_STATUS_OK
    );
    let (_, open_patch) = read_surface_patch(rt, since_rev);
    let shell = open_patch.shell.expect("opening lineup must emit shell patch");
    assert!(shell.visible_windows.contains(&ShellWindowId::Lineup));
    let wall = open_patch
        .lineup_wall
        .expect("opening lineup must reconcile hidden speaker mutations immediately");
    let card17 = wall
        .speakers
        .iter()
        .find(|c| c.identity == mutated)
        .expect("mutated speaker present in opened lineup");
    assert!(card17.voice_chip_label.contains("openai:marin"));

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn path_prober_updates_lifecycle_asynchronously_via_wakeup_fd_with_zero_projection_syscalls() {
    let temp = PatchTempDir::new("sonori-async-path-prober");
    let alive_dir = temp.0.join("alive");
    let doomed_dir = temp.0.join("doomed");
    std::fs::create_dir_all(&alive_dir).unwrap();
    std::fs::create_dir_all(&doomed_dir).unwrap();

    let cfg = CString::new(json!({ "uiSmokeTest": true, "openLineup": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let alive_spk = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: format!("project:{}", alive_dir.display()),
    };
    let doomed_spk = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: format!("project:{}", doomed_dir.display()),
    };
    for spk in [&alive_spk, &doomed_spk] {
        assert_eq!(
            dispatch_json(
                rt,
                json!({ "intent": "setSpeakerVoice", "speaker": spk, "voiceId": "openai:marin" })
            ),
            SONORI_STATUS_OK
        );
    }

    unsafe { &*rt }.inner.lock().unwrap().is_isolated = false;
    let initial = read_snapshot(rt);
    assert_eq!(initial.lineup_wall.inactive_speaker_count, 0);

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "closeWindow", "window": "lineup" })),
        SONORI_STATUS_OK
    );
    let (_, closed_patch) = read_surface_patch(rt, initial.revision);
    let mut since_rev = closed_patch.revision;

    std::fs::remove_dir_all(&doomed_dir).unwrap();

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "openWindow", "window": "lineup" })),
        SONORI_STATUS_OK
    );
    let (_, reopen_patch) = read_surface_patch(rt, since_rev);
    since_rev = reopen_patch.revision;

    if reopen_patch
        .lineup_wall
        .as_ref()
        .is_none_or(|w| w.inactive_speaker_count == 0)
    {
        let wakeup_fd = unsafe { sonori_runtime_wakeup_fd(rt) };
        assert!(wakeup_fd >= 0);
        let interests = [PollInterest {
            fd: wakeup_fd,
            read: true,
            write: false,
        }];
        let polled = poll_fds(&interests, 1000).expect("poll wakeup_fd");
        assert!(
            polled.first().is_some_and(|r| r.readable),
            "expected wakeup_fd readable from background PathProber"
        );
        let (_, async_patch) = read_surface_patch(rt, since_rev);
        let wall = async_patch
            .lineup_wall
            .expect("SpeakerPathsProbed must mark lineupWall dirty");
        assert!(wall.inactive_speaker_count >= 1);
        assert!(async_patch.settings.is_none());
        assert!(async_patch.menu_bar.is_none());
    }

    let after = read_snapshot(rt);
    assert_eq!(after.lineup_wall.inactive_speaker_count, 1);

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn surface_patch_is_idempotent_for_same_since_revision_and_handles_opening_turn() {
    let cfg =
        CString::new(json!({ "uiSmokeTest": true, "lineupPreview": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let initial = read_snapshot(rt);
    assert!(initial.voice_drawer.is_open);
    let since_open = initial.revision;

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "closeVoiceDrawer" })),
        SONORI_STATUS_OK
    );
    let (_, close_patch_1) = read_surface_patch(rt, since_open);
    let (_, close_patch_2) = read_surface_patch(rt, since_open);
    assert_eq!(close_patch_1, close_patch_2);
    assert_eq!(
        close_patch_1.voice_drawer.as_ref().map(|d| d.is_open),
        Some(false)
    );
    let (_, settled_after_close) = read_surface_patch(rt, close_patch_1.revision);
    assert!(settled_after_close.voice_drawer.is_none());

    let before_opening = close_patch_1.revision;
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "ingestReport",
                "event": {
                    "reportId": "rep-opening-patch",
                    "agent": { "source": "codex", "sessionId": "project:/Users/dev/sonori" },
                    "isOpening": true,
                    "bodyText": "开始执行",
                    "occurredAtSecs": 1_700_000_500,
                    "receivedAtSecs": 1_700_000_500,
                    "sourceTimeUnknown": false
                }
            })
        ),
        SONORI_STATUS_OK
    );
    let (_, opening_patch) = read_surface_patch(rt, before_opening);
    assert!(opening_patch.menu_bar.is_none());
    assert!(opening_patch.now_playing.is_none());
    assert!(opening_patch.recent_deliveries.is_none());
    assert!(opening_patch.lineup_wall.is_none());
    assert!(opening_patch.bulletin.is_none());

    let (_, zero_baseline) = read_surface_patch(rt, 0);
    let (_, clamped_baseline) = read_surface_patch(rt, opening_patch.revision + 1_000);
    assert_eq!(zero_baseline, clamped_baseline);
    assert!(clamped_baseline
        .settings
        .as_ref()
        .and_then(|s| s.about.license_text.as_deref())
        .is_some_and(|t| t.contains("MIT")));
    assert!(clamped_baseline
        .menu_bar
        .as_ref()
        .and_then(|m| m.persona_chips.as_ref())
        .is_some_and(|chips| !chips.is_empty()));
    assert!(clamped_baseline.shell.is_some());
    assert!(clamped_baseline.voice_drawer.is_some());

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn summary_form_and_platform_policy_voice_intents_update_open_drawer_and_settings() {
    let cfg = CString::new(
        json!({
            "uiSmokeTest": true,
            "lineupPreview": true,
            "openSettings": true
        })
        .to_string(),
    )
    .unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let initial = read_snapshot(rt);
    assert!(initial.voice_drawer.is_open);
    let mut since_rev = initial.revision;

    assert_eq!(
        dispatch_json(rt, json!({ "intent": "selectSummaryForm", "form": "detailed" })),
        SONORI_STATUS_OK
    );
    let (_, form_patch) = read_surface_patch(rt, since_rev);
    assert_eq!(
        form_patch.settings.as_ref().map(|s| s.voices.summary_form),
        Some(sonori_contract::SummaryForm::Detailed)
    );
    assert_eq!(
        form_patch.voice_drawer.as_ref().map(|d| d.reading_shape),
        Some(sonori_contract::SummaryForm::Detailed)
    );
    since_rev = form_patch.revision;

    let dsh_proj = SpeakerIdentity {
        source: "deepseek-harness".to_string(),
        session_id: "project:/Users/dev/dsh-app".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setSpeakerVoice",
                "speaker": dsh_proj,
                "voiceId": "deepseek:tide"
            })
        ),
        SONORI_STATUS_OK
    );
    let (_, dsh_patch) = read_surface_patch(rt, since_rev);
    let dsh_row = dsh_patch
        .settings
        .as_ref()
        .expect("deepseek-harness SpeakerPolicy::Platform voice change must dirty settings")
        .platforms
        .items
        .iter()
        .find(|p| p.id == "deepseek-harness")
        .expect("deepseek-harness platform row");
    assert_eq!(dsh_row.default_voice_id, "deepseek:tide");

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn isolated_runtime_does_not_spawn_path_prober_or_signal_wakeup_fd() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let _ = read_snapshot(rt);
    let wakeup_fd = unsafe { sonori_runtime_wakeup_fd(rt) };
    assert!(wakeup_fd >= 0);

    let missing = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/Users/nonexistent_sonori_isolated_prober_gate".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setSpeakerRate",
                "speaker": missing,
                "rateMilli": 1100
            })
        ),
        SONORI_STATUS_OK
    );

    let interests = [PollInterest {
        fd: wakeup_fd,
        read: true,
        write: false,
    }];
    let polled = poll_fds(&interests, 150).expect("poll isolated wakeup_fd");
    assert!(
        polled.iter().all(|r| !r.readable),
        "isolated runtime must not spawn PathProber or signal wakeup_fd"
    );

    unsafe { sonori_runtime_destroy(rt) };
}
