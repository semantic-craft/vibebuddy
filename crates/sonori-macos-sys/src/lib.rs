pub mod appkit;
pub mod audio_player;
pub mod capsule;
pub mod focus;
pub mod fsevents;
pub mod http;
pub mod isolation;
pub mod keychain;
pub mod language;
pub mod poll;
pub mod speech;
pub mod vault;
pub mod ws;

#[cfg(test)]
mod tests_keychain;
#[cfg(test)]
mod tests_shell;

pub use appkit::{
    local_utc_offset_secs, AppKitHostBridge, AppKitProbeResult, AvSpeechRuntimeProbe,
    MacosRuntimeProbe, NativeEventLoopBridge,
};
pub use capsule::{CapsulePanelState, HostShellMachine, ScreenRect};
pub use focus::{
    FocusPlan, FocusStep, IsolatedSessionFocusBackend, MacosSessionFocusBackend,
    SessionFocusBackend,
};
pub use fsevents::{
    open_child_regular_file_nofollow, open_regular_file_nofollow,
    open_relpath_regular_file_nofollow, MacosFsEventWatcher,
};
pub use http::MacosHttpClient;
pub use isolation::{sha256_digest, sha256_hex_lower, sha256_hex_upper, VerificationSession};
pub use keychain::{
    InMemoryKeychainBackend, KeychainBackend, KeychainItemLocator, KeychainPartition,
    KeychainRecord, KeychainStoragePolicy, SecurityFrameworkKeychain, VerificationRuntime,
    BUNDLE_ACCOUNT, BUNDLE_LABEL, BUNDLE_SERVICE, ERR_SEC_AUTH_FAILED, ERR_SEC_DECODE,
    ERR_SEC_DUPLICATE_ITEM, ERR_SEC_INTERACTION_NOT_ALLOWED, ERR_SEC_ITEM_NOT_FOUND,
    ERR_SEC_MISSING_ENTITLEMENT, ERR_SEC_SUCCESS, ERR_SEC_USER_CANCELED, GEMINI_CREDENTIAL_ID,
};
pub use language::{LanguageCheckResult, MacosLanguageRecognizer, TextLanguageCheck};
pub use poll::{poll_fds, PollInterest, PollResult, WakePipe, WakeSender};
pub use audio_player::MacosAudioPlayer;
pub use speech::{
    split_text_into_bounded_chunks, AvSpeechEngine, PlaybackOutcome, SystemSpeechStarted,
    SystemVoiceParams,
};
pub use vault::{BundleRefreshResult, CredentialVault};
pub use ws::{MacosWebSocket, WsError, WsHandshake, WsMessage};
