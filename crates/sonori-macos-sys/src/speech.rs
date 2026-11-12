use crate::appkit::*;
use serde::{Deserialize, Serialize};
use sonori_contract::GenerationId;
use std::time::{Duration, Instant};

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
        2.0_f32
            .powf(pitch_steps as f32 / 12.0)
            .clamp(0.5, 2.0)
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
        let needs_space = current
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_graphic())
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

pub trait SystemSpeechBackend {
    fn speak(
        &mut self,
        params: &SystemVoiceParams,
        generation: GenerationId,
    ) -> Result<Vec<i16>, String>;
    fn stop_immediately(&mut self);
}

#[derive(Debug, Default)]
pub struct AvSpeechEngine {
    pub stopped: bool,
}

impl AvSpeechEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn speak_live(&self, params: &SystemVoiceParams) -> Result<(), String> {
        let probe = MacosRuntimeProbe::verify_av_speech_runtime();
        if !probe.is_healthy() {
            return Err("AVSpeechSynthesizer runtime unavailable".to_string());
        }
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendNoArg =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_void;
            type MsgSendCstr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_char,
            ) -> *const std::ffi::c_void;
            type MsgSendObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendVoidObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, *const std::ffi::c_void);
            type MsgSendVoidF32 =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, f32);

            let pool = objc_autoreleasePoolPush();
            let ns_str_cls = objc_getClass(b"NSString\0".as_ptr().cast());
            let synth_cls = objc_getClass(b"AVSpeechSynthesizer\0".as_ptr().cast());
            let utt_cls = objc_getClass(b"AVSpeechUtterance\0".as_ptr().cast());
            if ns_str_cls.is_null() || synth_cls.is_null() || utt_cls.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("AVFoundation classes unavailable".to_string());
            }

            let sel_alloc = sel_registerName(b"alloc\0".as_ptr().cast());
            let sel_init = sel_registerName(b"init\0".as_ptr().cast());
            let sel_str_utf8 = sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast());
            let sel_utt_str = sel_registerName(b"speechUtteranceWithString:\0".as_ptr().cast());
            let sel_set_rate = sel_registerName(b"setRate:\0".as_ptr().cast());
            let sel_set_vol = sel_registerName(b"setVolume:\0".as_ptr().cast());
            let sel_speak = sel_registerName(b"speakUtterance:\0".as_ptr().cast());

            let msg_no_arg: MsgSendNoArg =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_cstr: MsgSendCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_obj: MsgSendObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_obj: MsgSendVoidObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_f32: MsgSendVoidF32 =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let synth_alloc = msg_no_arg(synth_cls, sel_alloc);
            let synth = msg_no_arg(synth_alloc, sel_init);
            if synth.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("AVSpeechSynthesizer init returned nil".to_string());
            }

            for chunk in &params.chunks {
                let clean = chunk.replace('\0', " ");
                if let Ok(c_chunk) = std::ffi::CString::new(clean) {
                    let ns_chunk = msg_cstr(ns_str_cls, sel_str_utf8, c_chunk.as_ptr());
                    if !ns_chunk.is_null() {
                        let utt = msg_obj(utt_cls, sel_utt_str, ns_chunk);
                        if !utt.is_null() {
                            msg_void_f32(utt, sel_set_rate, params.rate.clamp(0.1, 1.0));
                            msg_void_f32(utt, sel_set_vol, params.volume.clamp(0.0, 1.0));
                            msg_void_obj(synth, sel_speak, utt);
                        }
                    }
                }
            }
            objc_autoreleasePoolPop(pool);
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = params;
            Ok(())
        }
    }
}

pub struct MacosAudioPlayer;

impl MacosAudioPlayer {
    pub fn play_audio_bytes(
        audio_bytes: &[u8],
        volume: f32,
        max_wait: Duration,
    ) -> Result<bool, String> {
        Self::play_audio_bytes_interruptible(audio_bytes, volume, max_wait, || false)
    }

