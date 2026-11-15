use super::*;
use sonori_host_api::LineupLifecycleFilter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

struct LineupTempDir(PathBuf);

impl LineupTempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(1);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for LineupTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn antigravity_lineup_synthesizes_platform_default_first_and_rolls_up_raw_sessions() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "selectLineupPlatform", "platformId": "antigravity" })
        ),
        SONORI_STATUS_OK
    );
    let disabled_snap = read_snapshot(rt);
    let ag_row = disabled_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "antigravity")
        .expect("antigravity platform row");
    assert!(!ag_row.enabled);
    assert_eq!(ag_row.speaker_count, 0);
    assert_eq!(disabled_snap.lineup_wall.speakers.len(), 1);
    assert_eq!(
        disabled_snap.lineup_wall.speakers[0].identity,
        SpeakerIdentity::platform_speaker("antigravity")
    );
    assert_eq!(disabled_snap.lineup_wall.speakers[0].display_name, "平台 · antigravity");
    assert_eq!(disabled_snap.lineup_wall.speakers[0].scope_badge, "平台默认");

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setPlatformEnabled", "platform_id": "antigravity", "enabled": true })
        ),
        SONORI_STATUS_OK
    );
    let digit_project = SpeakerIdentity {
        source: "antigravity".to_string(),
        session_id: "project:/000-first".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setSpeakerVoice",
                "speaker": digit_project,
                "voice_id": "openai:marin"
            })
        ),
        SONORI_STATUS_OK
    );

    let with_proj = read_snapshot(rt);
    let ag_row = with_proj
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "antigravity")
        .expect("antigravity platform row");
    assert_eq!(ag_row.speaker_count, 2);
    assert_eq!(with_proj.lineup_wall.speakers.len(), 2);
    assert_eq!(with_proj.lineup_wall.speakers[0].display_name, "平台 · antigravity");
    assert_eq!(with_proj.lineup_wall.speakers[0].scope_badge, "平台默认");
    assert_eq!(with_proj.lineup_wall.speakers[1].identity, digit_project);
    assert_eq!(with_proj.lineup_wall.speakers[1].display_name, "项目 · 000-first");
    assert_eq!(with_proj.lineup_wall.speakers[1].scope_badge, "项目");

    let raw_uuid_ev = IngestEvent {
        report_id: "ag-raw-uuid-1".to_string(),
        agent: SpeakerIdentity {
            source: "antigravity".to_string(),
            session_id: "01234567-89ab-cdef-0123-456789abcdef".to_string(),
        },
        is_opening: false,
        body_text: "Antigravity 会话摘要已归并到平台默认。".to_string(),
        task_context: None,
        locator: None,
        occurred_at_secs: 1_700_000_600,
        received_at_secs: 1_700_000_600,
        source_time_unknown: false,
        prepared_status: false,
    };
    assert_eq!(
        dispatch_json(rt, json!({ "intent": "ingestReport", "event": raw_uuid_ev })),
        SONORI_STATUS_OK
    );

    let after_raw = read_snapshot(rt);
    assert_eq!(after_raw.lineup_wall.speakers.len(), 2);
    assert!(
        !after_raw
            .lineup_wall
            .speakers
            .iter()
            .any(|s| s.scope_badge == "会话" || s.identity.session_id.starts_with("01234567")),
        "raw session entries must not appear in lineup wall"
    );
    assert_eq!(after_raw.lineup_wall.speakers[0].display_name, "平台 · antigravity");
    assert_eq!(after_raw.lineup_wall.speakers[0].scope_badge, "平台默认");
    assert!(
        after_raw.lineup_wall.speakers[0]
            .last_report_excerpt
            .as_deref()
            .is_some_and(|e| e.contains("Antigravity 会话摘要已归并到平台默认")),
        "expected raw session report excerpt to roll up onto platform card, got {:?}",
        after_raw.lineup_wall.speakers[0].last_report_excerpt
    );

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn colliding_project_basenames_disambiguate_minimal_parent_components() {
    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setPlatformEnabled", "platform_id": "antigravity", "enabled": true })
        ),
        SONORI_STATUS_OK
    );

    let east_1 = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/tmp/wt/run1/east".to_string(),
    };
    let east_2 = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/tmp/wt/run2/east".to_string(),
    };
    let unique = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: "project:/tmp/wt/unique-repo".to_string(),
    };
    let ag_east = SpeakerIdentity {
        source: "antigravity".to_string(),
        session_id: "project:/tmp/other/east".to_string(),
    };

    for speaker in [&east_1, &east_2, &unique, &ag_east] {
        assert_eq!(
            dispatch_json(
                rt,
                json!({
                    "intent": "setSpeakerVoice",
                    "speaker": speaker,
                    "voice_id": "openai:marin"
                })
            ),
            SONORI_STATUS_OK
        );
    }

    let snap = read_snapshot(rt);
    let name_of = |id: &SpeakerIdentity| {
        snap.lineup_wall
            .speakers
            .iter()
            .find(|s| &s.identity == id)
            .map(|s| s.display_name.as_str())
    };
    assert_eq!(name_of(&east_1), Some("项目 · run1/east"));
    assert_eq!(name_of(&east_2), Some("项目 · run2/east"));
    assert_eq!(name_of(&unique), Some("项目 · unique-repo"));
    assert_eq!(name_of(&ag_east), Some("项目 · east"));

    let ordered: Vec<&str> = snap
        .lineup_wall
        .speakers
        .iter()
        .map(|s| s.display_name.as_str())
        .collect();
    assert_eq!(
        ordered,
        [
            "平台 · codex",
            "项目 · run1/east",
            "项目 · run2/east",
            "项目 · unique-repo",
            "平台 · antigravity",
            "项目 · east",
        ]
    );

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setLineupSearchQuery", "query": "run1" })
        ),
        SONORI_STATUS_OK
    );
    let searched = read_snapshot(rt);
    assert_eq!(searched.lineup_wall.speakers.len(), 1);
    assert_eq!(searched.lineup_wall.speakers[0].identity, east_1);

    unsafe { sonori_runtime_destroy(rt) };
}

