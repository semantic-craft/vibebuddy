use super::*;
use sonori_audio::{base64_encode, decode_audio_to_pcm24k_mono};

fn execute_cloud_tts_job<F: Fn() -> bool>(
    provider: VoiceProvider,
    job: &SynthesisJob<'_, F>,
    synthesize: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
    play: impl FnMut(&[u8], f32) -> Result<bool, String>,
) -> Result<bool, String> {
    crate::audio_ws::execute_cloud_tts_job_with_clock(
        provider,
        job,
        &Mutex::new(0.0),
        || 1_794_103_200.0,
        synthesize,
        play,
    )
}

#[test]
fn deepseek_plays_all_text_and_never_masks_failed_synthesis() {
    let text = "这是一段需要完整朗读的回报。".repeat(30);
    let job = SynthesisJob {
        provider: Some(VoiceProvider::Deepseek),
        voice_id: "tide",
        instructions: None,
        text: &text,
        rate: 1.6,
        volume: 1.0,
        generation: GenerationId(1),
        api_key: Some("fixture-key"),
        is_isolated: false,
        should_stop: &|| false,
    };
    let mut spoken = String::new();
    let mut played = Vec::new();
    let mut observed_rates = Vec::new();
    assert_eq!(
        execute_cloud_tts_job(
            VoiceProvider::Deepseek,
            &job,
            |spec, _| {
                let body = spec.body_json.as_ref().unwrap();
                spoken.push_str(body["text"].as_str().unwrap());
                assert_eq!(body["voice_id"], "tide");
                Ok(ProviderWireResponse {
                    http_status: 200,
                    body_bytes: Some(vec![0xB0, 0x04]),
                    ..ProviderWireResponse::default()
                })
            },
            |audio, rate| {
                observed_rates.push(rate);
                played.extend(decode_audio_to_pcm24k_mono(VoiceProvider::Deepseek, audio).unwrap());
                Ok(true)
            }
        ),
        Ok(true)
    );
    assert_eq!(spoken, text);
    assert!(observed_rates.len() >= 2);
    assert!(observed_rates.iter().all(|&r| (r - 1.0).abs() < f32::EPSILON));
    assert!(!played.is_empty() && played.iter().all(|&s| s == 1200));

    let failure = execute_cloud_tts_job(
        VoiceProvider::Deepseek,
        &job,
        |_, _| {
            Ok(ProviderWireResponse {
                http_status: 402,
                ..ProviderWireResponse::default()
            })
        },
        |_, _| panic!("failed synthesis must not play"),
    );
    assert_eq!(failure, Err("quotaExceeded".into()));
    let interrupted = execute_cloud_tts_job(
        VoiceProvider::Deepseek,
        &job,
        |_, _| Err("transport".into()),
        |_, _| panic!("interrupted HTTP must not play"),
    );
    assert_eq!(interrupted, Err("transport".into()));
}

#[test]
fn execute_synthesis_job_does_not_call_on_started_on_immediate_failure_or_pre_cancel() {
    let mut av = AvSpeechEngine::new();

    let cases = [
        (Some(VoiceProvider::Openai), "   ", false),
        (Some(VoiceProvider::Deepseek), "   ", false),
        (None, "   ", false),
        (Some(VoiceProvider::Openai), "Valid text", true),
        (Some(VoiceProvider::Openai), "Valid text", false),
        (Some(VoiceProvider::EdgeTTS), "   ", false),
        (Some(VoiceProvider::Qwen), "Valid text", false),
    ];

    for (provider, text, stop_early) in cases {
        let mut started_calls = 0_usize;
        let job = SynthesisJob {
            provider,
            voice_id: "zh-CN-XiaoxiaoNeural",
            instructions: None,
            text,
            rate: 1.0,
            volume: 0.0,
            generation: GenerationId(2),
            api_key: None,
            is_isolated: false,
            should_stop: &|| stop_early,
        };
        let res = execute_synthesis_job(&mut av, &job, || {
            started_calls += 1;
        });
        assert_eq!(
            started_calls, 0,
            "on_started must not fire for provider={provider:?}, text={text:?}, stop_early={stop_early}"
        );
        if stop_early {
            assert_eq!(res, Ok(false));
        } else {
            assert!(res.is_err());
        }
    }
}

