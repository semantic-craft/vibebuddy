#[cfg(target_os = "macos")]
fn main() {
    use sonori_app::audio_worker::{execute_synthesis_job, SynthesisJob};
    use sonori_contract::{GenerationId, VoiceProvider};
    use sonori_macos_sys::{AvSpeechEngine, NativeEventLoopBridge};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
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
                "audio worker runtime test timed out"
            );
            NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
        }
    }

    let fail_started = Arc::new(AtomicUsize::new(0));
    let fail_started_worker = Arc::clone(&fail_started);
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut av = AvSpeechEngine::new();
        let job = SynthesisJob {
            provider: None,
            voice_id: "not-an-installed-voice",
            instructions: None,
            text: "Should fail without firing started.",
            rate: 1.0,
            volume: 0.0,
            generation: GenerationId(1),
            api_key: None,
            is_isolated: false,
            should_stop: &|| false,
        };
        tx.send(execute_synthesis_job(&mut av, &job, || {
            fail_started_worker.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
    });
    let res = pump_until(&rx, Instant::now() + Duration::from_secs(10));
    worker.join().unwrap();
    assert!(res.is_err());
    assert_eq!(fail_started.load(Ordering::SeqCst), 0);
    println!("PASS audio_worker system speech failure never calls on_started");

    let cloud_fail_started = Arc::new(AtomicUsize::new(0));
    let cloud_fail_started_worker = Arc::clone(&cloud_fail_started);
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut av = AvSpeechEngine::new();
        let job = SynthesisJob {
            provider: Some(VoiceProvider::Openai),
            voice_id: "com.apple.voice.compact.en-US.Samantha",
            instructions: None,
            text: "Cloud failure never falls back to system speech.",
            rate: 1.0,
            volume: 0.0,
            generation: GenerationId(2),
            api_key: None,
            is_isolated: false,
            should_stop: &|| false,
        };
        tx.send(execute_synthesis_job(&mut av, &job, || {
            cloud_fail_started_worker.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
    });
    let res = pump_until(&rx, Instant::now() + Duration::from_secs(10));
    worker.join().unwrap();
    assert_eq!(res, Err("credentials".to_string()));
    assert_eq!(cloud_fail_started.load(Ordering::SeqCst), 0);
    println!("PASS audio_worker cloud failure never falls back to system speech");

    let ok_started = Arc::new(AtomicUsize::new(0));
    let ok_started_worker = Arc::clone(&ok_started);
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut av = AvSpeechEngine::new();
        let job = SynthesisJob {
            provider: None,
            voice_id: "com.apple.voice.compact.en-US.Samantha",
            instructions: None,
            text: "System speech speaks once.",
            rate: 1.2,
            volume: 0.0,
            generation: GenerationId(3),
            api_key: None,
            is_isolated: false,
            should_stop: &|| false,
        };
        tx.send(execute_synthesis_job(&mut av, &job, || {
            ok_started_worker.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
    });
    let res = pump_until(&rx, Instant::now() + Duration::from_secs(20));
    worker.join().unwrap();
    assert_eq!(res, Ok(true));
    assert_eq!(ok_started.load(Ordering::SeqCst), 1);
    println!("PASS audio_worker system speech fires on_started exactly once");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
