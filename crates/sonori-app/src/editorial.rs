use crate::audio_worker::{AudioWorkerCommand, PlaybackCancellation};
use crate::runtime::RuntimeEvent;
use sonori_audio::{
    build_summary_http_request, parse_summary_http_response, resolve_project_name,
    sanitize_spoken_briefing, summary_provider_voice_slot, BulletinJob, BulletinPipeline,
    SummaryCompletionEnvelope, SummaryJob, SummaryLengthValidator, SummaryOutcome, SummaryPipeline,
    SummaryTransport,
};
use sonori_contract::{
    EditorialRequest, SummaryForm, SummaryProvider, VoiceProvider,
};
use sonori_macos_sys::MacosHttpClient;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct VoiceDispatchTarget {
    pub provider: Option<VoiceProvider>,
    pub voice_id: String,
    pub rate: f32,
    pub volume: f32,
}

#[derive(Debug, Clone)]
pub enum EditorialCommand {
    Process {
        request: EditorialRequest,
        summary_provider: SummaryProvider,
        summary_form: SummaryForm,
        voice_target: Option<VoiceDispatchTarget>,
        cancel_epoch: u64,
    },
    Shutdown,
}

pub struct LiveHttpSummaryTransport {
    pub api_key: String,
}

impl SummaryTransport for LiveHttpSummaryTransport {
    fn complete(
        &mut self,
        provider: SummaryProvider,
        prompt: &str,
        _is_rewrite: bool,
    ) -> SummaryCompletionEnvelope {
        let (url, headers, body) = build_summary_http_request(provider, &self.api_key, prompt);
        match MacosHttpClient::execute(&url, "POST", &headers, &body, 20.0) {
            Ok((status, _, raw_body)) => parse_summary_http_response(provider, status, &raw_body),
            Err(_) => SummaryCompletionEnvelope {
                http_status: 500,
                finish_reason: None,
                has_tool_calls: false,
                text: None,
            },
        }
    }
}

pub fn resolve_effective_summary_credentials(
    preferred: SummaryProvider,
    cache: &BTreeMap<VoiceProvider, String>,
) -> Option<(SummaryProvider, String)> {
    let mut candidates = vec![preferred];
    for fallback in [
        SummaryProvider::Openai,
        SummaryProvider::Gemini,
        SummaryProvider::Grok,
        SummaryProvider::Deepseek,
        SummaryProvider::Qwen,
    ] {
        if !candidates.contains(&fallback) {
            candidates.push(fallback);
        }
    }
    for provider in candidates {
        let slot = summary_provider_voice_slot(provider);
        if let Some(secret) = cache.get(&slot).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return Some((provider, secret.to_string()));
        }
    }
    None
}

pub struct NewsBroadcastInput<'a> {
    pub report_id: &'a str,
    pub project_name: &'a str,
    pub raw_text: &'a str,
    pub turn_context: Option<&'a str>,
    pub summary_provider: SummaryProvider,
    pub summary_form: SummaryForm,
    pub summary_key: Option<&'a str>,
    pub is_isolated: bool,
    pub prepared_status: bool,
}

pub fn prepare_news_broadcast_text(
    pipeline: &mut SummaryPipeline,
    input: &NewsBroadcastInput<'_>,
) -> String {
    if !input.is_isolated && !input.prepared_status {
        if let Some(key) = input.summary_key.filter(|k| !k.trim().is_empty()) {
            let task_context = input
                .turn_context
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("单轮会话")
                .to_string();
            let job = SummaryJob {
                report_id: input.report_id.to_string(),
                speaker_title: input.project_name.to_string(),
                is_opening: false,
                manual_retry: false,
                raw_body: input.raw_text.to_string(),
                task_context,
                persona_prompt: String::new(),
                reading_mode_original_language: false,
                target_lang: "zh-CN".to_string(),
                voice_locale: Some("zh-CN".to_string()),
                form: input.summary_form,
                primary_provider: input.summary_provider,
                fallback_provider: None,
                cancelled: false,
            };
            let mut transport = LiveHttpSummaryTransport {
                api_key: key.to_string(),
            };
            if let SummaryOutcome::Ready { text, .. } = pipeline.execute(&job, &mut transport) {
                return sanitize_spoken_briefing(
                    &text,
                    SummaryLengthValidator::MAX_NEWS_SENTENCES,
                    260,
                );
            }
        }
    }
    sanitize_spoken_briefing(
        input.raw_text,
        SummaryLengthValidator::MAX_NEWS_SENTENCES,
        240,
    )
}