#[test]
fn spawn_audio_worker_emits_failed_without_started_when_synthesis_fails_immediately() {
    let cancel = PlaybackCancellation::default();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let key_cache = Arc::new(Mutex::new(BTreeMap::new()));
    let handle = spawn_audio_worker(cancel, cmd_rx, event_tx, key_cache, false).unwrap();

    cmd_tx
        .send(AudioWorkerCommand::PlayPrepared {
            report_id: "rep-fail-1".to_string(),
            speaker: SpeakerIdentity::platform_speaker("codex"),
            provider: None,
            voice_id: "zh-CN-XiaoxiaoNeural".to_string(),
            instructions: None,
            spoken_text: "   ".to_string(),
            rate: 1.0,
            volume: 0.0,
            generation: GenerationId(9),
            cancel_epoch: 0,
            needs_attention: false,
        })
        .unwrap();
    cmd_tx
        .send(AudioWorkerCommand::PlayPrepared {
            report_id: "rep-fail-2".to_string(),
            speaker: SpeakerIdentity::platform_speaker("codex"),
            provider: Some(VoiceProvider::Openai),
            voice_id: "alloy".to_string(),
            instructions: None,
            spoken_text: "Hello world".to_string(),
            rate: 1.0,
            volume: 0.0,
            generation: GenerationId(10),
            cancel_epoch: 0,
            needs_attention: false,
        })
        .unwrap();
    cmd_tx.send(AudioWorkerCommand::Shutdown).unwrap();
    handle.join().unwrap();

    let transitions: Vec<PlaybackTransition> = event_rx
        .try_iter()
        .filter_map(|ev| match ev {
            RuntimeEvent::PlaybackTransition(tr) => Some(tr),
            _ => None,
        })
        .collect();
    assert_eq!(
        transitions,
        vec![
            PlaybackTransition::Failed {
                report_id: "rep-fail-1".to_string(),
                generation: GenerationId(9),
                reason_code: "system speech text is empty".to_string(),
            },
            PlaybackTransition::Failed {
                report_id: "rep-fail-2".to_string(),
                generation: GenerationId(10),
                reason_code: "credentials".to_string(),
            },
        ]
    );
}

#[test]
fn cloud_playback_applies_speed_exactly_once_for_server_vs_client_rate_providers() {
    let wav = sonori_audio::wrap_pcm16_as_wav(&[0i16; 240], 24_000);
    let wav_b64 = base64_encode(&wav);

    let openai_job = SynthesisJob {
        provider: Some(VoiceProvider::Openai),
        voice_id: "alloy",
        instructions: None,
        text: "Speed once test.",
        rate: 1.5,
        volume: 0.0,
        generation: GenerationId(20),
        api_key: Some("fixture-key"),
        is_isolated: false,
        should_stop: &|| false,
    };
    let mut wire_speed = None;
    let mut openai_player_rate = None;
    assert_eq!(
        execute_cloud_tts_job(
            VoiceProvider::Openai,
            &openai_job,
            |spec, _| {
                wire_speed = spec
                    .body_json
                    .as_ref()
                    .and_then(|j| j.get("speed"))
                    .and_then(|v| v.as_f64());
                Ok(ProviderWireResponse {
                    http_status: 200,
                    body_bytes: Some(wav.clone()),
                    ..ProviderWireResponse::default()
                })
            },
            |_, rate| {
                openai_player_rate = Some(rate);
                Ok(true)
            }
        ),
        Ok(true)
    );
    assert_eq!(wire_speed, Some(1.5));
    assert_eq!(openai_player_rate, Some(1.0));

    let gemini_job = SynthesisJob {
        provider: Some(VoiceProvider::Gemini),
        voice_id: "Kore",
        instructions: None,
        text: "Client rate test.",
        rate: 1.5,
        volume: 0.0,
        generation: GenerationId(21),
        api_key: Some("fixture-key"),
        is_isolated: false,
        should_stop: &|| false,
    };
    let gemini_json = serde_json::json!({
        "status": "completed",
        "outputs": [{"content": [{"mime_type": "audio/wav", "data": wav_b64}]}]
    })
    .to_string();
    let mut gemini_player_rate = None;
    assert_eq!(
        execute_cloud_tts_job(
            VoiceProvider::Gemini,
            &gemini_job,
            |_, _| {
                Ok(ProviderWireResponse {
                    http_status: 200,
                    body_text: Some(gemini_json.clone()),
                    ..ProviderWireResponse::default()
                })
            },
            |_, rate| {
                gemini_player_rate = Some(rate);
                Ok(true)
            }
        ),
        Ok(true)
    );
    assert_eq!(gemini_player_rate, Some(1.5));
}

