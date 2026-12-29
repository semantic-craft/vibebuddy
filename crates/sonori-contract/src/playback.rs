use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GenerationId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportPlaybackState {
    Queued,
    Playing,
    Played,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transition", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlaybackTransition {
    Started {
        report_id: String,
        generation: GenerationId,
    },
    Finished {
        report_id: String,
        generation: GenerationId,
    },
    Failed {
        report_id: String,
        generation: GenerationId,
        reason_code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackPhase {
    Idle,
    Preparing {
        report_id: String,
        generation: GenerationId,
    },
    Speaking {
        report_id: String,
        generation: GenerationId,
    },
    Paused {
        pending_count: usize,
    },
    Failed {
        report_id: String,
        reason_code: String,
    },
}
