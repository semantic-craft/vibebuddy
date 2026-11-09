#[cfg(target_os = "macos")]
use crate::appkit::*;
use sonori_contract::{FailureNoticeReason, TextLanguageEvaluation};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageCheckResult {
    Accepted {
        detected_lang: String,
    },
    Rejected {
        detected_lang: Option<String>,
        reason: FailureNoticeReason,
    },
}

pub struct MacosLanguageRecognizer;

impl MacosLanguageRecognizer {
    pub fn dominant_language(text: &str) -> Option<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendPtrArg = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_char,
            ) -> *const std::ffi::c_void;
            type MsgSendObjArg = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendNoArgCstr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_char;

            let sanitized = if trimmed.contains('\0') {
                std::borrow::Cow::Owned(trimmed.replace('\0', " "))
            } else {
                std::borrow::Cow::Borrowed(trimmed)
            };
            let Ok(c_text) = std::ffi::CString::new(sanitized.as_ref()) else {
                return None;
            };

            let pool = objc_autoreleasePoolPush();
            let ns_string_cls = objc_getClass(b"NSString\0".as_ptr().cast());
            let sel_str_utf8 = sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast());
            let nl_cls = objc_getClass(b"NLLanguageRecognizer\0".as_ptr().cast());
            let sel_dom = sel_registerName(b"dominantLanguageForString:\0".as_ptr().cast());
            let sel_utf8 = sel_registerName(b"UTF8String\0".as_ptr().cast());

            if ns_string_cls.is_null() || nl_cls.is_null() {
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let msg_send_ptr: MsgSendPtrArg =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_send_obj: MsgSendObjArg =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_send_cstr: MsgSendNoArgCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let ns_str = msg_send_ptr(ns_string_cls, sel_str_utf8, c_text.as_ptr());
            if ns_str.is_null() {
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let lang_obj = msg_send_obj(nl_cls, sel_dom, ns_str);
            if lang_obj.is_null() {
                objc_autoreleasePoolPop(pool);
                return None;
            }

            let utf8_ptr = msg_send_cstr(lang_obj, sel_utf8);
            let result = if utf8_ptr.is_null() {
                None
            } else {
                let raw = std::ffi::CStr::from_ptr(utf8_ptr)
                    .to_string_lossy()
                    .into_owned();
                if raw.is_empty() || raw.eq_ignore_ascii_case("und") {
                    None
                } else {
                    Some(raw)
                }
            };
            objc_autoreleasePoolPop(pool);
            result
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }
}

pub struct TextLanguageCheck;

impl TextLanguageCheck {
    pub fn normalize_primary_subtag(tag: &str) -> Option<String> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return None;
        }
        let primary = trimmed.split(['-', '_']).next().unwrap_or("");
        if primary.is_empty() || !primary.chars().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        Some(primary.to_ascii_lowercase())
    }

    pub fn matches_dominant_subtag(dominant: &str, target_primary: &str) -> bool {
        let dom_lower = dominant.trim().to_ascii_lowercase();
        if dom_lower.is_empty() {
            return false;
        }
        let dom_primary =
            Self::normalize_primary_subtag(&dom_lower).unwrap_or_else(|| dom_lower.clone());
        match target_primary {
            "ja" => dom_primary == "ja",
            "en" => dom_primary == "en",
            "ko" => dom_primary == "ko",
            "zh" => {
                matches!(dom_lower.as_str(), "zh" | "zh-hans" | "zh-hant" | "yue")
                    || matches!(dom_primary.as_str(), "zh" | "yue")
            }
            other => dom_primary == other,
        }
    }

    pub fn contains_hiragana(text: &str) -> bool {
        text.chars().any(|c| ('\u{3040}'..='\u{309F}').contains(&c))
    }

    pub fn strip_proper_nouns_and_versions(text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;

        let is_word_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let is_token_cont =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '+' | '-');

        while i < chars.len() {
            let prev_is_word = i > 0 && is_word_char(chars[i - 1]);
            let ch = chars[i];
            let starts_stripped_token = !prev_is_word
                && (ch.is_ascii_uppercase()
                    || ch.is_ascii_digit()
                    || (matches!(ch, 'v' | 'V')
                        && i + 1 < chars.len()
                        && chars[i + 1].is_ascii_digit()));

            if starts_stripped_token {
                let mut end = i + 1;
                while end < chars.len() && is_token_cont(chars[end]) {
                    end += 1;
                }
                out.push(' ');
                i = end;
            } else {
                out.push(ch);
                i += 1;
            }
        }

        let mut collapsed = String::with_capacity(out.len());
        let mut last_was_space = false;
        for c in out.chars() {
            if c.is_whitespace() {
                if !last_was_space {
                    collapsed.push(' ');
                    last_was_space = true;
                }
            } else {
                collapsed.push(c);
                last_was_space = false;
            }
        }
        collapsed.trim().to_string()
    }

    pub fn evaluate(text: &str, target: &str) -> TextLanguageEvaluation {
        Self::evaluate_with(text, target, MacosLanguageRecognizer::dominant_language)
    }

    pub fn evaluate_with<F>(text: &str, target: &str, recognizer: F) -> TextLanguageEvaluation
    where
        F: Fn(&str) -> Option<String>,
    {
        let Some(target_primary) = Self::normalize_primary_subtag(target) else {
            return TextLanguageEvaluation {
                accepted: true,
                target_language: String::new(),
                initial_language: None,
                retry_language: None,
            };
        };

        let trimmed = text.trim();
        if trimmed.is_empty() {
            return TextLanguageEvaluation {
                accepted: false,
                target_language: target_primary,
                initial_language: None,
                retry_language: None,
            };
        }

        let initial = recognizer(trimmed);
        if initial
            .as_deref()
            .is_some_and(|dom| Self::matches_dominant_subtag(dom, &target_primary))
        {
            return TextLanguageEvaluation {
                accepted: true,
                target_language: target_primary,
                initial_language: initial,
                retry_language: None,
            };
        }

        if target_primary == "ja" && Self::contains_hiragana(trimmed) {
            let stripped = Self::strip_proper_nouns_and_versions(trimmed);
            if !stripped.is_empty() && stripped != trimmed {
                let retry = recognizer(&stripped);
                let accepted = retry
                    .as_deref()
                    .is_some_and(|dom| Self::matches_dominant_subtag(dom, &target_primary));
                return TextLanguageEvaluation {
                    accepted,
                    target_language: target_primary,
                    initial_language: initial,
                    retry_language: retry,
                };
            }
        }

        TextLanguageEvaluation {
            accepted: false,
            target_language: target_primary,
            initial_language: initial,
            retry_language: None,
        }
    }

    pub fn check_for_playback(text: &str, target: &str) -> LanguageCheckResult {
        let eval = Self::evaluate(text, target);
        if eval.accepted {
            let detected_lang = eval
                .retry_language
                .or(eval.initial_language)
                .unwrap_or(eval.target_language);
            LanguageCheckResult::Accepted { detected_lang }
        } else {
            let detected_lang = eval.retry_language.or(eval.initial_language);
            LanguageCheckResult::Rejected {
                detected_lang,
                reason: FailureNoticeReason::LanguageOrVoice,
            }
        }
    }
}
