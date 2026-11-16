use crate::runtime::RuntimeEvent;
use sonori_audio::{ProviderWireResponse, ProviderWireSpec};
use sonori_contract::{
    GenerationId, PlaybackTransition, SpeakerIdentity, SpeechErrorCode, VoiceProvider,
};
use sonori_macos_sys::{
    AvSpeechEngine, MacosAudioPlayer, MacosHttpClient, PlaybackOutcome, SystemVoiceParams,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Clone)]
pub struct PlaybackCancellation {
    pub shutdown: Arc<AtomicBool>,
    pub audio_cancel_epoch: Arc<AtomicU64>,
    pub cancelled_reports: Arc<Mutex<BTreeSet<String>>>,
}

#[derive(Debug, Clone)]
pub enum AudioWorkerCommand {
    PlayPrepared {
        report_id: String,
        speaker: SpeakerIdentity,
        provider: Option<VoiceProvider>,
        voice_id: String,
        instructions: Option<String>,
        spoken_text: String,
        rate: f32,
        volume: f32,
        generation: GenerationId,
        cancel_epoch: u64,
    },
    AuditionVoice {
        speaker: SpeakerIdentity,
        provider: Option<VoiceProvider>,
        voice_id: String,
        instructions: Option<String>,
        text: String,
        rate: f32,
        volume: f32,
        cancel_epoch: u64,
    },
    StopPlayback,
    Shutdown,
}

pub struct SynthesisJob<'a, F: Fn() -> bool> {
    pub provider: Option<VoiceProvider>,
    pub voice_id: &'a str,
    pub instructions: Option<&'a str>,
    pub text: &'a str,
    pub rate: f32,
    pub volume: f32,
    pub generation: GenerationId,
    pub api_key: Option<&'a str>,
    pub is_isolated: bool,
    pub should_stop: &'a F,
}

pub fn execute_http_wire_request(
    url: &str,
    spec: &ProviderWireSpec,
    should_stop: &dyn Fn() -> bool,
) -> Result<ProviderWireResponse, String> {
    if should_stop() {
        return Err(SpeechErrorCode::Cancelled.as_str().to_string());
    }
    let headers_vec: Vec<(String, String)> = spec
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let body_bytes = match &spec.body_json {
        Some(j) => serde_json::to_vec(j)
            .map_err(|_| SpeechErrorCode::Configuration.as_str().to_string())?,
        None => Vec::new(),
    };
    let (status, resp_headers, raw_body) = MacosHttpClient::execute_interruptible(
        url,
        &spec.method,
        &headers_vec,
        &body_bytes,
        15.0,
        should_stop,
    )
    .map_err(|err| {
        if should_stop() || err.contains("cancelled") {
            SpeechErrorCode::Cancelled.as_str().to_string()
        } else if err.starts_with("timedOut:") {
            SpeechErrorCode::TimedOut.as_str().to_string()
        } else {
            SpeechErrorCode::Transport.as_str().to_string()
        }
    })?;
    let date_header = resp_headers.get("date").cloned();
    let (body_text, body_bytes) = if status == 200
        && matches!(
            spec.provider,
            VoiceProvider::Openai | VoiceProvider::Grok | VoiceProvider::Deepseek
        ) {
        (None, Some(raw_body))
    } else {
        match String::from_utf8(raw_body) {
            Ok(text) => (Some(text), None),
            Err(err) => (None, Some(err.into_bytes())),
        }
    };
    Ok(ProviderWireResponse {
        http_status: status,
        date_header,
        body_text,
        body_base64: None,
        body_bytes,
        ws_text_events: Vec::new(),
        ws_binary_frames_base64: Vec::new(),
        ws_binary_frames: Vec::new(),
    })
}

pub fn execute_wire_request(
    url: &str,
    spec: &ProviderWireSpec,
    should_stop: &dyn Fn() -> bool,
) -> Result<ProviderWireResponse, String> {
    if spec.transport_protocol == "wss" {
        crate::audio_ws::execute_ws_wire_request(url, spec, should_stop)
    } else {
        execute_http_wire_request(url, spec, should_stop)
    }
}

fn execute_cloud_tts_job<F: Fn() -> bool>(
    provider: VoiceProvider,
    job: &SynthesisJob<'_, F>,
    synthesize: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
    play: impl FnMut(&[u8], f32) -> Result<bool, String>,
) -> Result<bool, String> {
    crate::audio_ws::execute_cloud_tts_job_with_clock(
        provider,
        job,
        crate::audio_ws::edge_clock_skew_lock(),
        crate::audio_ws::current_unix_secs,
        synthesize,
        play,
    )
}

pub fn execute_synthesis_job<F: Fn() -> bool>(
    av_engine: &mut AvSpeechEngine,
    job: &SynthesisJob<'_, F>,
    on_started: impl FnMut(),
) -> Result<bool, String> {
    execute_synthesis_job_with_transport(av_engine, job, on_started, |spec, should_stop| {
        execute_wire_request(&spec.url, spec, should_stop)
    })
}

