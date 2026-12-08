use crate::audio_worker::{AudioWorkerCommand, PlaybackCancellation};
use crate::runtime::{MobileBroadcastSignal, RuntimeEvent};
use crate::voice_locale::resolve_voice_language;
use sonori_audio::{
    build_summary_http_request, is_auto_news_desk_persona, parse_summary_http_response,
    pinned_tier_for_persona, plan_locally, resolve_editorial_plan, resolve_project_name,
    sanitize_spoken_briefing, spoken_sanitize_limits, summary_provider_voice_slot, BroadcastTier,
    BulletinJob, BulletinPipeline, EditorialPlan, SummaryCompletionEnvelope, SummaryJob,
    SummaryOutcome, SummaryPipeline, SummaryTransport,
};
use sonori_contract::{
    compose_style_custom_hint, EditorialRequest, GenerationId, SpeakerIdentity, SummaryForm,
    SummaryProvider, VoiceProvider,
};
use sonori_macos_sys::MacosHttpClient;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

#[derive(Debug, Clone)]
pub struct VoiceDispatchTarget {
    pub provider: Option<VoiceProvider>,
    pub voice_id: String,
    pub instructions: Option<String>,
    pub rate: f32,
    pub volume: f32,
}

#[derive(Debug, Clone)]
pub struct SynthesizeAndPlayPayload {
    pub report_id: String,
    pub speaker: SpeakerIdentity,
    pub provider: Option<VoiceProvider>,
    pub voice_id: String,
    pub instructions: Option<String>,
    pub text: String,
    pub task_context: Option<String>,
    pub persona_id: Option<String>,
    pub style_prompt: String,
    pub custom_delivery_cue: String,
    pub rate: f32,
    pub volume: f32,
    pub generation: GenerationId,
    pub summary_provider: SummaryProvider,
    pub summary_form: SummaryForm,
    pub prepared_status: bool,
}

#[derive(Debug, Clone)]
pub struct AuditionVoicePayload {
    pub speaker: SpeakerIdentity,
    pub provider: Option<VoiceProvider>,
    pub voice_id: String,
    pub instructions: Option<String>,
    pub text: String,
    pub rate: f32,
    pub volume: f32,
}

#[derive(Debug, Clone)]
pub enum EditorialCommand {
    Process {
        request: Box<EditorialRequest>,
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

pub fn resolve_spoken_tts_instructions(
    persona_id: Option<&str>,
    existing: Option<String>,
    tier: BroadcastTier,
) -> Option<String> {
    let uses_tier_voice =
        is_auto_news_desk_persona(persona_id) || pinned_tier_for_persona(persona_id).is_some();
    match existing {
        Some(ext) => {
            if uses_tier_voice
                && (ext.starts_with("补充演绎要求：") || ext.starts_with("补充风格要求："))
            {
                Some(format!("{} {ext}", tier.vocal_instructions()))
            } else {
                Some(ext)
            }
        }
        None => uses_tier_voice.then(|| tier.vocal_instructions().to_string()),
    }
}

pub fn resolve_target_voice_locale(voice_target: Option<&VoiceDispatchTarget>) -> Option<&'static str> {
    voice_target.and_then(|vt| resolve_voice_language(vt.provider, &vt.voice_id))
}

pub struct NewsBroadcastInput<'a> {
    pub report_id: &'a str,
    pub project_name: &'a str,
    pub raw_text: &'a str,
    pub turn_context: Option<&'a str>,
    pub persona_id: Option<&'a str>,
    pub custom_style_hint: &'a str,
    pub triage_plan: Option<&'a EditorialPlan>,
    pub summary_provider: SummaryProvider,
    pub summary_form: SummaryForm,
    pub summary_key: Option<&'a str>,
    pub voice_locale: Option<&'a str>,
    pub is_isolated: bool,
    pub prepared_status: bool,
}

