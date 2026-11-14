#[cfg(target_os = "macos")]
fn main() {
    use sonori_macos_sys::{
        AvSpeechEngine, NativeEventLoopBridge, PlaybackOutcome, SystemVoiceParams,
    };
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    };
    use std::time::{Duration, Instant};

    fn pump_until<T>(rx: &mpsc::Receiver<T>, deadline: Instant) -> T {
        loop {
            if let Ok(value) = rx.try_recv() {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "native speech callback timed out"
            );
            NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
        }
    }

    let voice = "com.apple.voice.compact.en-US.Samantha";
    let mut params =
        SystemVoiceParams::build(voice, "A real callback completes this sentence.", 1.1, 4, 0)
            .unwrap();
    params.chunks.push("And this is the final sentence.".into());
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        done_tx
            .send(
                AvSpeechEngine::new().speak_interruptible(&params, &|| false, |started| {
                    started_tx.send(started).unwrap();
                }),
            )
            .unwrap();
    });
    let started = pump_until(&started_rx, Instant::now() + Duration::from_secs(20));
    assert_eq!(started.voice_identifier, voice);
    assert!((started.rate - 0.55).abs() < 0.001);
    assert!((started.pitch_multiplier - 2_f32.powf(4.0 / 12.0)).abs() < 0.001);
    assert_eq!(started.volume, 0.0);
    assert!(
        done_rx.try_recv().is_err(),
        "completion preceded the real final utterance callback"
    );
    let outcome = pump_until(&done_rx, Instant::now() + Duration::from_secs(30));
    assert_eq!(outcome, Ok(PlaybackOutcome::Finished));
    worker.join().unwrap();
    println!("PASS actual didStart voice={} rate={} pitch={} volume={}; final didFinish completed both chunks", started.voice_identifier, started.rate, started.pitch_multiplier, started.volume);

    let params = SystemVoiceParams::build(
        voice,
        &"This utterance must stop when the user skips it. ".repeat(100),
        1.0,
        0,
        0,
    )
    .unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        done_tx
            .send(AvSpeechEngine::new().speak_interruptible(
                &params,
                &|| worker_cancel.load(Ordering::SeqCst),
                |started| {
                    started_tx.send(started).unwrap();
                },
            ))
            .unwrap();
    });
    pump_until(&started_rx, Instant::now() + Duration::from_secs(20));
    assert!(
        done_rx.try_recv().is_err(),
        "long utterance completed before cancellation"
    );
    cancel.store(true, Ordering::SeqCst);
    assert_eq!(
        pump_until(&done_rx, Instant::now() + Duration::from_secs(10)),
        Ok(PlaybackOutcome::Cancelled)
    );
    worker.join().unwrap();
    for _ in 0..20 {
        NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
    }
    assert!(
        done_rx.try_recv().is_err(),
        "cancelled utterance later finished"
    );
    println!("PASS didCancel from the retained synthesizer, no longer speaking, no Finished");

    let (tx, rx) = mpsc::channel();
    let params =
        SystemVoiceParams::build("not-an-installed-voice", "Must fail.", 1.0, 0, 0).unwrap();
    let worker = std::thread::spawn(move || {
        tx.send(
            AvSpeechEngine::new()
                .speak_interruptible(&params, &|| false, |_| panic!("unavailable voice started")),
        )
        .unwrap();
    });
    assert!(pump_until(&rx, Instant::now() + Duration::from_secs(10)).is_err());
    worker.join().unwrap();
    NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
    println!("PASS unavailable selected voice fails without default voice playback");

    use std::sync::atomic::AtomicUsize;
    let poll_count = Arc::new(AtomicUsize::new(0));
    let worker_polls = Arc::clone(&poll_count);
    let params = SystemVoiceParams::build(
        voice,
        "Immediate pre-utterance cancellation must not hang.",
        1.0,
        0,
        0,
    )
    .unwrap();
    let (done_tx, done_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        done_tx
            .send(AvSpeechEngine::new().speak_interruptible(
                &params,
                &|| worker_polls.fetch_add(1, Ordering::SeqCst) >= 1,
                |_| panic!("pre-utterance cancelled speech must not report started"),
            ))
            .unwrap();
    });
    assert_eq!(
        pump_until(&done_rx, Instant::now() + Duration::from_secs(5)),
        Ok(PlaybackOutcome::Cancelled)
    );
    worker.join().unwrap();
    for _ in 0..20 {
        NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
    }
    println!("PASS immediate pre-start cancel terminates without hanging");

    for delay_ms in [0_u64, 1, 3, 5] {
        let params = SystemVoiceParams::build(
            voice,
            "Short race window cancellation must terminate cleanly.",
            1.0,
            0,
            0,
        )
        .unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            done_tx
                .send(AvSpeechEngine::new().speak_interruptible(
                    &params,
                    &|| worker_cancel.load(Ordering::SeqCst),
                    |_| {},
                ))
                .unwrap();
        });
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        cancel.store(true, Ordering::SeqCst);
        let outcome = pump_until(&done_rx, Instant::now() + Duration::from_secs(5));
        assert!(
            matches!(outcome, Ok(PlaybackOutcome::Cancelled) | Ok(PlaybackOutcome::Finished)),
            "unexpected race cancel outcome at {delay_ms}ms: {outcome:?}"
        );
        worker.join().unwrap();
        for _ in 0..10 {
            NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
        }
    }
    println!("PASS delayed pre-utterance cancel race terminates cleanly");
}
#[cfg(not(target_os = "macos"))]
fn main() {}