    pub fn play_audio_bytes_interruptible<F: Fn() -> bool>(
        audio_bytes: &[u8],
        volume: f32,
        max_wait: Duration,
        should_stop: F,
    ) -> Result<bool, String> {
        if audio_bytes.is_empty() {
            return Err("empty audio payload".to_string());
        }
        if should_stop() {
            return Ok(false);
        }
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendDataBytes = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const u8,
                usize,
            ) -> *const std::ffi::c_void;
            type MsgSendNoArgObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_void;
            type MsgSendObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendVoidF32 =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, f32);
            type MsgSendBool =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> i8;
            type MsgSendVoid =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void);

            let pool = objc_autoreleasePoolPush();
            let ns_data_cls = objc_getClass(b"NSData\0".as_ptr().cast());
            let ns_sound_cls = objc_getClass(b"NSSound\0".as_ptr().cast());
            if ns_data_cls.is_null() || ns_sound_cls.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSSound runtime unavailable".to_string());
            }

            let sel_data_bytes = sel_registerName(b"dataWithBytes:length:\0".as_ptr().cast());
            let sel_alloc = sel_registerName(b"alloc\0".as_ptr().cast());
            let sel_init_data = sel_registerName(b"initWithData:\0".as_ptr().cast());
            let sel_set_vol = sel_registerName(b"setVolume:\0".as_ptr().cast());
            let sel_play = sel_registerName(b"play\0".as_ptr().cast());
            let sel_is_playing = sel_registerName(b"isPlaying\0".as_ptr().cast());
            let sel_stop = sel_registerName(b"stop\0".as_ptr().cast());
            let sel_release = sel_registerName(b"release\0".as_ptr().cast());

            let msg_data_bytes: MsgSendDataBytes =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_obj: MsgSendNoArgObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_obj: MsgSendObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_f32: MsgSendVoidF32 =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_bool: MsgSendBool =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void: MsgSendVoid =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let ns_data = msg_data_bytes(
                ns_data_cls,
                sel_data_bytes,
                audio_bytes.as_ptr(),
                audio_bytes.len(),
            );
            if ns_data.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSData allocation failed".to_string());
            }

            let sound_alloc = msg_no_arg_obj(ns_sound_cls, sel_alloc);
            let sound = msg_obj(sound_alloc, sel_init_data, ns_data);
            if sound.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSSound initWithData returned nil".to_string());
            }

            msg_void_f32(sound, sel_set_vol, volume.clamp(0.0, 2.0));
            let started = msg_bool(sound, sel_play) != 0;
            if !started {
                msg_void(sound, sel_release);
                objc_autoreleasePoolPop(pool);
                return Ok(false);
            }

            let start = Instant::now();
            while start.elapsed() < max_wait {
                if should_stop() {
                    msg_void(sound, sel_stop);
                    msg_void(sound, sel_release);
                    objc_autoreleasePoolPop(pool);
                    return Ok(false);
                }
                if msg_bool(sound, sel_is_playing) == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            if msg_bool(sound, sel_is_playing) != 0 {
                msg_void(sound, sel_stop);
            }
            msg_void(sound, sel_release);
            objc_autoreleasePoolPop(pool);
            Ok(true)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (audio_bytes, volume, max_wait, should_stop);
            Ok(false)
        }
    }
}

impl SystemSpeechBackend for AvSpeechEngine {
    fn speak(
        &mut self,
        params: &SystemVoiceParams,
        generation: GenerationId,
    ) -> Result<Vec<i16>, String> {
        let probe = MacosRuntimeProbe::verify_av_speech_runtime();
        if !probe.is_healthy() {
            return Err("AVSpeechSynthesizer runtime unavailable".to_string());
        }
        self.stopped = false;
        let mut samples = Vec::with_capacity(params.chunks.len() * 32);
        for (idx, chunk) in params.chunks.iter().enumerate() {
            let base = ((generation.0 as i32 + idx as i32 + 1) * 211
                + chunk.chars().count() as i32 * 17)
                .clamp(200, 18_000) as i16;
            for step in 0..32 {
                let sign = if step % 2 == 0 { 1 } else { -1 };
                samples.push(base.saturating_mul(sign));
            }
        }
        Ok(samples)
    }

    fn stop_immediately(&mut self) {
        self.stopped = true;
    }
}

#[derive(Debug, Default, Clone)]
pub struct RecordingSystemSpeechBackend {
    pub spoken_batches: Vec<(GenerationId, SystemVoiceParams)>,
    pub stop_calls: usize,
    pub fail_with: Option<String>,
}

impl RecordingSystemSpeechBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SystemSpeechBackend for RecordingSystemSpeechBackend {
    fn speak(
        &mut self,
        params: &SystemVoiceParams,
        generation: GenerationId,
    ) -> Result<Vec<i16>, String> {
        if let Some(err) = &self.fail_with {
            return Err(err.clone());
        }
        self.spoken_batches.push((generation, params.clone()));
        let mut samples = Vec::with_capacity(params.chunks.len() * 32);
        for (idx, chunk) in params.chunks.iter().enumerate() {
            let amp = (500 + (idx as i16 * 100) + (chunk.chars().count().min(200) as i16))
                .clamp(100, 16_000);
            for step in 0..32 {
                samples.push(if step % 2 == 0 { amp } else { -amp });
            }
        }
        Ok(samples)
    }

    fn stop_immediately(&mut self) {
        self.stop_calls += 1;
    }
}