pub fn execute_synthesis_job_with_transport<F: Fn() -> bool>(
    av_engine: &mut AvSpeechEngine,
    job: &SynthesisJob<'_, F>,
    mut on_started: impl FnMut(),
    mut wire_exec: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
) -> Result<bool, String> {
    if (job.should_stop)() {
        return Ok(false);
    }
    let mut started_sent = false;
    let mut notify_started = || {
        if !started_sent && !(job.should_stop)() {
            started_sent = true;
            on_started();
        }
    };
    if job.is_isolated {
        notify_started();
        return Ok(!(job.should_stop)());
    }
    if let Some(prov) = job.provider {
        return execute_cloud_tts_job(
            prov,
            job,
            |spec, should_stop| wire_exec(spec, should_stop),
            |audio, rate| {
                match MacosAudioPlayer::play_audio_bytes_interruptible_with_started(
                    audio,
                    rate,
                    job.volume,
                    Duration::from_secs(90),
                    job.should_stop,
                    &mut notify_started,
                ) {
                    Ok(completed) => Ok(completed),
                    Err(err) => {
                        if (job.should_stop)() {
                            Ok(false)
                        } else if err.contains("timed out") {
                            Err(SpeechErrorCode::TimedOut.as_str().to_string())
                        } else {
                            Err(SpeechErrorCode::InvalidAudio.as_str().to_string())
                        }
                    }
                }
            },
        );
    }

    if (job.should_stop)() {
        return Ok(false);
    }
    let vol_pct = (job.volume.clamp(0.0, 2.0) * 100.0).round() as u8;
    let sys_params = SystemVoiceParams::build(job.voice_id, job.text, job.rate, 0, vol_pct)?;
    if (job.should_stop)() {
        return Ok(false);
    }
    av_engine
        .speak_interruptible(&sys_params, job.should_stop, |_| notify_started())
        .map(|outcome| outcome == PlaybackOutcome::Finished)
}

pub fn spawn_audio_worker(
    cancel: PlaybackCancellation,
    rx: mpsc::Receiver<AudioWorkerCommand>,
    event_tx: impl Into<crate::runtime::EventSender>,
    key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    is_isolated: bool,
) -> std::io::Result<JoinHandle<()>> {
    spawn_audio_worker_with_transport(cancel, rx, event_tx, key_cache, is_isolated, |spec, stop| {
        execute_wire_request(&spec.url, spec, stop)
    })
}

