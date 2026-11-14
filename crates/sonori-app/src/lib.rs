pub mod audio_worker;
pub mod audio_ws;
pub mod bootstrap;
pub mod cli;
pub mod credentials;
pub mod editorial;
pub mod lifecycle;
pub mod runtime;
pub mod session;
pub mod smoke;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_delivery;

pub use audio_worker::{
    spawn_audio_worker, AudioWorkerCommand, PlaybackCancellation, SynthesisJob,
};
pub use bootstrap::StateBootstrap;
pub use cli::{CliArgs, RuntimeHoldPolicy};
pub use editorial::{EditorialCommand, NewsBroadcastInput, VoiceDispatchTarget};
pub use lifecycle::LifecycleManager;
pub use runtime::{
    AsyncResidentRuntime, AsyncResidentRuntimeConfig, RuntimeCommand, RuntimeEvent,
};
pub use session::LiveHostSession;
pub use smoke::{SmokeReport, SmokeRunner};
