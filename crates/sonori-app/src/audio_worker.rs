use crate::runtime::RuntimeEvent;
use sonori_audio::{
    base64_encode, build_provider_request, decode_audio_to_pcm24k_mono, parse_provider_response,
    split_speech_chunks, wrap_pcm16_as_wav, ContinuousPcmQueue, ProviderSynthesisConfig,
    ProviderWireResponse, ProviderWireSpec,
};
use sonori_contract::{GenerationId, PlaybackTransition, SpeakerIdentity, VoiceProvider};
use sonori_macos_sys::{
    AvSpeechEngine, MacosAudioPlayer, MacosHttpClient, SystemSpeechBackend, SystemVoiceParams,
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
) -> Result<bool, String> {
    if (job.should_stop)() {
        return Ok(false);
    }
    if job.provider == Some(VoiceProvider::Deepseek) && !job.is_isolated {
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
                MacosAudioPlayer::play_audio_bytes_interruptible(
                    audio,
                    job.volume,
                    Duration::from_secs(20),
                    job.should_stop,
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
                                let completed = MacosAudioPlayer::play_audio_bytes_interruptible(
                                    &playable,
                                    job.volume,
                                    Duration::from_secs(20),
                                    job.should_stop,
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
    let samples = av_engine.speak(&sys_params, job.generation)?;
    let _ = pcm_queue.append_pcm_chunk(job.generation, &samples);
    if !job.is_isolated {
        if (job.should_stop)() {
            return Ok(false);
        }
        let _ = av_engine.speak_live(&sys_params);
        if (job.should_stop)() {
            av_engine.stop_immediately();
            return Ok(false);
        }
    }
    Ok(true)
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
                        let _ = event_tx.send(RuntimeEvent::PlaybackTransition(
                            PlaybackTransition::Started {
                                report_id: report_id.clone(),
                                generation,
                            },
                        ));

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

                        let synth_res = execute_synthesis_job(&mut pcm_queue, &mut av_engine, &job);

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
                            Ok(false) => {
                                av_engine.stop_immediately();
                            }
                            Err(reason) => {
                                if should_stop() {
                                    av_engine.stop_immediately();
                                } else {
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
                            rate: 1.0,
                            volume: 1.0,
                            generation: gen,
                            api_key: api_key.as_deref(),
                            is_isolated,
                            should_stop: &should_stop,
                        };
                        let result = execute_synthesis_job(&mut pcm_queue, &mut av_engine, &job);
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
                        av_engine.stop_immediately();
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
