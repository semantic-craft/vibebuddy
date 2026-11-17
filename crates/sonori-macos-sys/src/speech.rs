use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemVoiceParams {
    pub voice_identifier_or_lang: String,
    pub chunks: Vec<String>,
    pub rate: f32,
    pub pitch_multiplier: f32,
    pub volume: f32,
}

impl SystemVoiceParams {
    pub const MAX_SYSTEM_CHUNK_CHARS: usize = 700;
    pub const BASE_RATE: f32 = 0.5;

    pub fn clamp_rate(speed: f32) -> f32 {
        (Self::BASE_RATE * speed).clamp(0.0, 1.0)
    }

    pub fn clamp_pitch(pitch_steps: i32) -> f32 {
        2.0_f32.powf(pitch_steps as f32 / 12.0).clamp(0.5, 2.0)
    }

    pub fn split_system_chunks(text: &str) -> Vec<String> {
        split_text_into_bounded_chunks(text, Self::MAX_SYSTEM_CHUNK_CHARS)
    }

    pub fn build(
        voice_identifier_or_lang: &str,
        text: &str,
        speed: f32,
        pitch_steps: i32,
        volume_percent: u8,
    ) -> Result<Self, String> {
        let chunks = Self::split_system_chunks(text);
        if chunks.is_empty() {
            return Err("system speech text is empty".to_string());
        }
        let voice = voice_identifier_or_lang.trim();
        let voice_identifier_or_lang = if voice.is_empty() {
            "en-US".to_string()
        } else {
            voice.to_string()
        };
        Ok(Self {
            voice_identifier_or_lang,
            chunks,
            rate: Self::clamp_rate(speed),
            pitch_multiplier: Self::clamp_pitch(pitch_steps),
            volume: (volume_percent as f32 / 100.0).clamp(0.0, 1.0),
        })
    }
}

