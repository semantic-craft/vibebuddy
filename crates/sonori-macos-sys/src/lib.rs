//! macOS native host bridge (`NSStatusItem`, `NSPanel`, `NLLanguageRecognizer`, `Security.framework`).
//! Populated in Slice B (window/menu host) and Slice D (language & keychain bridge).

use sonori_contract::FailureNoticeReason;

/// Language compliance verdict returned by `TextLanguageCheck`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageCheckResult {
    Accepted { detected_lang: String },
    Rejected { detected_lang: Option<String>, reason: FailureNoticeReason },
}