#[test]
fn disabled_platforms_hidden_in_all_and_live_missing_worktrees_filter_as_inactive() {
    let temp = LineupTempDir::new("sonori-lineup-lifecycle");
    let dir_alive = temp.path().join("alive-repo");
    let dir_gone = temp.path().join("gone-repo");
    std::fs::create_dir_all(&dir_alive).unwrap();
    std::fs::create_dir_all(&dir_gone).unwrap();
    std::fs::remove_dir_all(&dir_gone).unwrap();

    let cfg = CString::new(json!({ "uiSmokeTest": true }).to_string()).unwrap();
    let rt = unsafe { sonori_runtime_create_with_cli_json(cfg.as_ptr()) };
    assert!(!rt.is_null());

    let ag_hidden = SpeakerIdentity {
        source: "antigravity".to_string(),
        session_id: "project:/tmp/ag-hidden".to_string(),
    };
    assert_eq!(
        dispatch_json(
            rt,
            json!({
                "intent": "setSpeakerVoice",
                "speaker": ag_hidden,
                "voice_id": "openai:marin"
            })
        ),
        SONORI_STATUS_OK
    );

    let alive_id = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: format!("project:{}", dir_alive.display()),
    };
    let gone_id = SpeakerIdentity {
        source: "codex".to_string(),
        session_id: format!("project:{}", dir_gone.display()),
    };
    for speaker in [&alive_id, &gone_id] {
        assert_eq!(
            dispatch_json(
                rt,
                json!({
                    "intent": "setSpeakerVoice",
                    "speaker": speaker,
                    "voice_id": "openai:marin"
                })
            ),
            SONORI_STATUS_OK
        );
    }

    let isolated_snap = read_snapshot(rt);
    assert!(
        !isolated_snap
            .lineup_wall
            .speakers
            .iter()
            .any(|s| s.identity.source == "antigravity"),
        "disabled platform speakers must be hidden in 全部"
    );
    let ag_row = isolated_snap
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "antigravity")
        .unwrap();
    assert_eq!(ag_row.speaker_count, 0);
    assert_eq!(isolated_snap.lineup_wall.active_speaker_count, 3);
    assert_eq!(isolated_snap.lineup_wall.inactive_speaker_count, 0);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "selectLineupPlatform", "platformId": "antigravity" })
        ),
        SONORI_STATUS_OK
    );
    let disabled_plat_snap = read_snapshot(rt);
    assert_eq!(disabled_plat_snap.lineup_wall.speakers.len(), 2);
    assert_eq!(
        disabled_plat_snap.lineup_wall.speakers[0].display_name,
        "平台 · antigravity"
    );
    assert_eq!(
        disabled_plat_snap.lineup_wall.speakers[0].scope_badge,
        "平台默认"
    );
    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "selectLineupPlatform", "platformId": null })
        ),
        SONORI_STATUS_OK
    );

    unsafe { &*rt }.inner.lock().unwrap().is_isolated = false;

    let live_active = read_snapshot(rt);
    assert_eq!(live_active.lineup_wall.lifecycle_filter, LineupLifecycleFilter::Active);
    assert_eq!(live_active.lineup_wall.active_speaker_count, 2);
    assert_eq!(live_active.lineup_wall.inactive_speaker_count, 1);
    let codex_row = live_active
        .lineup_wall
        .platforms
        .iter()
        .find(|p| p.id == "codex")
        .unwrap();
    assert_eq!(codex_row.speaker_count, 2);
    assert_eq!(live_active.lineup_wall.speakers.len(), 2);
    assert_eq!(
        live_active.lineup_wall.speakers[0].identity,
        SpeakerIdentity::platform_speaker("codex")
    );
    assert_eq!(live_active.lineup_wall.speakers[1].identity, alive_id);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setSpeakerMuted", "speaker": gone_id, "muted": true })
        ),
        SONORI_STATUS_OK
    );
    let active_after_mute = read_snapshot(rt);
    assert_eq!(active_after_mute.lineup_wall.muted_speaker_count, 0);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setLineupLifecycleFilter", "filter": "inactive" })
        ),
        SONORI_STATUS_OK
    );
    let live_inactive = read_snapshot(rt);
    assert_eq!(
        live_inactive.lineup_wall.lifecycle_filter,
        LineupLifecycleFilter::Inactive
    );
    assert_eq!(live_inactive.lineup_wall.active_speaker_count, 2);
    assert_eq!(live_inactive.lineup_wall.inactive_speaker_count, 1);
    assert_eq!(live_inactive.lineup_wall.muted_speaker_count, 1);
    assert_eq!(live_inactive.lineup_wall.speakers.len(), 1);
    assert_eq!(live_inactive.lineup_wall.speakers[0].identity, gone_id);

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "pinSpeaker", "speaker": gone_id, "pinned": true })
        ),
        SONORI_STATUS_OK
    );
    let pinned_inactive = read_snapshot(rt);
    assert_eq!(pinned_inactive.lineup_wall.active_speaker_count, 3);
    assert_eq!(pinned_inactive.lineup_wall.inactive_speaker_count, 0);
    assert!(pinned_inactive.lineup_wall.speakers.is_empty());

    assert_eq!(
        dispatch_json(
            rt,
            json!({ "intent": "setLineupLifecycleFilter", "filter": "active" })
        ),
        SONORI_STATUS_OK
    );
    let pinned_active = read_snapshot(rt);
    assert_eq!(pinned_active.lineup_wall.speakers.len(), 3);
    assert_eq!(
        pinned_active.lineup_wall.speakers[0].identity,
        SpeakerIdentity::platform_speaker("codex")
    );
    assert_eq!(pinned_active.lineup_wall.speakers[1].identity, gone_id);
    assert_eq!(pinned_active.lineup_wall.speakers[2].identity, alive_id);

    unsafe { sonori_runtime_destroy(rt) };
}
