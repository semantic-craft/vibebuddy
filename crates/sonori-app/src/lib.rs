pub mod bootstrap;
pub mod cli;
pub mod editorial;
pub mod lifecycle;
pub mod runtime;
pub mod session;
pub mod smoke;

#[cfg(test)]
mod tests;

pub use bootstrap::StateBootstrap;
pub use editorial::{AudioWorkerCommand, EditorialCommand, VoiceDispatchTarget};
pub use cli::{CliArgs, RuntimeHoldPolicy};
pub use lifecycle::LifecycleManager;
pub use runtime::{
    AsyncResidentRuntime, AsyncResidentRuntimeConfig, RuntimeCommand, RuntimeEvent,
};
pub use session::LiveHostSession;
pub use smoke::{SmokeReport, SmokeRunner};