pub fn spawn_audio_worker_with_transport<T>(
    cancel: PlaybackCancellation,
    rx: mpsc::Receiver<AudioWorkerCommand>,
    event_tx: impl Into<crate::runtime::EventSender>,
    key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    is_isolated: bool,
    mut wire_exec: T,
) -> std::io::Result<JoinHandle<()>>
where
    T: FnMut(&ProviderWireSpec, &dyn Fn() -> bool) -> Result<ProviderWireResponse, String>
        + Send
        + 'static,
{
    let event_tx: crate::runtime::EventSender = event_tx.into();
    let PlaybackCancellation {
        shutdown,
        audio_cancel_epoch,
        cancelled_reports,
    } = cancel;
    thread::Builder::new()
        .name("sonori-audio-worker".to_string())
        .spawn(move || {
            let mut av_engine = AvSpeechEngine::new();
            let mut next_audition_gen = 1u64;

            while !shutdown.load(Ordering::SeqCst) {
                match rx.recv() {
                    Ok(AudioWorkerCommand::PlayPrepared {
                        report_id,
                        speaker: _,
                        provider,
                        voice_id,
                        instructions,
                        spoken_text,
                        rate,
                        volume,
                        generation,
                        cancel_epoch,
                    }) => {
                        if shutdown.load(Ordering::SeqCst) {
                            break;
                        }
                        let shutdown_flag = Arc::clone(&shutdown);
                        let cancel_epoch_flag = Arc::clone(&audio_cancel_epoch);
                        let cancelled_flag = Arc::clone(&cancelled_reports);
                        let cancel_report_id = report_id.clone();
                        let should_stop = move || {
                            shutdown_flag.load(Ordering::SeqCst)
                                || cancel_epoch_flag.load(Ordering::SeqCst) != cancel_epoch
                                || cancelled_flag.lock().unwrap().contains(&cancel_report_id)
                        };

                        if should_stop() {
                            continue;
                        }

                        next_audition_gen = next_audition_gen.max(generation.0.saturating_add(1));
                        let api_key =
                            provider.and_then(|p| key_cache.lock().unwrap().get(&p).cloned());
                        let job = SynthesisJob {
                            provider,
                            voice_id: &voice_id,
                            instructions: instructions.as_deref(),
                            text: &spoken_text,
                            rate,
                            volume,
                            generation,
                            api_key: api_key.as_deref(),
                            is_isolated,
                            should_stop: &should_stop,
                        };

                        let synth_res = execute_synthesis_job_with_transport(
                            &mut av_engine,
                            &job,
                            || {
                                let _ = event_tx.send(RuntimeEvent::PlaybackTransition(
                                    PlaybackTransition::Started {
                                        report_id: report_id.clone(),
                                        generation,
                                    },
                                ));
                            },
                            |spec, stop| wire_exec(spec, stop),
                        );

                        match synth_res {
                            Ok(true) => {
                                if !should_stop() {
                                    let _ = event_tx.send(RuntimeEvent::PlaybackTransition(
                                        PlaybackTransition::Finished {
                                            report_id,
                                            generation,
                                        },
                                    ));
                                }
                            }
                            Ok(false) => {}
                            Err(reason) => {
                                if !should_stop() {
                                    let _ = event_tx.send(RuntimeEvent::PlaybackTransition(
                                        PlaybackTransition::Failed {
                                            report_id,
                                            generation,
                                            reason_code: reason,
                                        },
                                    ));
                                }
                            }
                        }
                    }
                    Ok(AudioWorkerCommand::AuditionVoice {
                        speaker: _,
                        provider,
                        voice_id,
                        instructions,
                        text,
                        rate,
                        volume,
                        cancel_epoch,
                    }) => {
                        if shutdown.load(Ordering::SeqCst) {
                            break;
                        }
                        let shutdown_flag = Arc::clone(&shutdown);
                        let cancel_epoch_flag = Arc::clone(&audio_cancel_epoch);
                        let should_stop = move || {
                            shutdown_flag.load(Ordering::SeqCst)
                                || cancel_epoch_flag.load(Ordering::SeqCst) != cancel_epoch
                        };
                        if should_stop() {
                            continue;
                        }

                        let gen = GenerationId(next_audition_gen);
                        next_audition_gen = next_audition_gen.saturating_add(1);
                        let api_key =
                            provider.and_then(|p| key_cache.lock().unwrap().get(&p).cloned());
                        let job = SynthesisJob {
                            provider,
                            voice_id: &voice_id,
                            instructions: instructions.as_deref(),
                            text: &text,
                            rate,
                            volume,
                            generation: gen,
                            api_key: api_key.as_deref(),
                            is_isolated,
                            should_stop: &should_stop,
                        };
                        let result = execute_synthesis_job_with_transport(
                            &mut av_engine,
                            &job,
                            || {},
                            |spec, stop| wire_exec(spec, stop),
                        );
                        if let Some(prov) = provider {
                            let audition_error = match result {
                                Ok(true) => Some(None),
                                Ok(false) => None,
                                Err(code) => Some(Some(
                                    serde_json::from_value(serde_json::Value::String(code))
                                        .unwrap_or(SpeechErrorCode::Transport),
                                )),
                            };
                            if let Some(error) = audition_error {
                                if !should_stop() {
                                    let _ = event_tx.send(RuntimeEvent::ProviderAuditionFinished {
                                        provider: prov,
                                        error,
                                    });
                                }
                            }
                        }
                    }
                    Ok(AudioWorkerCommand::StopPlayback) => {
                        next_audition_gen = next_audition_gen.saturating_add(1);
                    }
                    Ok(AudioWorkerCommand::Shutdown) | Err(mpsc::RecvError) => {
                        break;
                    }
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_audio::{base64_encode, decode_audio_to_pcm24k_mono};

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
                    played.extend(
                        decode_audio_to_pcm24k_mono(VoiceProvider::Deepseek, audio).unwrap(),
                    );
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
        let cancel = PlaybackCancellation {
            shutdown: Arc::new(AtomicBool::new(false)),
            audio_cancel_epoch: Arc::new(AtomicU64::new(0)),
            cancelled_reports: Arc::new(Mutex::new(BTreeSet::new())),
        };
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let key_cache = Arc::new(Mutex::new(BTreeMap::new()));
        let handle =
            spawn_audio_worker(cancel.clone(), cmd_rx, event_tx, key_cache, false).unwrap();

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
                let mut buf = [0u8; 1024];
                let mut read_bytes = 0;
                while read_bytes < buf.len() {
                    match stream.read(&mut buf[read_bytes..]) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            read_bytes += n;
                            if buf[..read_bytes].windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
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
            catalog_voice_language: None,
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
        assert_eq!(openai_resp.http_status, 200);
        assert_eq!(openai_resp.body_bytes.as_deref(), Some(binary_payload.as_slice()));
        assert!(openai_resp.body_text.is_none());
        assert!(openai_resp.body_base64.is_none());

        cfg.provider = VoiceProvider::Gemini;
        cfg.voice_id = "Kore".into();
        let gemini_spec = build_provider_request(&cfg).unwrap();
        let gemini_resp = execute_http_wire_request(&url, &gemini_spec, &|| false).unwrap();
        assert_eq!(gemini_resp.http_status, 200);
        assert_eq!(gemini_resp.body_text.as_deref(), Some(r#"{"status":"completed"}"#));
        assert!(gemini_resp.body_bytes.is_none());
        assert!(gemini_resp.body_base64.is_none());
        srv.join().unwrap();
    }
}
