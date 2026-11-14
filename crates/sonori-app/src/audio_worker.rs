use crate::runtime::RuntimeEvent;
use sonori_audio::{
    base64_encode, build_provider_request, parse_provider_response, split_speech_chunks,
    ProviderSynthesisConfig, ProviderWireResponse, ProviderWireSpec,
};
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
    Ok(ProviderWireResponse {
        http_status: status,
        date_header: resp_headers.get("date").cloned(),
        body_text: String::from_utf8(raw_body.clone()).ok(),
        body_base64: Some(base64_encode(&raw_body)),
        ws_text_events: Vec::new(),
        ws_binary_frames_base64: Vec::new(),
    })
}

fn execute_cloud_tts_job<F: Fn() -> bool>(
    provider: VoiceProvider,
    job: &SynthesisJob<'_, F>,
    mut synthesize: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
    mut play: impl FnMut(&[u8], f32) -> Result<bool, String>,
) -> Result<bool, String> {
    let chunks = split_speech_chunks(job.text).map_err(|e| e.code.as_str().to_string())?;
    let resolved_rate = if provider == VoiceProvider::Deepseek {
        1.0
    } else {
        job.rate.clamp(0.5, 2.0)
    };
    let player_rate = match provider {
        VoiceProvider::Gemini | VoiceProvider::Mimo => resolved_rate,
        VoiceProvider::Openai
        | VoiceProvider::Grok
        | VoiceProvider::Minimax
        | VoiceProvider::Doubao
        | VoiceProvider::Deepseek
        | VoiceProvider::Qwen
        | VoiceProvider::EdgeTTS => 1.0,
    };
    let volume_percent = (job.volume.clamp(0.0, 2.0) * 100.0).round() as u8;
    for text in chunks {
        if (job.should_stop)() {
            return Ok(false);
        }
        let cfg = ProviderSynthesisConfig {
            provider,
            voice_id: job.voice_id.to_string(),
            text,
            api_key: job.api_key.map(str::to_string),
            target_language: "zh-CN".to_string(),
            catalog_voice_language: Some("zh-CN".to_string()),
            model: None,
            instructions: None,
            speed: resolved_rate,
            pitch_steps: 0,
            volume_percent,
            qwen_endpoint: None,
            request_id: Some(format!("gen-{}", job.generation.0)),
            edge_now_unix_secs: None,
            edge_clock_skew_secs: None,
        };
        let spec = build_provider_request(&cfg).map_err(|e| e.code.as_str().to_string())?;
        if spec.transport_protocol != "https" {
            return Err(SpeechErrorCode::UnsupportedProvider.as_str().to_string());
        }
        let response = match synthesize(&spec, job.should_stop) {
            Ok(resp) => resp,
            Err(err) => {
                if (job.should_stop)() {
                    return Ok(false);
                }
                return Err(err);
            }
        };
        if (job.should_stop)() {
            return Ok(false);
        }
        let audio =
            parse_provider_response(provider, &response).map_err(|e| e.code.as_str().to_string())?;
        if (job.should_stop)() || !play(&audio, player_rate)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn execute_synthesis_job<F: Fn() -> bool>(
    av_engine: &mut AvSpeechEngine,
    job: &SynthesisJob<'_, F>,
    on_started: impl FnMut(),
) -> Result<bool, String> {
    execute_synthesis_job_with_transport(av_engine, job, on_started, |spec, should_stop| {
        execute_http_wire_request(&spec.url, spec, should_stop)
    })
}

pub fn execute_synthesis_job_with_transport<F: Fn() -> bool>(
    av_engine: &mut AvSpeechEngine,
    job: &SynthesisJob<'_, F>,
    mut on_started: impl FnMut(),
    mut http_exec: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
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
            |spec, should_stop| http_exec(spec, should_stop),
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
    event_tx: mpsc::Sender<RuntimeEvent>,
    key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    is_isolated: bool,
) -> std::io::Result<JoinHandle<()>> {
    spawn_audio_worker_with_transport(cancel, rx, event_tx, key_cache, is_isolated, |spec, stop| {
        execute_http_wire_request(&spec.url, spec, stop)
    })
}

pub fn spawn_audio_worker_with_transport<T>(
    cancel: PlaybackCancellation,
    rx: mpsc::Receiver<AudioWorkerCommand>,
    event_tx: mpsc::Sender<RuntimeEvent>,
    key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    is_isolated: bool,
    mut http_exec: T,
) -> std::io::Result<JoinHandle<()>>
where
    T: FnMut(&ProviderWireSpec, &dyn Fn() -> bool) -> Result<ProviderWireResponse, String>
        + Send
        + 'static,
{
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
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(AudioWorkerCommand::PlayPrepared {
                        report_id,
                        speaker: _,
                        provider,
                        voice_id,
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
                            |spec, stop| http_exec(spec, stop),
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
                            |spec, stop| http_exec(spec, stop),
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
                    Ok(AudioWorkerCommand::Shutdown)
                    | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_audio::decode_audio_to_pcm24k_mono;

    #[test]
    fn deepseek_plays_all_text_and_never_masks_failed_synthesis() {
        let text = "这是一段需要完整朗读的回报。".repeat(30);
        let job = SynthesisJob {
            provider: Some(VoiceProvider::Deepseek),
            voice_id: "tide",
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
                        date_header: None,
                        body_text: None,
                        body_base64: Some(base64_encode(&[0xB0, 0x04])),
                        ws_text_events: vec![],
                        ws_binary_frames_base64: vec![],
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
                    date_header: None,
                    body_text: None,
                    body_base64: None,
                    ws_text_events: vec![],
                    ws_binary_frames_base64: vec![],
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
            (Some(VoiceProvider::EdgeTTS), "Valid text", false),
        ];

        for (provider, text, stop_early) in cases {
            let mut started_calls = 0_usize;
            let job = SynthesisJob {
                provider,
                voice_id: "zh-CN-XiaoxiaoNeural",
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
                        date_header: None,
                        body_text: None,
                        body_base64: Some(wav_b64.clone()),
                        ws_text_events: vec![],
                        ws_binary_frames_base64: vec![],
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
                        date_header: None,
                        body_text: Some(gemini_json.clone()),
                        body_base64: None,
                        ws_text_events: vec![],
                        ws_binary_frames_base64: vec![],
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
}