pub fn split_text_into_bounded_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_chars == 0 {
        return Vec::new();
    }
    if trimmed.chars().count() <= max_chars {
        return vec![trimmed.to_string()];
    }

    fn split_by_delimiters(s: &str, is_delim: fn(char) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut buf = String::new();
        for ch in s.chars() {
            buf.push(ch);
            if is_delim(ch) {
                let piece = buf.trim();
                if !piece.is_empty() {
                    out.push(piece.to_string());
                }
                buf.clear();
            }
        }
        let tail = buf.trim();
        if !tail.is_empty() {
            out.push(tail.to_string());
        }
        out
    }

    let is_sentence_delim = |c: char| matches!(c, '。' | '！' | '？' | '!' | '?' | '.' | '\n');
    let is_clause_delim = |c: char| matches!(c, '，' | ',' | '、' | '：' | ':' | ';' | '；');

    let mut atomic_units = Vec::new();
    for sentence in split_by_delimiters(trimmed, is_sentence_delim) {
        if sentence.chars().count() <= max_chars {
            atomic_units.push(sentence);
            continue;
        }
        for clause in split_by_delimiters(&sentence, is_clause_delim) {
            if clause.chars().count() <= max_chars {
                atomic_units.push(clause);
                continue;
            }
            let chars: Vec<char> = clause.chars().collect();
            for slice in chars.chunks(max_chars) {
                let hard: String = slice.iter().collect();
                let hard_trimmed = hard.trim();
                if !hard_trimmed.is_empty() {
                    atomic_units.push(hard_trimmed.to_string());
                }
            }
        }
    }

    let mut packed: Vec<String> = Vec::new();
    let mut current = String::new();

    for unit in atomic_units {
        if current.is_empty() {
            current = unit;
            continue;
        }
        let needs_space = current.chars().last().is_some_and(|c| c.is_ascii_graphic())
            && unit
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        let sep = if needs_space { " " } else { "" };
        let combined_len = current.chars().count() + sep.len() + unit.chars().count();
        if combined_len <= max_chars {
            current.push_str(sep);
            current.push_str(&unit);
        } else {
            packed.push(current);
            current = unit;
        }
    }
    if !current.is_empty() {
        packed.push(current);
    }
    packed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackOutcome {
    Finished,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SystemSpeechStarted {
    pub voice_identifier: String,
    pub rate: f32,
    pub pitch_multiplier: f32,
    pub volume: f32,
}

#[derive(Debug, Default)]
pub struct AvSpeechEngine;

impl AvSpeechEngine {
    pub fn new() -> Self {
        Self
    }

    pub fn speak_interruptible(
        &mut self,
        params: &SystemVoiceParams,
        should_stop: &dyn Fn() -> bool,
        mut on_started: impl FnMut(SystemSpeechStarted),
    ) -> Result<PlaybackOutcome, String> {
        if should_stop() {
            return Ok(PlaybackOutcome::Cancelled);
        }
        #[cfg(target_os = "macos")]
        {
            use std::ffi::CString;
            use std::sync::mpsc;
            let voice = CString::new(params.voice_identifier_or_lang.as_str())
                .map_err(|_| "system speech voice contains NUL".to_string())?;
            let chunks: Vec<_> = params
                .chunks
                .iter()
                .map(|chunk| CString::new(chunk.as_str()))
                .collect::<Result<_, _>>()
                .map_err(|_| "system speech text contains NUL".to_string())?;
            let chunk_ptrs: Vec<_> = chunks.iter().map(|chunk| chunk.as_ptr()).collect();
            let (tx, rx) = mpsc::channel();
            let context = Box::into_raw(Box::new(tx));
            let operation = NativeSpeechOperation(unsafe {
                sonori_speech_start(
                    voice.as_ptr(),
                    chunk_ptrs.as_ptr(),
                    chunk_ptrs.len(),
                    params.rate,
                    params.pitch_multiplier,
                    params.volume,
                    context.cast(),
                    speech_callback,
                    speech_dispose,
                )
            });
            let mut cancelling = false;
            loop {
                if !cancelling && should_stop() {
                    unsafe { sonori_speech_cancel(operation.0) };
                    cancelling = true;
                }
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(NativeSpeechEvent::Started(started)) => {
                        if !cancelling && !should_stop() {
                            on_started(started);
                        }
                    }
                    Ok(NativeSpeechEvent::Terminal(result, speaking)) => {
                        if speaking && result == Ok(PlaybackOutcome::Cancelled) {
                            return Err("system speech cancelled while synthesizer still speaking"
                                .to_string());
                        }
                        return result;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("system speech callback disconnected".to_string())
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (params, &mut on_started);
            Err("system speech is only available on macOS".to_string())
        }
    }
}

#[cfg(target_os = "macos")]
enum NativeSpeechEvent {
    Started(SystemSpeechStarted),
    Terminal(Result<PlaybackOutcome, String>, bool),
}

#[cfg(target_os = "macos")]
struct NativeSpeechOperation(*mut std::ffi::c_void);

#[cfg(target_os = "macos")]
impl Drop for NativeSpeechOperation {
    fn drop(&mut self) {
        unsafe {
            sonori_speech_cancel(self.0);
            sonori_speech_release(self.0);
        }
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn speech_callback(
    context: *mut std::ffi::c_void,
    event: i32,
    detail: *const std::ffi::c_char,
    rate: f32,
    pitch: f32,
    volume: f32,
    speaking: bool,
) {
    if context.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `context` is non-null and points to a live `Sender` until `speech_dispose`.
        let sender = unsafe { &*context.cast::<std::sync::mpsc::Sender<NativeSpeechEvent>>() };
        let detail = if detail.is_null() {
            String::new()
        } else {
            // SAFETY: Non-null `detail` is a valid NUL-terminated C string from ObjC shim.
            unsafe { std::ffi::CStr::from_ptr(detail) }
                .to_string_lossy()
                .into_owned()
        };
        let event = match event {
            1 => NativeSpeechEvent::Started(SystemSpeechStarted {
                voice_identifier: detail,
                rate,
                pitch_multiplier: pitch,
                volume,
            }),
            2 => NativeSpeechEvent::Terminal(Ok(PlaybackOutcome::Finished), speaking),
            3 => NativeSpeechEvent::Terminal(Ok(PlaybackOutcome::Cancelled), speaking),
            _ => NativeSpeechEvent::Terminal(Err(detail), speaking),
        };
        let _ = sender.send(event);
    }));
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn speech_dispose(context: *mut std::ffi::c_void) {
    if !context.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: `context` was created with `Box::into_raw` and is disposed once.
            unsafe {
                drop(Box::from_raw(
                    context.cast::<std::sync::mpsc::Sender<NativeSpeechEvent>>(),
                ));
            }
        }));
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sonori_speech_start(
        voice: *const std::ffi::c_char,
        chunks: *const *const std::ffi::c_char,
        count: usize,
        rate: f32,
        pitch: f32,
        volume: f32,
        context: *mut std::ffi::c_void,
        callback: unsafe extern "C" fn(
            *mut std::ffi::c_void,
            i32,
            *const std::ffi::c_char,
            f32,
            f32,
            f32,
            bool,
        ),
        dispose: unsafe extern "C" fn(*mut std::ffi::c_void),
    ) -> *mut std::ffi::c_void;
    fn sonori_speech_cancel(operation: *mut std::ffi::c_void);
    fn sonori_speech_release(operation: *mut std::ffi::c_void);
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn speech_callback_handles_null_detail_pointer_without_ub() {
        let (tx, rx) = mpsc::channel();
        let ctx = Box::into_raw(Box::new(tx));
        unsafe {
            speech_callback(ctx.cast(), 1, std::ptr::null(), 0.5, 1.0, 0.25, true);
            speech_callback(ctx.cast(), 4, std::ptr::null(), 0.0, 0.0, 0.0, false);
            speech_dispose(ctx.cast());
        }
        match rx.recv().unwrap() {
            NativeSpeechEvent::Started(started) => {
                assert_eq!(started.voice_identifier, "");
                assert_eq!(started.rate, 0.5);
            }
            other => panic!(
                "expected Started event, got Terminal={}",
                matches!(other, NativeSpeechEvent::Terminal(..))
            ),
        }
        match rx.recv().unwrap() {
            NativeSpeechEvent::Terminal(Err(msg), false) => assert_eq!(msg, ""),
            _ => panic!("expected Terminal error with empty detail"),
        }
    }

    #[test]
    fn speech_ffi_callbacks_ignore_null_context_safely() {
        unsafe {
            speech_callback(
                std::ptr::null_mut(),
                1,
                std::ptr::null(),
                0.5,
                1.0,
                1.0,
                false,
            );
            speech_dispose(std::ptr::null_mut());
        }
    }
}
