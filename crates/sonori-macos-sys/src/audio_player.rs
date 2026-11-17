use std::time::{Duration, Instant};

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
        Self::play_audio_bytes_interruptible_with_started(
            audio_bytes,
            1.0,
            volume,
            max_wait,
            should_stop,
            || {},
        )
    }

    pub fn play_audio_bytes_interruptible_with_started<F: Fn() -> bool, S: FnMut()>(
        audio_bytes: &[u8],
        rate: f32,
        volume: f32,
        timeout: Duration,
        should_stop: F,
        mut on_started: S,
    ) -> Result<bool, String> {
        if audio_bytes.is_empty() {
            return Err("empty audio payload".to_string());
        }
        if should_stop() {
            return Ok(false);
        }
        #[cfg(target_os = "macos")]
        {
            use std::sync::mpsc;
            let (tx, rx) = mpsc::channel::<Result<bool, String>>();
            let context = Box::into_raw(Box::new(tx));
            let mut err_buf = [0u8; 512];
            let handle = unsafe {
                sonori_audio_player_start(
                    audio_bytes.as_ptr(),
                    audio_bytes.len(),
                    rate,
                    volume,
                    context.cast(),
                    audio_player_callback,
                    audio_player_dispose,
                    err_buf.as_mut_ptr().cast(),
                    err_buf.len(),
                )
            };
            if handle.is_null() {
                drop(unsafe {
                    Box::from_raw(context.cast::<mpsc::Sender<Result<bool, String>>>())
                });
                return Err(crate::http::cstr_buf_to_string(
                    &err_buf,
                    "AVAudioPlayer failed to start",
                ));
            }

            let op = NativeAudioPlayerOperation(handle);
            if should_stop() {
                unsafe { sonori_audio_player_stop(op.0) };
                return Ok(false);
            }
            on_started();

            let deadline = Instant::now() + timeout;
            let on_main = unsafe { pthread_main_np() != 0 };
            loop {
                if should_stop() {
                    unsafe { sonori_audio_player_stop(op.0) };
                    return Ok(false);
                }

                let recv = if on_main {
                    let tick = Instant::now();
                    crate::appkit::NativeEventLoopBridge::pump_main_run_loop_briefly(
                        Duration::from_millis(10),
                    );
                    let res = rx.try_recv().map_err(|err| match err {
                        mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout,
                        mpsc::TryRecvError::Disconnected => mpsc::RecvTimeoutError::Disconnected,
                    });
                    if matches!(res, Err(mpsc::RecvTimeoutError::Timeout))
                        && tick.elapsed() < Duration::from_millis(2)
                    {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    res
                } else {
                    rx.recv_timeout(Duration::from_millis(10))
                };

                match recv {
                    Ok(result) => return result,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("audio player callback disconnected".to_string());
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }

                if unsafe { !sonori_audio_player_is_playing(op.0) } {
                    let grace = if on_main {
                        crate::appkit::NativeEventLoopBridge::pump_main_run_loop_briefly(
                            Duration::from_millis(15),
                        );
                        rx.try_recv().map_err(|err| match err {
                            mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout,
                            mpsc::TryRecvError::Disconnected => {
                                mpsc::RecvTimeoutError::Disconnected
                            }
                        })
                    } else {
                        rx.recv_timeout(Duration::from_millis(25))
                    };
                    match grace {
                        Ok(result) => return result,
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            return Err("audio player callback disconnected".to_string());
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => return Ok(true),
                    }
                }

                if Instant::now() >= deadline {
                    unsafe { sonori_audio_player_stop(op.0) };
                    return Err("audio playback timed out".to_string());
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (audio_bytes, rate, volume, timeout, should_stop, &mut on_started);
            Ok(false)
        }
    }
}

#[cfg(target_os = "macos")]
struct NativeAudioPlayerOperation(*mut std::ffi::c_void);

#[cfg(target_os = "macos")]
impl Drop for NativeAudioPlayerOperation {
    fn drop(&mut self) {
        unsafe {
            sonori_audio_player_release(self.0);
        }
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn audio_player_callback(
    context: *mut std::ffi::c_void,
    finished: bool,
    error_message: *const std::ffi::c_char,
) {
    if context.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `context` is non-null and points to a live `Sender` until `audio_player_dispose`.
        let sender = unsafe { &*context.cast::<std::sync::mpsc::Sender<Result<bool, String>>>() };
        let result = if finished {
            Ok(true)
        } else {
            // SAFETY: `error_message` is null or a valid NUL-terminated C string.
            Err(unsafe { crate::http::cstr_to_string(error_message, "audio playback failed") })
        };
        let _ = sender.send(result);
    }));
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn audio_player_dispose(context: *mut std::ffi::c_void) {
    if !context.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: `context` was created with `Box::into_raw` and is disposed once.
            unsafe {
                drop(Box::from_raw(
                    context.cast::<std::sync::mpsc::Sender<Result<bool, String>>>(),
                ));
            }
        }));
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn pthread_main_np() -> std::ffi::c_int;
    fn sonori_audio_player_start(
        bytes: *const u8,
        len: usize,
        rate: f32,
        volume: f32,
        context: *mut std::ffi::c_void,
        callback: unsafe extern "C" fn(*mut std::ffi::c_void, bool, *const std::ffi::c_char),
        dispose: unsafe extern "C" fn(*mut std::ffi::c_void),
        error_buf: *mut std::ffi::c_char,
        error_buf_len: usize,
    ) -> *mut std::ffi::c_void;
    fn sonori_audio_player_is_playing(handle: *mut std::ffi::c_void) -> bool;
    fn sonori_audio_player_stop(handle: *mut std::ffi::c_void);
    fn sonori_audio_player_release(handle: *mut std::ffi::c_void);
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn minimal_wav_24k_mono(duration_ms: u32) -> Vec<u8> {
        let num_samples = 24_000u32 * duration_ms / 1000;
        let data_bytes = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&(24_000u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(44 + data_bytes as usize, 0);
        wav
    }

    #[test]
    fn invalid_audio_bytes_fail_synchronously_without_calling_on_started() {
        for bad in [&b""[..], b"ID3dummy", b"{\"error\":\"bad\"}", b"RIFF1234"] {
            let mut started = 0usize;
            let result = MacosAudioPlayer::play_audio_bytes_interruptible_with_started(
                bad,
                1.0,
                0.0,
                Duration::from_secs(2),
                || false,
                || started += 1,
            );
            assert!(result.is_err(), "expected Err for invalid payload {:?}", bad);
            assert_eq!(started, 0);
        }
    }

    #[test]
    fn valid_wav_plays_to_completion_and_fires_on_started_once() {
        let wav = minimal_wav_24k_mono(80);
        let mut started = 0usize;
        let result = MacosAudioPlayer::play_audio_bytes_interruptible_with_started(
            &wav,
            1.5,
            0.0,
            Duration::from_secs(3),
            || false,
            || started += 1,
        );
        assert_eq!(result, Ok(true));
        assert_eq!(started, 1);
    }

    #[test]
    fn should_stop_interrupts_active_wav_playback_promptly() {
        let wav = minimal_wav_24k_mono(1500);
        let started_flag = AtomicBool::new(false);
        let stop = AtomicBool::new(false);
        let mut on_started_count = 0usize;
        let stop_latency = std::sync::Mutex::new(None);
        std::thread::scope(|s| {
            s.spawn(|| {
                let wait_start = Instant::now();
                while !started_flag.load(Ordering::SeqCst) {
                    assert!(
                        wait_start.elapsed() < Duration::from_secs(3),
                        "timed out waiting for AVAudioPlayer to start"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
                std::thread::sleep(Duration::from_millis(30));
                *stop_latency.lock().unwrap() = Some(Instant::now());
                stop.store(true, Ordering::SeqCst);
            });
            let result = MacosAudioPlayer::play_audio_bytes_interruptible_with_started(
                &wav,
                1.0,
                0.0,
                Duration::from_secs(5),
                || stop.load(Ordering::SeqCst),
                || {
                    on_started_count += 1;
                    started_flag.store(true, Ordering::SeqCst);
                },
            );
            assert_eq!(result, Ok(false));
        });
        assert_eq!(on_started_count, 1);
        let stop_elapsed = stop_latency.lock().unwrap().unwrap().elapsed();
        assert!(
            stop_elapsed < Duration::from_millis(250),
            "interrupted playback took {:?} after stop",
            stop_elapsed
        );
    }

    #[test]
    fn audio_player_ffi_callbacks_ignore_null_context_safely() {
        unsafe {
            audio_player_callback(std::ptr::null_mut(), true, std::ptr::null());
            audio_player_dispose(std::ptr::null_mut());
        }
    }
}
