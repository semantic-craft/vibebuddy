use super::*;
use crate::{apply_host_intent, HostIntentEnvelope, WorkbenchUiIntent};
use sonori_app::CliArgs;
use sonori_contract::{
    BroadcastMode, CoreReducer, DomainCommand, GenerationId, IngestEvent, PlaybackPhase,
    PlaybackTransition, ReportPlaybackState, ShellShortcut, SpeakerIdentity, UserIntent,
};

fn playing_host() -> HostRuntimeCore {
    let mut host = HostRuntimeCore::from_cli_args(CliArgs {
        lineup_preview: true,
        ..Default::default()
    })
    .unwrap();
    // Drive the reducer without scheduling asynchronous synthesis.
    let event = IngestEvent {
        report_id: "r1".into(),
        agent: SpeakerIdentity::platform_speaker("codex"),
        is_opening: false,
        body_text: "Report".into(),
        task_context: None,
        locator: None,
        occurred_at_secs: 100,
        received_at_secs: 100,
        source_time_unknown: false,
        prepared_status: false,
    };
    host.session
        .core
        .apply(DomainCommand::Ingest(Box::new(event)), 100);
    host.session.core.apply(
        DomainCommand::Playback(PlaybackTransition::Started {
            report_id: "r1".into(),
            generation: GenerationId(1),
        }),
        100,
    );
    host
}

fn shortcut(shortcut: ShellShortcut) -> HostIntentEnvelope {
    HostIntentEnvelope::Workbench(WorkbenchUiIntent::TriggerShortcut { shortcut })
}

#[test]
fn pause_patch_requeues_the_playing_delivery() {
    for intent in [
        HostIntentEnvelope::Contract(UserIntent::SetPaused { paused: true }),
        HostIntentEnvelope::Contract(UserIntent::TogglePause),
        shortcut(ShellShortcut::PlaybackTogglePause),
    ] {
        let mut host = playing_host();
        let before = project_workbench_patch(&host, 0);
        assert_eq!(
            before.recent_deliveries.unwrap()[0].playback_state,
            ReportPlaybackState::Playing
        );
        apply_host_intent(&mut host, intent);
        let patch = project_workbench_patch(&host, before.revision);
        assert_eq!(
            patch.now_playing.unwrap().phase,
            PlaybackPhase::Paused { pending_count: 1 }
        );
        let recent = patch.recent_deliveries.expect("pause must replace Playing");
        assert_eq!(recent[0].playback_state, ReportPlaybackState::Queued);
    }
}

#[test]
fn quiet_patch_clears_failure_with_an_empty_queue() {
    for intent in [
        HostIntentEnvelope::Contract(UserIntent::ToggleQuiet { enabled: true }),
        shortcut(ShellShortcut::PlaybackQuiet),
        HostIntentEnvelope::Contract(UserIntent::SetBroadcastMode {
            mode: BroadcastMode::SilentBulletin,
        }),
    ] {
        let mut host = playing_host();
        host.session.core.apply(
            DomainCommand::Playback(PlaybackTransition::Failed {
                report_id: "r1".into(),
                generation: GenerationId(1),
                reason_code: "timeout".into(),
            }),
            101,
        );
        let before = project_workbench_patch(&host, 0);
        assert_eq!(before.menu_bar.unwrap().pending_queue_count, 0);
        assert!(matches!(
            before.now_playing.unwrap().phase,
            PlaybackPhase::Failed { .. }
        ));
        apply_host_intent(&mut host, intent);
        let patch = project_workbench_patch(&host, before.revision);
        let now = patch
            .now_playing
            .expect("quiet must clear the active failure");
        assert_eq!(now.phase, PlaybackPhase::Idle);
        assert_eq!(now.active_report_id, None);
        let recent = patch.recent_deliveries.expect("refresh delivery history");
        assert_eq!(recent[0].playback_state, ReportPlaybackState::Failed);
    }
}
