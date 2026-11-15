//! Speech synthesis, LLM summary/rewrite pipeline, and continuous PCM playback queue.

pub mod briefing;
pub mod bulletin;
pub mod codec;
pub mod notices;
pub mod providers;
pub mod queue;
pub mod style_specs;
pub mod summary;
pub mod tiers;
pub mod triage;

#[cfg(test)]
mod test_playback;
#[cfg(test)]
mod test_providers;
#[cfg(test)]
mod test_queue;
#[cfg(test)]
mod test_summary;

pub use briefing::*;
pub use bulletin::*;
pub use codec::*;
pub use notices::*;
pub use providers::*;
pub use queue::*;
pub use style_specs::*;
pub use summary::*;
pub use tiers::*;
pub use triage::*;
