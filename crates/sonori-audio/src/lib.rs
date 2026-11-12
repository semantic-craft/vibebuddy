//! Speech synthesis, LLM summary/rewrite pipeline, and continuous PCM playback queue.

pub mod briefing;
pub mod bulletin;
pub mod codec;
pub mod notices;
pub mod providers;
pub mod queue;
pub mod session;
pub mod session_pool;
pub mod summary;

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
pub use session::*;
pub use summary::*;
