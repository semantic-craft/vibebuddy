pub mod appkit;
pub mod capsule;
pub mod focus;
pub mod http;
pub mod isolation;
pub mod keychain;
pub mod language;
pub mod speech;
pub mod vault;

#[cfg(test)]
mod tests_keychain;
#[cfg(test)]
mod tests_shell;

pub use appkit::{
    AppKitHostBridge, AppKitProbeResult, AvSpeechRuntimeProbe, MacosRuntimeProbe,
    NativeEventLoopBridge,
};
pub use capsule::{CapsulePanelState, HostShellMachine, ScreenRect};
pub use focus::{
    FocusPlan, FocusStep, IsolatedSessionFocusBackend, MacosSessionFocusBackend,
    SessionFocusBackend,
};
pub use http::MacosHttpClient;
pub use isolation::{
    VerificationSession, sha256_digest, sha256_hex_lower, sha256_hex_upper,
};
pub use keychain::{
    CredentialRepairTicket, CredentialSlot, InMemoryKeychainBackend, KeychainBackend,
    KeychainRecord, SecurityFrameworkKeychain, VerificationRuntime, ERR_SEC_AUTH_FAILED,
    ERR_SEC_INTERACTION_NOT_ALLOWED, ERR_SEC_ITEM_NOT_FOUND, ERR_SEC_SUCCESS,
    ERR_SEC_USER_CANCELED, GEMINI_CREDENTIAL_ID,
};
pub use language::{LanguageCheckResult, MacosLanguageRecognizer, TextLanguageCheck};
pub use speech::{
    AvSpeechEngine, MacosAudioPlayer, RecordingSystemSpeechBackend, SystemSpeechBackend,
    SystemVoiceParams, split_text_into_bounded_chunks,
};
pub use vault::CredentialVault;
