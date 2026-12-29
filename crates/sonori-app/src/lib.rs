pub mod audio_worker;
pub mod audio_ws;
pub mod bootstrap;
pub mod cli;
pub mod credentials;
pub mod dsh_watcher;
pub mod editorial;
pub mod herdr_watcher;
pub mod lifecycle;
pub mod persistence;
pub mod runtime;
mod messages;
mod watcher;
pub mod session;
pub mod smoke;
pub mod source_watchers;
pub mod updater;
pub mod voice_locale;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_delivery;
#[cfg(test)]
mod tests_styles;

pub use audio_worker::{
    spawn_audio_worker, AudioWorkerCommand, BoundedCancelledReports, PlaybackCancellation,
    SynthesisJob,
};
pub use bootstrap::StateBootstrap;
pub use cli::{CliArgs, RuntimeHoldPolicy};
pub use editorial::{
    resolve_spoken_tts_instructions, AuditionVoicePayload, EditorialCommand, NewsBroadcastInput,
    SynthesizeAndPlayPayload, VoiceDispatchTarget,
};
pub use lifecycle::LifecycleManager;
pub use persistence::{SettingsPersister, DEFAULT_PERSIST_DEBOUNCE, MAX_PERSIST_DEFER};
pub use runtime::{
    AsyncResidentRuntime, AsyncResidentRuntimeConfig, EventSender, MobileBroadcastSignal,
    RuntimeCommand, RuntimeEvent,
};
pub use session::{DrainedEventFlags, LiveHostSession};
pub use smoke::{SmokeReport, SmokeRunner};
pub use source_watchers::{SourceRootsOverride, SourceRunState};
pub use updater::{
    spawn_updater_worker, IsolatedStubTransport, SafeHttpsTransport, UpdateTransport,
    UpdaterCommand,
};
pub use voice_locale::resolve_voice_language;
