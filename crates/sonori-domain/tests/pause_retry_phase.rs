use sonori_contract::{
    BroadcastMode, CoreReducer, DomainCommand, DomainEffect, GenerationId, IngestEvent,
    PlaybackPhase, PlaybackTransition, ReportPlaybackState, SpeakerIdentity, UserIntent,
};
use sonori_domain::CoreState;

fn make_report(id: &str, ts: i64) -> IngestEvent {
    IngestEvent {
        report_id: id.to_string(),
        agent: SpeakerIdentity {
            source: "codex".to_string(),
            session_id: "project:/Users/dev/sonori".to_string(),
        },
        is_opening: false,
        body_text: format!("Report {id} completed."),
        task_context: None,
        locator: None,
        occurred_at_secs: ts,
        received_at_secs: ts,
        source_time_unknown: false,
        prepared_status: false,
    }
}

#[test]
fn pause_emits_stop_and_resume_drains_queued_reports_in_fifo_order() {
    let mut state = CoreState::default();

    let fx_start = state.apply(DomainCommand::ingest(make_report("r1", 100)), 100);
    assert_eq!(fx_start.len(), 1);
    assert!(matches!(fx_start[0], DomainEffect::SynthesizeAndSpeak { .. }));
    assert!(matches!(
        state.playback_phase(),
        PlaybackPhase::Preparing { ref report_id, .. } if report_id == "r1"
    ));

    state.apply(
        DomainCommand::Playback(PlaybackTransition::Started {
            report_id: "r1".to_string(),
            generation: GenerationId(1),
        }),
        101,
    );
    assert!(matches!(
        state.playback_phase(),
        PlaybackPhase::Speaking { ref report_id, .. } if report_id == "r1"
    ));

    let fx_pause = state.apply(DomainCommand::Intent(UserIntent::SetPaused { paused: true }), 102);
    assert_eq!(fx_pause, vec![DomainEffect::StopPlayback]);
    assert_eq!(state.report_state("r1"), Some(ReportPlaybackState::Queued));
    assert_eq!(
        state.playback_phase(),
        PlaybackPhase::Paused { pending_count: 1 }
    );

    let fx_while_paused = state.apply(DomainCommand::ingest(make_report("r2", 103)), 103);
    assert!(fx_while_paused.is_empty());
    assert_eq!(
        state.playback_phase(),
        PlaybackPhase::Paused { pending_count: 2 }
    );

    let fx_resume = state.apply(DomainCommand::Intent(UserIntent::TogglePause), 104);
    let drained_ids: Vec<&str> = fx_resume
        .iter()
        .filter_map(|e| match e {
            DomainEffect::SynthesizeAndSpeak { report_id, .. } => Some(report_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(drained_ids, vec!["r1", "r2"]);
    assert!(matches!(
        state.playback_phase(),
        PlaybackPhase::Preparing { ref report_id, .. } if report_id == "r1"
    ));
}

#[test]
fn silent_bulletin_still_emits_prepare_editorial_while_paused() {
    let mut state = CoreState::default();
    state.apply(
        DomainCommand::Intent(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::SilentBulletin,
        }),
        100,
    );
    state.apply(
        DomainCommand::Intent(UserIntent::SetPaused { paused: true }),
        101,
    );

    let fx = state.apply(DomainCommand::ingest(make_report("r-silent", 102)), 102);
    assert_eq!(fx.len(), 1);
    match &fx[0] {
        DomainEffect::PrepareEditorial(req) => {
            assert_eq!(req.report_id, "r-silent");
            assert!(!req.speak_audio);
            assert!(req.refine_bulletin);
        }
        other => panic!("expected PrepareEditorial, got {other:?}"),
    }
}

#[test]
fn failed_playback_surfaces_failed_phase_and_retry_report_requeues_and_speaks() {
    let mut state = CoreState::default();
    state.apply(DomainCommand::ingest(make_report("r-fail", 200)), 200);
    state.apply(
        DomainCommand::Playback(PlaybackTransition::Failed {
            report_id: "r-fail".to_string(),
            generation: GenerationId(1),
            reason_code: "transport".to_string(),
        }),
        201,
    );
    assert_eq!(state.report_state("r-fail"), Some(ReportPlaybackState::Failed));
    assert_eq!(
        state.playback_phase(),
        PlaybackPhase::Failed {
            report_id: "r-fail".to_string(),
            reason_code: "transport".to_string(),
        }
    );

    let fx_retry = state.apply(
        DomainCommand::Intent(UserIntent::RetryReport {
            report_id: "r-fail".to_string(),
        }),
        202,
    );
    assert_eq!(fx_retry.len(), 1);
    assert!(matches!(
        &fx_retry[0],
        DomainEffect::SynthesizeAndSpeak { report_id, .. } if report_id == "r-fail"
    ));
    assert_eq!(state.report_state("r-fail"), Some(ReportPlaybackState::Queued));
    assert!(matches!(
        state.playback_phase(),
        PlaybackPhase::Preparing { ref report_id, .. } if report_id == "r-fail"
    ));
}

#[test]
fn seen_report_ids_is_bounded_in_trim_retention() {
    let mut state = CoreState::default();
    for idx in 0..4300 {
        let id = format!("r-bound-{idx}");
        state.apply(DomainCommand::ingest(make_report(&id, 1_000 + idx)), 1_000 + idx);
        state.apply(
            DomainCommand::Playback(PlaybackTransition::Finished {
                report_id: id,
                generation: GenerationId((idx + 1) as u64),
            }),
            1_000 + idx,
        );
    }
    assert!(
        state.ephemeral.seen_report_ids.len() <= 4096,
        "seen_report_ids grew to {}",
        state.ephemeral.seen_report_ids.len()
    );
}
