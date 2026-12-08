#[cfg(test)]
mod tests;

use crate::runtime::{MobileBroadcastSignal, RuntimeEvent};
use sonori_audio::{ProviderWireResponse, ProviderWireSpec};
use sonori_contract::{
    GenerationId, PlaybackTransition, SpeakerIdentity, SpeechErrorCode, VoiceProvider,
    MOBILE_BROADCAST_MAX_RAW_AUDIO_BYTES,
};
use sonori_macos_sys::{
    AvSpeechEngine, MacosAudioPlayer, MacosHttpClient, PlaybackOutcome, SystemVoiceParams,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_CANCELLED_REPORTS: usize = 256;

#[derive(Default)]
struct CancelledReportQueue {
    set: BTreeSet<String>,
    order: VecDeque<String>,
}

/// Bounded thread-safe tracker of skipped report IDs so stale editorial/audio jobs abort cleanly
/// without unbounded resident memory growth.
#[derive(Clone, Default)]
pub struct BoundedCancelledReports {
    inner: Arc<Mutex<CancelledReportQueue>>,
}

impl BoundedCancelledReports {
    pub fn insert(&self, report_id: String) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.set.insert(report_id.clone()) {
            guard.order.push_back(report_id);
            while guard.set.len() > MAX_CANCELLED_REPORTS {
                if let Some(oldest) = guard.order.pop_front() {
                    guard.set.remove(&oldest);
                } else {
                    break;
                }
            }
        }
    }

    pub fn remove(&self, report_id: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.set.remove(report_id) {
            guard.order.retain(|id| id != report_id);
        }
    }

    pub fn contains(&self, report_id: &str) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set
            .contains(report_id)
    }

    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Default)]
pub struct PlaybackCancellation {
    pub shutdown: Arc<AtomicBool>,
    pub audio_cancel_epoch: Arc<AtomicU64>,
    pub cancelled_reports: BoundedCancelledReports,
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
        needs_attention: bool,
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

pub(crate) fn execute_cloud_tts_job<F: Fn() -> bool>(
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

fn wait_interruptible<F: Fn() -> bool>(dur: Duration, should_stop: &F) -> bool {
    let deadline = Instant::now() + dur;
    loop {
        if should_stop() {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(5)));
    }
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
    wire_exec: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
) -> Result<bool, String> {
    execute_synthesis_job_with_transport_and_audio(
        av_engine,
        job,
        |_| on_started(),
        wire_exec,
    )
}

pub fn execute_synthesis_job_with_transport_and_audio<F: Fn() -> bool>(
    av_engine: &mut AvSpeechEngine,
    job: &SynthesisJob<'_, F>,
    mut on_started: impl FnMut(Option<&[u8]>),
    mut wire_exec: impl FnMut(&ProviderWireSpec, &F) -> Result<ProviderWireResponse, String>,
) -> Result<bool, String> {
    if (job.should_stop)() {
        return Ok(false);
    }
    let mut started_sent = false;
    let mut notify_started = |audio_bytes: Option<&[u8]>| {
        if !started_sent && !(job.should_stop)() {
            started_sent = true;
            on_started(audio_bytes);
        }
    };
    if job.is_isolated {
        if !wait_interruptible(Duration::from_millis(60), job.should_stop) {
            return Ok(false);
        }
        notify_started(None);
        if !wait_interruptible(Duration::from_millis(20), job.should_stop) {
            return Ok(false);
        }
        return Ok(!(job.should_stop)());
    }
    if let Some(prov) = job.provider {
        return execute_cloud_tts_job(
            prov,
            job,
            |spec, should_stop| wire_exec(spec, should_stop),
            |audio, rate| {
                let mut notify_chunk_started = || {
                    let bounded = (audio.len() <= MOBILE_BROADCAST_MAX_RAW_AUDIO_BYTES)
                        .then_some(audio);
                    notify_started(bounded);
                };
                match MacosAudioPlayer::play_audio_bytes_interruptible_with_started(
                    audio,
                    rate,
                    job.volume,
                    Duration::from_secs(90),
                    job.should_stop,
                    &mut notify_chunk_started,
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
        .speak_interruptible(&sys_params, job.should_stop, |_| notify_started(None))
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
                        speaker,
                        provider,
                        voice_id,
                        instructions,
                        spoken_text,
                        rate,
                        volume,
                        generation,
                        cancel_epoch,
                        needs_attention,
                    }) => {
                        if shutdown.load(Ordering::SeqCst) {
                            break;
                        }
                        let shutdown_flag = Arc::clone(&shutdown);
                        let cancel_epoch_flag = Arc::clone(&audio_cancel_epoch);
                        let cancelled_flag = cancelled_reports.clone();
                        let cancel_report_id = report_id.clone();
                        let should_stop = move || {
                            shutdown_flag.load(Ordering::SeqCst)
                                || cancel_epoch_flag.load(Ordering::SeqCst) != cancel_epoch
                                || cancelled_flag.contains(&cancel_report_id)
                        };

                        if should_stop() {
                            cancelled_reports.remove(&report_id);
                            continue;
                        }

                        next_audition_gen = next_audition_gen.max(generation.0.saturating_add(1));
                        let api_key = provider.and_then(|p| {
                            key_cache
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .get(&p)
                                .cloned()
                        });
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

                        let synth_res = execute_synthesis_job_with_transport_and_audio(
                            &mut av_engine,
                            &job,
                            |audio_opt| {
                                let _ = event_tx.send(RuntimeEvent::PlaybackTransition(
                                    PlaybackTransition::Started {
                                        report_id: report_id.clone(),
                                        generation,
                                    },
                                ));
                                let audio_raw = audio_opt
                                    .filter(|b| !b.is_empty() && b.len() <= MOBILE_BROADCAST_MAX_RAW_AUDIO_BYTES)
                                    .map(|b| b.to_vec());
                                let _ = event_tx.send(RuntimeEvent::MobileBroadcastReady(Box::new(
                                    MobileBroadcastSignal {
                                        report_id: report_id.clone(),
                                        speaker: speaker.clone(),
                                        spoken_text: spoken_text.clone(),
                                        needs_attention,
                                        audio_raw,
                                    },
                                )));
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
                                } else {
                                    cancelled_reports.remove(&report_id);
                                }
                            }
                            Ok(false) => {
                                cancelled_reports.remove(&report_id);
                            }
                            Err(reason) => {
                                if !should_stop() {
                                    let _ = event_tx.send(RuntimeEvent::PlaybackTransition(
                                        PlaybackTransition::Failed {
                                            report_id,
                                            generation,
                                            reason_code: reason,
                                        },
                                    ));
                                } else {
                                    cancelled_reports.remove(&report_id);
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
                        let api_key = provider.and_then(|p| {
                            key_cache
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .get(&p)
                                .cloned()
                        });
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