pub fn prepare_news_broadcast_text(
    pipeline: &mut SummaryPipeline,
    input: &NewsBroadcastInput<'_>,
) -> String {
    let plan = input
        .triage_plan
        .cloned()
        .unwrap_or_else(|| plan_locally(input.raw_text, input.turn_context, input.prepared_status));
    let effective_tier = pinned_tier_for_persona(input.persona_id).unwrap_or(plan.tier);
    let (max_sentences, max_chars) =
        spoken_sanitize_limits(input.persona_id, effective_tier, input.summary_form);

    if !input.is_isolated && !input.prepared_status {
        if let Some(key) = input.summary_key.filter(|k| !k.trim().is_empty()) {
            let task_context = plan.pruned_context.clone().unwrap_or_default();
            let resolved_lang = input.voice_locale.unwrap_or("zh-CN").to_string();
            let job = SummaryJob {
                report_id: input.report_id.to_string(),
                speaker_title: input.project_name.to_string(),
                is_opening: false,
                manual_retry: false,
                raw_body: input.raw_text.to_string(),
                task_context,
                persona_prompt: input.custom_style_hint.trim().to_string(),
                persona_id: input.persona_id.map(str::to_string),
                triage_plan: Some(plan),
                reading_mode_original_language: false,
                target_lang: resolved_lang.clone(),
                voice_locale: Some(resolved_lang),
                form: input.summary_form,
                primary_provider: input.summary_provider,
                fallback_provider: None,
                cancelled: false,
            };
            let mut transport = LiveHttpSummaryTransport {
                api_key: key.to_string(),
            };
            if let SummaryOutcome::Ready { text, .. } = pipeline.execute(&job, &mut transport) {
                return sanitize_spoken_briefing(&text, max_sentences, max_chars);
            }
        }
    }
    sanitize_spoken_briefing(input.raw_text, max_sentences, max_chars)
}

