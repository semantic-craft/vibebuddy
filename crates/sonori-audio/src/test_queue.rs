use crate::queue::{ContinuousPcmQueue, PlaybackGateState, QueuePlaybackState};
use crate::session_pool::ProviderSessionPool;
use sonori_contract::{GenerationId, VoiceProvider};

#[test]
fn provider_session_pool_rotates_fingerprints_on_credential_or_origin_change() {
    let mut pool = ProviderSessionPool::new();
    let origin = ProviderSessionPool::origin_for(VoiceProvider::Openai, None);
    let fp1 = pool.ensure_session(VoiceProvider::Openai, &origin, Some("sk-key-1"));
    let fp1_again = pool.ensure_session(VoiceProvider::Openai, &origin, Some("sk-key-1"));
    assert_eq!(fp1, fp1_again);
    assert!(pool.retired_fingerprints().is_empty());

    let fp2 = pool.set_credential(VoiceProvider::Openai, &origin, "sk-key-2");
    assert_ne!(fp1, fp2);
    assert_eq!(
        pool.active_fingerprint(VoiceProvider::Openai, &origin),
        Some(fp2.as_str())
    );
    assert_eq!(pool.retired_fingerprints().len(), 1);
    assert_eq!(pool.retired_fingerprints()[0].2, fp1);
}

#[test]
fn continuous_pcm_queue_enforces_188_single_stream_and_114_natural_drain_gate() {
    let mut queue = ContinuousPcmQueue::new(GenerationId(10));
    assert!(queue.append_pcm_chunk(GenerationId(10), &[100, 200, 300, 400]));
    assert!(queue.append_pcm_chunk(GenerationId(10), &[500, 600, 700, 800]));
    assert_eq!(queue.player_init_count, 1);
    assert_eq!(queue.chunks_appended_in_current_job, 2);
    assert_eq!(queue.state, QueuePlaybackState::Playing);

    assert!(!queue.append_pcm_chunk(GenerationId(9), &[999]));
    assert_eq!(queue.samples.len(), 8);

    assert!(!queue.update_gate(PlaybackGateState {
        paused: false,
        dnd_blocked: true,
    }));
    assert_eq!(
        queue.state,
        QueuePlaybackState::DndBlocked { needs_resume: true }
    );
    assert!(queue.needs_resume());

    let mut out = [0i16; 8];
    assert_eq!(queue.pull_samples(&mut out), 0);

    assert!(queue.update_gate(PlaybackGateState {
        paused: false,
        dnd_blocked: false,
    }));
    assert_eq!(queue.state, QueuePlaybackState::Playing);
    assert_eq!(queue.pull_samples(&mut out), 8);
    assert_eq!(out, [100, 200, 300, 400, 500, 600, 700, 800]);
    assert!(queue.emitted_any_frame_in_current_job);
    assert_eq!(queue.state, QueuePlaybackState::Idle);

    assert!(!queue.update_gate(PlaybackGateState {
        paused: true,
        dnd_blocked: false,
    }));
    assert!(!queue.needs_resume());
    assert_eq!(queue.state, QueuePlaybackState::Idle);
    assert!(!queue.update_gate(PlaybackGateState {
        paused: false,
        dnd_blocked: false,
    }));
    assert_eq!(queue.state, QueuePlaybackState::Idle);
}
