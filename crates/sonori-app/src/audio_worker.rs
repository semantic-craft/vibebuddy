use crate::runtime::RuntimeEvent;
use sonori_audio::{
    base64_encode, build_provider_request, decode_audio_to_pcm24k_mono, parse_provider_response,
    split_speech_chunks, wrap_pcm16_as_wav, ContinuousPcmQueue, ProviderSynthesisConfig,
    ProviderWireResponse, ProviderWireSpec,
};
use sonori_contract::{GenerationId, PlaybackTransition, SpeakerIdentity, VoiceProvider};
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

fn execute_deepseek_job<F: Fn() -> bool>(
    job: &SynthesisJob<'_, F>,
    mut synthesize: impl FnMut(&ProviderWireSpec) -> Result<ProviderWireResponse, String>,
    mut play: impl FnMut(&[u8]) -> Result<bool, String>,
) -> Result<bool, String> {
    let chunks = split_speech_chunks(job.text).map_err(|e| e.code.as_str().to_string())?;
    for text in chunks {
        if (job.should_stop)() {
            return Ok(false);
        }
        let cfg = ProviderSynthesisConfig {
            provider: VoiceProvider::Deepseek,
            voice_id: job.voice_id.to_string(),
            text,
            api_key: job.api_key.map(str::to_string),
            target_language: "zh-CN".to_string(),
            catalog_voice_language: None,
            model: None,
            instructions: None,
            speed: 1.0,
            pitch_steps: 0,
            volume_percent: 100,
            qwen_endpoint: None,
            request_id: None,
            edge_now_unix_secs: None,
            edge_clock_skew_secs: None,
        };
        let spec = build_provider_request(&cfg).map_err(|e| e.code.as_str().to_string())?;
        let response = synthesize(&spec)?;
        let audio = parse_provider_response(VoiceProvider::Deepseek, &response)
            .map_err(|e| e.code.as_str().to_string())?;
        if (job.should_stop)() || !play(&audio)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn execute_synthesis_job<F: Fn() -> bool>(
    pcm_queue: &mut ContinuousPcmQueue,
    av_engine: &mut AvSpeechEngine,
    job: &SynthesisJob<'_, F>,
    mut on_started: impl FnMut(),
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
    if job.provider == Some(VoiceProvider::Deepseek) {
        return execute_deepseek_job(
            job,
            |spec| {
                let headers = spec
                    .headers
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<Vec<_>>();
                let body =
                    serde_json::to_vec(&spec.body_json).map_err(|_| "configuration".to_string())?;
                let (status, headers, body) =
                    MacosHttpClient::execute(&spec.url, &spec.method, &headers, &body, 15.0)
                        .map_err(|_| "transport".to_string())?;
                Ok(ProviderWireResponse {
                    http_status: status,
                    date_header: headers.get("date").cloned(),
                    body_text: None,
                    body_base64: Some(base64_encode(&body)),
                    ws_text_events: vec![],
                    ws_binary_frames_base64: vec![],
                })
            },
            |audio| {
                let samples = decode_audio_to_pcm24k_mono(VoiceProvider::Deepseek, audio)
                    .map_err(|e| e.code.as_str().to_string())?;
                if !pcm_queue.append_pcm_chunk(job.generation, &samples) {
                    return Ok(false);
                }
                MacosAudioPlayer::play_audio_bytes_interruptible_with_started(
                    audio,
                    job.volume,
                    Duration::from_secs(20),
                    job.should_stop,
                    &mut notify_started,
                )
            },
        );
    }
    if let Some(prov) = job.provider {
        if !job.is_isolated && prov.requires_api_key() {
            if let Some(key) = job.api_key.filter(|k| !k.trim().is_empty()) {
                if (job.should_stop)() {
                    return Ok(false);
                }
                let cfg = ProviderSynthesisConfig {
                    provider: prov,
                    voice_id: job.voice_id.to_string(),
                    text: job.text.chars().take(320).collect(),
                    api_key: Some(key.to_string()),
                    target_language: "zh-CN".to_string(),
                    catalog_voice_language: Some("zh-CN".to_string()),
                    model: None,
                    instructions: None,
                    speed: job.rate.clamp(0.5, 2.0),
                    pitch_steps: 0,
                    volume_percent: (job.volume.clamp(0.0, 2.0) * 100.0).round() as u8,
                    qwen_endpoint: None,
                    request_id: Some(format!("gen-{}", job.generation.0)),
                    edge_now_unix_secs: None,
                    edge_clock_skew_secs: None,
                };
                if let Ok(spec) = build_provider_request(&cfg) {
                    if spec.transport_protocol == "https" {
                        if (job.should_stop)() {
                            return Ok(false);
                        }
                        let headers_vec: Vec<(String, String)> = spec
                            .headers
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect();
                        let body_bytes = spec
                            .body_json
                            .as_ref()
                            .and_then(|j| serde_json::to_vec(j).ok())
                            .unwrap_or_default();
                        if let Ok((status, resp_headers, raw_body)) = MacosHttpClient::execute(
                            &spec.url,
                            &spec.method,
                            &headers_vec,
                            &body_bytes,
                            15.0,
                        ) {
                            if (job.should_stop)() {
                                return Ok(false);
                            }
                            let wire_resp = ProviderWireResponse {
                                http_status: status,
                                date_header: resp_headers.get("date").cloned(),
                                body_text: String::from_utf8(raw_body.clone()).ok(),
                                body_base64: Some(base64_encode(&raw_body)),
                                ws_text_events: Vec::new(),
                                ws_binary_frames_base64: Vec::new(),
                            };
                            if let Ok(audio_bytes) = parse_provider_response(prov, &wire_resp) {
                                if let Ok(samples) = decode_audio_to_pcm24k_mono(prov, &audio_bytes)
                                {
                                    let _ = pcm_queue.append_pcm_chunk(job.generation, &samples);
                                }
                                let playable = if audio_bytes.starts_with(b"RIFF")
                                    || audio_bytes.starts_with(b"ID3")
                                    || audio_bytes.starts_with(&[0xFF, 0xFB])
                                    || audio_bytes.starts_with(&[0xFF, 0xF3])
                                    || audio_bytes.starts_with(&[0xFF, 0xF2])
                                {
                                    audio_bytes
                                } else if let Ok(samples) =
                                    decode_audio_to_pcm24k_mono(prov, &audio_bytes)
                                {
                                    wrap_pcm16_as_wav(&samples, 24_000)
                                } else {
                                    audio_bytes
                                };
                                if (job.should_stop)() {
                                    return Ok(false);
                                }
                                let completed = MacosAudioPlayer::play_audio_bytes_interruptible_with_started(
                                    &playable,
                                    job.volume,
                                    Duration::from_secs(20),
                                    job.should_stop,
                                    &mut notify_started,
                                )?;
                                return Ok(completed);
                            }
                        }
                    }
                }
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepseek_plays_all_text_and_never_masks_failed_synthesis() {
        let text = "这是一段需要完整朗读的回报。".repeat(30);
        let job = SynthesisJob {
            provider: Some(VoiceProvider::Deepseek),
            voice_id: "tide",
            text: &text,
            rate: 1.0,
            volume: 1.0,
            generation: GenerationId(1),
            api_key: Some("fixture-key"),
            is_isolated: false,
            should_stop: &|| false,
        };
        let mut spoken = String::new();
        let mut played = Vec::new();
        assert_eq!(
            execute_deepseek_job(
                &job,
                |spec| {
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
                |audio| {
                    played.extend(
                        decode_audio_to_pcm24k_mono(VoiceProvider::Deepseek, audio).unwrap(),
                    );
                    Ok(true)
                }
            ),
            Ok(true)
        );
        assert_eq!(spoken, text);
        assert!(!played.is_empty() && played.iter().all(|&s| s == 1200));

        let failure = execute_deepseek_job(
            &job,
            |_| {
                Ok(ProviderWireResponse {
                    http_status: 402,
                    date_header: None,
                    body_text: None,
                    body_base64: None,
                    ws_text_events: vec![],
                    ws_binary_frames_base64: vec![],
                })
            },
            |_| panic!("failed synthesis must not play"),
        );
        assert_eq!(failure, Err("quotaExceeded".into()));
        let interrupted = execute_deepseek_job(
            &job,
            |_| Err("transport".into()),
            |_| panic!("interrupted HTTP must not play"),
        );
        assert_eq!(interrupted, Err("transport".into()));
    }

    #[test]
    fn execute_synthesis_job_does_not_call_on_started_on_immediate_failure_or_pre_cancel() {
        let mut queue = ContinuousPcmQueue::new(GenerationId(1));
        let mut av = AvSpeechEngine::new();

        let cases = [
            (Some(VoiceProvider::Openai), "   ", false),
            (Some(VoiceProvider::Deepseek), "   ", false),
            (None, "   ", false),
            (Some(VoiceProvider::Openai), "Valid text", true),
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
            let res = execute_synthesis_job(&mut queue, &mut av, &job, || {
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
        let handle = spawn_audio_worker(cancel.clone(), cmd_rx, event_tx, key_cache, false).unwrap();

        cmd_tx
            .send(AudioWorkerCommand::PlayPrepared {
                report_id: "rep-fail-1".to_string(),
                speaker: SpeakerIdentity::platform_speaker("codex"),
                provider: Some(VoiceProvider::Openai),
                voice_id: "zh-CN-XiaoxiaoNeural".to_string(),
                spoken_text: "   ".to_string(),
                rate: 1.0,
                volume: 0.0,
                generation: GenerationId(9),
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
            vec![PlaybackTransition::Failed {
                report_id: "rep-fail-1".to_string(),
                generation: GenerationId(9),
                reason_code: "system speech text is empty".to_string(),
            }]
        );
    }
}

pub fn spawn_audio_worker(
    cancel: PlaybackCancellation,
    rx: mpsc::Receiver<AudioWorkerCommand>,
    event_tx: mpsc::Sender<RuntimeEvent>,
    key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    is_isolated: bool,
) -> std::io::Result<JoinHandle<()>> {
    let PlaybackCancellation {
        shutdown,
        audio_cancel_epoch,
        cancelled_reports,
    } = cancel;
    thread::Builder::new()
        .name("sonori-audio-worker".to_string())
        .spawn(move || {
            let mut pcm_queue = ContinuousPcmQueue::new(GenerationId(0));
            let mut av_engine = AvSpeechEngine::new();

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

                        pcm_queue.advance_generation(generation);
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

                        let synth_res =
                            execute_synthesis_job(&mut pcm_queue, &mut av_engine, &job, || {
                                let _ = event_tx.send(RuntimeEvent::PlaybackTransition(
                                    PlaybackTransition::Started {
                                        report_id: report_id.clone(),
                                        generation,
                                    },
                                ));
                            });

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

                        let gen = GenerationId(pcm_queue.current_generation.0.saturating_add(1));
                        pcm_queue.advance_generation(gen);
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
                        let result =
                            execute_synthesis_job(&mut pcm_queue, &mut av_engine, &job, || {});
                        if provider == Some(VoiceProvider::Deepseek) && !should_stop() {
                            let error = result.err().map(|code| {
                                serde_json::from_value(serde_json::Value::String(code))
                                    .unwrap_or(sonori_contract::SpeechErrorCode::Transport)
                            });
                            let _ = event_tx.send(RuntimeEvent::ProviderAuditionFinished {
                                provider: VoiceProvider::Deepseek,
                                error,
                            });
                        }
                    }
                    Ok(AudioWorkerCommand::StopPlayback) => {
                        let next_gen =
                            GenerationId(pcm_queue.current_generation.0.saturating_add(1));
                        pcm_queue.advance_generation(next_gen);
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
