use serde::{Deserialize, Serialize};
use sonori_contract::GenerationId;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackGateState {
    pub paused: bool,
    pub dnd_blocked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum QueuePlaybackState {
    Idle,
    Buffering,
    Playing,
    Paused { needs_resume: bool },
    DndBlocked { needs_resume: bool },
}

/// Single continuous 24kHz 16-bit mono PCM buffer bound to [`GenerationId`].
#[derive(Debug, Clone)]
pub struct ContinuousPcmQueue {
    pub current_generation: GenerationId,
    pub state: QueuePlaybackState,
    pub gate: PlaybackGateState,
    pub samples: VecDeque<i16>,
    pub chunks_appended_in_current_job: usize,
    pub emitted_any_frame_in_current_job: bool,
    pub player_init_count: usize,
}

impl Default for ContinuousPcmQueue {
    fn default() -> Self {
        Self::new(GenerationId(1))
    }
}

impl ContinuousPcmQueue {
    pub fn new(initial_generation: GenerationId) -> Self {
        Self {
            current_generation: initial_generation,
            state: QueuePlaybackState::Idle,
            gate: PlaybackGateState::default(),
            samples: VecDeque::new(),
            chunks_appended_in_current_job: 0,
            emitted_any_frame_in_current_job: false,
            player_init_count: 0,
        }
    }

    pub fn append_pcm_chunk(
        &mut self,
        generation: GenerationId,
        chunk_samples: &[i16],
    ) -> bool {
        if generation != self.current_generation || chunk_samples.is_empty() {
            return false;
        }
        if self.player_init_count == 0 {
            self.player_init_count = 1;
        }
        self.samples.extend(chunk_samples.iter().copied());
        self.chunks_appended_in_current_job += 1;
        if self.gate.dnd_blocked {
            self.state = QueuePlaybackState::DndBlocked { needs_resume: true };
        } else if self.gate.paused {
            self.state = QueuePlaybackState::Paused { needs_resume: true };
        } else {
            self.state = QueuePlaybackState::Playing;
        }
        true
    }

    pub fn pull_samples(&mut self, out: &mut [i16]) -> usize {
        if self.state != QueuePlaybackState::Playing
            || self.gate.paused
            || self.gate.dnd_blocked
            || out.is_empty()
        {
            return 0;
        }
        let count = out.len().min(self.samples.len());
        for slot in out.iter_mut().take(count) {
            *slot = self.samples.pop_front().unwrap();
        }
        if count > 0 {
            self.emitted_any_frame_in_current_job = true;
        }
        if self.samples.is_empty() {
            self.state = QueuePlaybackState::Idle;
        }
        count
    }

    pub fn advance_generation(&mut self, next_gen: GenerationId) {
        self.current_generation = next_gen;
        self.samples.clear();
        self.chunks_appended_in_current_job = 0;
        self.emitted_any_frame_in_current_job = false;
        self.state = QueuePlaybackState::Idle;
    }

    pub fn update_gate(&mut self, gate: PlaybackGateState) -> bool {
        let was_active_or_latched = match self.state {
            QueuePlaybackState::Playing => !self.samples.is_empty(),
            QueuePlaybackState::Paused { needs_resume }
            | QueuePlaybackState::DndBlocked { needs_resume } => {
                needs_resume && !self.samples.is_empty()
            }
            QueuePlaybackState::Idle | QueuePlaybackState::Buffering => false,
        };
        self.gate = gate;

        if gate.dnd_blocked {
            self.state = if was_active_or_latched {
                QueuePlaybackState::DndBlocked { needs_resume: true }
            } else {
                QueuePlaybackState::Idle
            };
            false
        } else if gate.paused {
            self.state = if was_active_or_latched {
                QueuePlaybackState::Paused { needs_resume: true }
            } else {
                QueuePlaybackState::Idle
            };
            false
        } else if was_active_or_latched && !self.samples.is_empty() {
            self.state = QueuePlaybackState::Playing;
            true
        } else {
            self.state = QueuePlaybackState::Idle;
            false
        }
    }

    pub fn needs_resume(&self) -> bool {
        matches!(
            self.state,
            QueuePlaybackState::Paused { needs_resume: true }
                | QueuePlaybackState::DndBlocked { needs_resume: true }
        )
    }
}
