#[cfg(target_os = "macos")]
fn main() {
    use sonori_app::audio_worker::{
        execute_http_wire_request, execute_synthesis_job_with_transport,
        spawn_audio_worker_with_transport, AudioWorkerCommand, BoundedCancelledReports,
        PlaybackCancellation, SynthesisJob,
    };
    use sonori_app::RuntimeEvent;
    use sonori_audio::decode_audio_to_pcm24k_mono;
    use sonori_contract::{GenerationId, SpeakerIdentity, SpeechErrorCode, VoiceProvider};
    use sonori_macos_sys::{AvSpeechEngine, NativeEventLoopBridge};
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    };
    use std::time::{Duration, Instant};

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

    fn read_http_body(stream: &mut TcpStream) -> Vec<u8> {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        let header_end;
        loop {
            let n = stream.read(&mut chunk).unwrap_or(0);
            if n == 0 {
                return Vec::new();
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = pos + 4;
                break;
            }
        }
        let headers_str = String::from_utf8_lossy(&buf[..header_end]);
        let content_len = headers_str
            .lines()
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                if k.trim().eq_ignore_ascii_case("content-length") {
                    v.trim().parse::<usize>().ok()
                } else {
                    None
                }
            })
            .unwrap_or(0);
        while buf.len() < header_end + content_len {
            let n = stream.read(&mut chunk).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        buf[header_end..buf.len().min(header_end + content_len)].to_vec()
    }

    fn pump_until<T>(rx: &mpsc::Receiver<T>, deadline: Instant) -> T {
        loop {
            if let Ok(value) = rx.try_recv() {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "http cloud tts runtime test timed out"
            );
            NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
        }
    }

    let wav = minimal_wav_24k_mono(50);

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let wav_resp = wav.clone();
        let requests = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
        let requests_srv = Arc::clone(&requests);
        let srv = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let body = read_http_body(&mut stream);
                let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
                requests_srv.lock().unwrap().push(json);
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    wav_resp.len()
                );
                stream.write_all(hdr.as_bytes()).unwrap();
                stream.write_all(&wav_resp).unwrap();
            }
        });

        let long_text = "First spoken sentence for HTTP cloud TTS validation. ".repeat(5);
        assert!(long_text.chars().count() > 200);
        let started = Arc::new(AtomicUsize::new(0));
        let started_worker = Arc::clone(&started);
        let url = format!("http://127.0.0.1:{port}/v1/audio/speech");
        let text_worker = long_text.clone();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut av = AvSpeechEngine::new();
            let job = SynthesisJob {
                provider: Some(VoiceProvider::Openai),
                voice_id: "alloy",
                instructions: None,
                text: &text_worker,
                rate: 1.35,
                volume: 0.0,
                generation: GenerationId(11),
                api_key: Some("fixture-key"),
                is_isolated: false,
                should_stop: &|| false,
            };
            tx.send(execute_synthesis_job_with_transport(
                &mut av,
                &job,
                || {
                    started_worker.fetch_add(1, Ordering::SeqCst);
                },
                |spec, stop| execute_http_wire_request(&url, spec, stop),
            ))
            .unwrap();
        });
        let res = pump_until(&rx, Instant::now() + Duration::from_secs(10));
        worker.join().unwrap();
        srv.join().unwrap();
        assert_eq!(res, Ok(true));
        assert_eq!(started.load(Ordering::SeqCst), 1);
        let seen = requests.lock().unwrap();
        assert_eq!(seen.len(), 2);
        let combined: String = seen
            .iter()
            .map(|v| v["input"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(combined.contains("First spoken sentence"));
        assert!(combined.chars().count() > 200);
        assert_eq!(seen[0]["speed"], serde_json::json!(1.35));
        println!("PASS (a) multi-chunk HTTP TTS synthesized 2 chunks, propagated rate, and fired on_started once");
    }

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let wav_resp = wav.clone();
        let srv = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_http_body(&mut stream);
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                wav_resp.len()
            );
            stream.write_all(hdr.as_bytes()).unwrap();
            stream.write_all(&wav_resp).unwrap();
        });
        let cancel = PlaybackCancellation {
            shutdown: Arc::new(AtomicBool::new(false)),
            audio_cancel_epoch: Arc::new(AtomicU64::new(0)),
            cancelled_reports: BoundedCancelledReports::default(),
        };
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let mut keys = BTreeMap::new();
        keys.insert(VoiceProvider::Openai, "fixture-key".to_string());
        let key_cache = Arc::new(Mutex::new(keys));
        let url_worker = format!("http://127.0.0.1:{port}/v1/audio/speech");
        let worker_handle = spawn_audio_worker_with_transport(
            cancel,
            cmd_rx,
            event_tx,
            key_cache,
            false,
            move |spec, stop| execute_http_wire_request(&url_worker, spec, stop),
        )
        .unwrap();
        cmd_tx
            .send(AudioWorkerCommand::AuditionVoice {
                speaker: SpeakerIdentity::platform_speaker("codex"),
                provider: Some(VoiceProvider::Openai),
                voice_id: "alloy".to_string(),
                instructions: None,
                text: "Audition success check.".to_string(),
                rate: 1.0,
                volume: 0.0,
                cancel_epoch: 0,
            })
            .unwrap();
        let ev = pump_until(&event_rx, Instant::now() + Duration::from_secs(10));
        cmd_tx.send(AudioWorkerCommand::Shutdown).unwrap();
        worker_handle.join().unwrap();
        srv.join().unwrap();
        match ev {
            RuntimeEvent::ProviderAuditionFinished { provider, error } => {
                assert_eq!(provider, VoiceProvider::Openai);
                assert_eq!(error, None);
            }
            other => panic!("expected ProviderAuditionFinished, got {other:?}"),
        }
        println!("PASS (b0) AuditionVoice emits ProviderAuditionFinished ok on HTTP 200");
    }

    {
        for (status, expected_reason, expected_code) in [
            (401u16, "credentials", SpeechErrorCode::Credentials),
            (500u16, "transport", SpeechErrorCode::Transport),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let srv = std::thread::spawn(move || {
                for _ in 0..2 {
                    let (mut stream, _) = listener.accept().unwrap();
                    let _ = read_http_body(&mut stream);
                    let resp = format!(
                        "HTTP/1.1 {status} ERR\r\nContent-Length: 3\r\nConnection: close\r\n\r\nbad"
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                }
            });

            let url = format!("http://127.0.0.1:{port}/v1/audio/speech");
            let started = Arc::new(AtomicUsize::new(0));
            let started_worker = Arc::clone(&started);
            let url_job = url.clone();
            let (tx, rx) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                let mut av = AvSpeechEngine::new();
                let job = SynthesisJob {
                    provider: Some(VoiceProvider::Openai),
                    voice_id: "com.apple.voice.compact.en-US.Samantha",
                    instructions: None,
                    text: "Must not fall back to system speech.",
                    rate: 1.0,
                    volume: 0.0,
                    generation: GenerationId(12),
                    api_key: Some("fixture-key"),
                    is_isolated: false,
                    should_stop: &|| false,
                };
                tx.send(execute_synthesis_job_with_transport(
                    &mut av,
                    &job,
                    || {
                        started_worker.fetch_add(1, Ordering::SeqCst);
                    },
                    |spec, stop| execute_http_wire_request(&url_job, spec, stop),
                ))
                .unwrap();
            });
            let direct_res = pump_until(&rx, Instant::now() + Duration::from_secs(10));
            worker.join().unwrap();
            assert_eq!(direct_res, Err(expected_reason.to_string()));
            assert_eq!(started.load(Ordering::SeqCst), 0);

            let cancel = PlaybackCancellation {
                shutdown: Arc::new(AtomicBool::new(false)),
                audio_cancel_epoch: Arc::new(AtomicU64::new(0)),
                cancelled_reports: BoundedCancelledReports::default(),
            };
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (event_tx, event_rx) = mpsc::channel();
            let mut keys = BTreeMap::new();
            keys.insert(VoiceProvider::Openai, "fixture-key".to_string());
            let key_cache = Arc::new(Mutex::new(keys));
            let url_worker = url.clone();
            let worker_handle = spawn_audio_worker_with_transport(
                cancel,
                cmd_rx,
                event_tx,
                key_cache,
                false,
                move |spec, stop| execute_http_wire_request(&url_worker, spec, stop),
            )
            .unwrap();
            cmd_tx
                .send(AudioWorkerCommand::AuditionVoice {
                    speaker: SpeakerIdentity::platform_speaker("codex"),
                    provider: Some(VoiceProvider::Openai),
                    voice_id: "alloy".to_string(),
                    instructions: None,
                    text: "Audition failure check.".to_string(),
                    rate: 1.0,
                    volume: 0.0,
                    cancel_epoch: 0,
                })
                .unwrap();
            let ev = pump_until(&event_rx, Instant::now() + Duration::from_secs(10));
            cmd_tx.send(AudioWorkerCommand::Shutdown).unwrap();
            worker_handle.join().unwrap();
            srv.join().unwrap();
            match ev {
                RuntimeEvent::ProviderAuditionFinished { provider, error } => {
                    assert_eq!(provider, VoiceProvider::Openai);
                    assert_eq!(error, Some(expected_code));
                }
                other => panic!("expected ProviderAuditionFinished, got {other:?}"),
            }
        }
        println!("PASS (b) HTTP 401/500 fail cleanly without fallback and AuditionVoice emits ProviderAuditionFinished");
    }

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_http_body(&mut stream);
            let bad = b"NOT_REAL_AUDIO_BYTES";
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bad.len()
            );
            stream.write_all(hdr.as_bytes()).unwrap();
            stream.write_all(bad).unwrap();
        });

        let url = format!("http://127.0.0.1:{port}/v1/audio/speech");
        let started = Arc::new(AtomicUsize::new(0));
        let started_worker = Arc::clone(&started);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut av = AvSpeechEngine::new();
            let job = SynthesisJob {
                provider: Some(VoiceProvider::Openai),
                voice_id: "alloy",
                instructions: None,
                text: "Corrupt bytes check.",
                rate: 1.0,
                volume: 0.0,
                generation: GenerationId(13),
                api_key: Some("fixture-key"),
                is_isolated: false,
                should_stop: &|| false,
            };
            tx.send(execute_synthesis_job_with_transport(
                &mut av,
                &job,
                || {
                    started_worker.fetch_add(1, Ordering::SeqCst);
                },
                |spec, stop| execute_http_wire_request(&url, spec, stop),
            ))
            .unwrap();
        });
        let res = pump_until(&rx, Instant::now() + Duration::from_secs(10));
        worker.join().unwrap();
        srv.join().unwrap();
        assert_eq!(res, Err("invalidAudio".to_string()));
        assert_eq!(started.load(Ordering::SeqCst), 0);
        println!("PASS (c) corrupt HTTP 200 payload rejected by AVAudioPlayer without calling on_started");
    }

    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let accepted = Arc::new(AtomicBool::new(false));
        let accepted_srv = Arc::clone(&accepted);
        let release_srv = Arc::new(AtomicBool::new(false));
        let release_clone = Arc::clone(&release_srv);
        let srv = std::thread::spawn(move || {
            let mut stream = loop {
                if release_clone.load(Ordering::SeqCst) {
                    return;
                }
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => return,
                }
            };
            let _ = stream.set_nonblocking(false);
            let _ = read_http_body(&mut stream);
            accepted_srv.store(true, Ordering::SeqCst);
            while !release_clone.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        });

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let accepted_stopper = Arc::clone(&accepted);
        let cancelled_at = Arc::new(Mutex::new(None));
        let cancelled_at_stopper = Arc::clone(&cancelled_at);
        let started = Arc::new(AtomicUsize::new(0));
        let started_worker = Arc::clone(&started);
        let url = format!("http://127.0.0.1:{port}/v1/audio/speech");
        let stopper = std::thread::spawn(move || {
            let wait_start = Instant::now();
            while !accepted_stopper.load(Ordering::SeqCst) {
                if wait_start.elapsed() > Duration::from_secs(3) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(20));
            *cancelled_at_stopper.lock().unwrap() = Some(Instant::now());
            stop_clone.store(true, Ordering::SeqCst);
        });
        let stop_worker = Arc::clone(&stop);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut av = AvSpeechEngine::new();
            let stop_fn = move || stop_worker.load(Ordering::SeqCst);
            let job = SynthesisJob {
                provider: Some(VoiceProvider::Openai),
                voice_id: "alloy",
                instructions: None,
                text: "Cancel stalled request.",
                rate: 1.0,
                volume: 0.0,
                generation: GenerationId(14),
                api_key: Some("fixture-key"),
                is_isolated: false,
                should_stop: &stop_fn,
            };
            tx.send(execute_synthesis_job_with_transport(
                &mut av,
                &job,
                || {
                    started_worker.fetch_add(1, Ordering::SeqCst);
                },
                |spec, stop_cb| execute_http_wire_request(&url, spec, stop_cb),
            ))
            .unwrap();
        });
        let res = pump_until(&rx, Instant::now() + Duration::from_secs(5));
        let elapsed = cancelled_at.lock().unwrap().unwrap().elapsed();
        stopper.join().unwrap();
        worker.join().unwrap();
        release_srv.store(true, Ordering::SeqCst);
        let _ = srv.join();
        assert_eq!(res, Ok(false));
        assert_eq!(started.load(Ordering::SeqCst), 0);
        assert!(
            elapsed < Duration::from_millis(400),
            "stalled HTTP cancellation took {:?}",
            elapsed
        );
        println!("PASS (d) stalled HTTP request cancelled via NSURLSessionDataTask cancel in {:?}", elapsed);
    }

    {
        for raw in [&[0xFF, 0xFB, 0x90, 0x64][..], b"ID3\x04\x00\x00\x00\x00\x00\x00\xff\xfb\x90\x64"] {
            let err = decode_audio_to_pcm24k_mono(VoiceProvider::Openai, raw).unwrap_err();
            assert_eq!(err.code, SpeechErrorCode::InvalidAudio);
        }
        println!("PASS (e) decode_audio_to_pcm24k_mono rejects non-WAV MP3 bytes");
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