#[test]
fn execute_http_wire_request_routes_binary_and_json_payloads_without_base64() {
    use sonori_audio::{build_provider_request, ProviderSynthesisConfig};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let binary_payload: Vec<u8> = vec![0xFF, 0xFB, 0x90, 0x64, 0x80, 0xFE];
    let binary_srv = binary_payload.clone();
    let srv = std::thread::spawn(move || {
        for idx in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut header_end = None;
            let mut content_length = 0_usize;
            loop {
                if let Some(end) = header_end {
                    if req.len() >= end + content_length {
                        break;
                    }
                }
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        req.extend_from_slice(&chunk[..n]);
                        if header_end.is_none() {
                            if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                                let end = pos + 4;
                                header_end = Some(end);
                                let headers = String::from_utf8_lossy(&req[..pos]);
                                for line in headers.split("\r\n") {
                                    if let Some((name, val)) = line.split_once(':') {
                                        if name.trim().eq_ignore_ascii_case("content-length") {
                                            content_length = val.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if idx == 0 {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    binary_srv.len()
                );
                stream.write_all(hdr.as_bytes()).unwrap();
                stream.write_all(&binary_srv).unwrap();
            } else {
                let json = br#"{"status":"completed"}"#;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    json.len()
                );
                stream.write_all(hdr.as_bytes()).unwrap();
                stream.write_all(json).unwrap();
            }
            let _ = stream.flush();
        }
    });

    let mut cfg = ProviderSynthesisConfig {
        provider: VoiceProvider::Openai,
        voice_id: "alloy".into(),
        text: "Hello".into(),
        api_key: Some("sk-test".into()),
        target_language: "en-US".into(),
        model: None,
        instructions: None,
        speed: 1.0,
        pitch_steps: 0,
        volume_percent: 100,
        qwen_endpoint: None,
        request_id: Some("req-bin".into()),
        edge_now_unix_secs: None,
        edge_clock_skew_secs: None,
    };
    let url = format!("http://127.0.0.1:{port}/tts");
    let openai_spec = build_provider_request(&cfg).unwrap();
    let openai_resp = execute_http_wire_request(&url, &openai_spec, &|| false).unwrap();
    assert_eq!(
        openai_resp.body_bytes.as_deref(),
        Some(binary_payload.as_slice())
    );
    assert!(openai_resp.body_text.is_none());
    assert!(openai_resp.body_base64.is_none());

    cfg.provider = VoiceProvider::Gemini;
    cfg.voice_id = "Kore".into();
    let gemini_spec = build_provider_request(&cfg).unwrap();
    let gemini_resp = execute_http_wire_request(&url, &gemini_spec, &|| false).unwrap();
    assert_eq!(
        gemini_resp.body_text.as_deref(),
        Some(r#"{"status":"completed"}"#)
    );
    assert!(gemini_resp.body_bytes.is_none());
    assert!(gemini_resp.body_base64.is_none());
    srv.join().unwrap();
}

#[test]
fn bounded_cancelled_reports_caps_growth_and_evicts_oldest() {
    let cancelled = BoundedCancelledReports::default();
    for i in 0..300 {
        cancelled.insert(format!("rep-{i}"));
    }
    assert_eq!(cancelled.len(), MAX_CANCELLED_REPORTS);
    assert!(!cancelled.contains("rep-0"));
    assert!(cancelled.contains("rep-299"));
}

#[test]
fn play_prepared_emits_mobile_broadcast_ready_with_cloud_audio_bytes() {
    let cancel = PlaybackCancellation::default();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let key_cache = Arc::new(Mutex::new(BTreeMap::from([(
        VoiceProvider::Openai,
        "sk-test".to_string(),
    )])));
    let wav = sonori_audio::wrap_pcm16_as_wav(&vec![0i16; 1200], 24_000);
    let expected_wav = wav.clone();
    let handle = spawn_audio_worker_with_transport(
        cancel,
        cmd_rx,
        event_tx,
        key_cache,
        false,
        move |_spec, _stop| {
            Ok(ProviderWireResponse {
                http_status: 200,
                body_bytes: Some(wav.clone()),
                ..ProviderWireResponse::default()
            })
        },
    )
    .unwrap();

    cmd_tx
        .send(AudioWorkerCommand::PlayPrepared {
            report_id: "rep-mobile-cloud-1".to_string(),
            speaker: SpeakerIdentity::platform_speaker("codex"),
            provider: Some(VoiceProvider::Openai),
            voice_id: "alloy".to_string(),
            instructions: None,
            spoken_text: "Cloud broadcast test.".to_string(),
            rate: 1.0,
            volume: 0.0,
            generation: GenerationId(33),
            cancel_epoch: 0,
            needs_attention: true,
        })
        .unwrap();
    cmd_tx.send(AudioWorkerCommand::Shutdown).unwrap();
    handle.join().unwrap();

    let mobile_signals: Vec<_> = event_rx
        .try_iter()
        .filter_map(|ev| match ev {
            RuntimeEvent::MobileBroadcastReady(sig) => Some(*sig),
            _ => None,
        })
        .collect();
    assert_eq!(mobile_signals.len(), 1);
    assert_eq!(mobile_signals[0].report_id, "rep-mobile-cloud-1");
    assert_eq!(mobile_signals[0].spoken_text, "Cloud broadcast test.");
    assert!(mobile_signals[0].needs_attention);
    assert_eq!(
        mobile_signals[0].audio_raw.as_deref(),
        Some(expected_wav.as_slice())
    );
}