pub fn spawn_editorial_worker(
    cancel: PlaybackCancellation,
    rx: mpsc::Receiver<EditorialCommand>,
    audio_tx: mpsc::Sender<AudioWorkerCommand>,
    event_tx: impl Into<crate::runtime::EventSender>,
    key_cache: Arc<Mutex<BTreeMap<VoiceProvider, String>>>,
    decision_triage_enabled: Arc<AtomicBool>,
    is_isolated: bool,
) -> std::io::Result<JoinHandle<()>> {
    let event_tx: crate::runtime::EventSender = event_tx.into();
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
                match rx.recv() {
                    Ok(EditorialCommand::Process {
                        request,
                        summary_provider,
                        summary_form,
                        voice_target,
                        cancel_epoch,
                    }) => {
                        let request = *request;
                        if shutdown.load(Ordering::SeqCst)
                            || audio_cancel_epoch.load(Ordering::SeqCst) != cancel_epoch
                            || cancelled_reports.contains(&request.report_id)
                        {
                            continue;
                        }
                        let project_name = resolve_project_name(&request.speaker);
                        let (resolved, gemini_decision_key) = {
                            let guard = key_cache.lock().unwrap_or_else(|e| e.into_inner());
                            let cred = resolve_effective_summary_credentials(summary_provider, &guard);
                            let gm = guard
                                .get(&VoiceProvider::Gemini)
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty());
                            (cred, gm)
                        };
                        let (effective_provider, summary_key) = match resolved {
                            Some((prov, key)) => (prov, Some(key)),
                            None => (summary_provider, None),
                        };

                        let plan = if request.prepared_status || is_isolated {
                            plan_locally(
                                &request.raw_text,
                                request.task_context.as_deref(),
                                request.prepared_status,
                            )
                        } else {
                            resolve_editorial_plan(
                                &request.raw_text,
                                request.task_context.as_deref(),
                                request.prepared_status,
                                &project_name,
                                decision_triage_enabled.load(Ordering::SeqCst),
                                gemini_decision_key.as_deref(),
                            )
                        };

                        let effective_tier = pinned_tier_for_persona(request.persona_id.as_deref())
                            .unwrap_or(plan.tier);
                        let needs_attention = effective_tier == BroadcastTier::ExecutiveBrief;
                        let combined_style_hint = compose_style_custom_hint(
                            &request.style_prompt,
                            &request.custom_delivery_cue,
                        );
                        let voice_locale = resolve_target_voice_locale(voice_target.as_ref());
                        let target_lang = voice_locale.unwrap_or("zh-CN").to_string();
                        let mut spoken_override = None;
                        if request.refine_bulletin && !request.prepared_status && !is_isolated {
                            if let Some(key) = summary_key.as_deref().filter(|k| !k.trim().is_empty()) {
                                let job = BulletinJob {
                                    report_id: request.report_id.clone(),
                                    project_name: project_name.clone(),
                                    raw_body: request.raw_text.clone(),
                                    task_context: request.task_context.clone(),
                                    persona_id: request.persona_id.clone(),
                                    triage_plan: Some(plan.clone()),
                                    speak_audio: voice_target.is_some(),
                                    target_lang,
                                    form: summary_form,
                                    style_prompt: combined_style_hint.clone(),
                                    provider: effective_provider,
                                };
                                let mut transport = LiveHttpSummaryTransport { api_key: key.to_string() };
                                if let Ok(content) = pipeline.refine(&job, &mut transport) {
                                    spoken_override = Some(
                                        BulletinPipeline::compose_spoken_script_for_persona_and_tier(
                                            &project_name,
                                            &content,
                                            request.persona_id.as_deref(),
                                            effective_tier,
                                            summary_form,
                                        ),
                                    );
                                    let _ = event_tx.send(RuntimeEvent::BulletinRefined {
                                        conversation_key: request.conversation_key.clone(),
                                        report_id: request.report_id.clone(),
                                        generation: request.generation,
                                        content: Box::new(content),
                                    });
                                }
                            }
                        }

                        if let Some(vt) = voice_target {
                            if shutdown.load(Ordering::SeqCst)
                                || audio_cancel_epoch.load(Ordering::SeqCst) != cancel_epoch
                                || cancelled_reports.contains(&request.report_id)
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
                                        persona_id: request.persona_id.as_deref(),
                                        custom_style_hint: &combined_style_hint,
                                        triage_plan: Some(&plan),
                                        summary_provider: effective_provider,
                                        summary_form,
                                        summary_key: summary_key.as_deref(),
                                        voice_locale,
                                        is_isolated,
                                        prepared_status: request.prepared_status,
                                    },
                                )
                            });
                            if shutdown.load(Ordering::SeqCst)
                                || audio_cancel_epoch.load(Ordering::SeqCst) != cancel_epoch
                                || cancelled_reports.contains(&request.report_id)
                            {
                                continue;
                            }
                            let instructions = resolve_spoken_tts_instructions(
                                request.persona_id.as_deref(),
                                vt.instructions,
                                effective_tier,
                            );
                            let _ = audio_tx.send(AudioWorkerCommand::PlayPrepared {
                                report_id: request.report_id,
                                speaker: request.speaker,
                                provider: vt.provider,
                                voice_id: vt.voice_id,
                                instructions,
                                spoken_text,
                                rate: vt.rate,
                                volume: vt.volume,
                                generation: request.generation,
                                cancel_epoch,
                                needs_attention,
                            });
                        } else if !shutdown.load(Ordering::SeqCst)
                            && !cancelled_reports.contains(&request.report_id)
                        {
                            let spoken_text = spoken_override.unwrap_or_else(|| {
                                let (max_sentences, max_chars) = spoken_sanitize_limits(
                                    request.persona_id.as_deref(),
                                    effective_tier,
                                    summary_form,
                                );
                                sanitize_spoken_briefing(&request.raw_text, max_sentences, max_chars)
                            });
                            let _ = event_tx.send(RuntimeEvent::MobileBroadcastReady(Box::new(
                                MobileBroadcastSignal {
                                    report_id: request.report_id,
                                    speaker: request.speaker,
                                    spoken_text,
                                    needs_attention,
                                    audio_raw: None,
                                },
                            )));
                        }
                    }
                    Ok(EditorialCommand::Shutdown) | Err(mpsc::RecvError) => break,
                }
            }
        })
}