pub fn spawn_editorial_worker(
    cancel: PlaybackCancellation,
    rx: mpsc::Receiver<EditorialCommand>,
    audio_tx: mpsc::Sender<AudioWorkerCommand>,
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
        .name("sonori-editorial-worker".to_string())
        .spawn(move || {
            let mut pipeline = BulletinPipeline::default();
            while !shutdown.load(Ordering::SeqCst) {
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(EditorialCommand::Process {
                        request,
                        summary_provider,
                        summary_form,
                        voice_target,
                        cancel_epoch,
                    }) => {
                        if shutdown.load(Ordering::SeqCst)
                            || audio_cancel_epoch.load(Ordering::SeqCst) != cancel_epoch
                            || cancelled_reports.lock().unwrap().contains(&request.report_id)
                        {
                            continue;
                        }
                        let project_name = resolve_project_name(&request.speaker);
                        let resolved = {
                            let guard = key_cache.lock().unwrap();
                            resolve_effective_summary_credentials(summary_provider, &guard)
                        };
                        let (effective_provider, summary_key) = match resolved {
                            Some((prov, key)) => (prov, Some(key)),
                            None => (summary_provider, None),
                        };
                        let mut spoken_override = None;

                        if request.refine_bulletin && !request.prepared_status && !is_isolated {
                            if let Some(key) = summary_key.as_deref().filter(|k| !k.trim().is_empty()) {
                                let job = BulletinJob {
                                    report_id: request.report_id.clone(),
                                    project_name: project_name.clone(),
                                    raw_body: request.raw_text.clone(),
                                    task_context: request.task_context.clone(),
                                    target_lang: "zh-CN".to_string(),
                                    form: summary_form,
                                    style_preset: request.style_preset,
                                    style_prompt: request.style_prompt.clone(),
                                    provider: effective_provider,
                                };
                                let mut transport = LiveHttpSummaryTransport { api_key: key.to_string() };
                                if let Ok(content) = pipeline.refine(&job, &mut transport) {
                                    spoken_override = Some(sanitize_spoken_briefing(
                                        &content.lead,
                                        SummaryLengthValidator::MAX_NEWS_SENTENCES,
                                        240,
                                    ));
                                    let _ = event_tx.send(RuntimeEvent::BulletinRefined {
                                        conversation_key: request.conversation_key.clone(),
                                        report_id: request.report_id.clone(),
                                        generation: request.generation,
                                        content,
                                    });
                                }
                            }
                        }

                        if let Some(vt) = voice_target {
                            if shutdown.load(Ordering::SeqCst)
                                || audio_cancel_epoch.load(Ordering::SeqCst) != cancel_epoch
                                || cancelled_reports.lock().unwrap().contains(&request.report_id)
                            {
                                continue;
                            }
                            let spoken_text = spoken_override.unwrap_or_else(|| {
                                prepare_news_broadcast_text(
                                    &mut pipeline.spoken_summary,
                                    &NewsBroadcastInput {
                                        report_id: &request.report_id,
                                        project_name: &project_name,
                                        raw_text: &request.raw_text,
                                        turn_context: request.task_context.as_deref(),
                                        summary_provider: effective_provider,
                                        summary_form,
                                        summary_key: summary_key.as_deref(),
                                        is_isolated,
                                        prepared_status: request.prepared_status,
                                    },
                                )
                            });
                            if shutdown.load(Ordering::SeqCst)
                                || audio_cancel_epoch.load(Ordering::SeqCst) != cancel_epoch
                                || cancelled_reports.lock().unwrap().contains(&request.report_id)
                            {
                                continue;
                            }
                            let _ = audio_tx.send(AudioWorkerCommand::PlayPrepared {
                                report_id: request.report_id,
                                speaker: request.speaker,
                                provider: vt.provider,
                                voice_id: vt.voice_id,
                                spoken_text,
                                rate: vt.rate,
                                volume: vt.volume,
                                generation: request.generation,
                                cancel_epoch,
                            });
                        }
                    }
                    Ok(EditorialCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        })
}
