use sonori_contract::{
    DomainEffect, FailureNoticeReason, GenerationId, PlaybackTransition, SpeechErrorCode,
    VoiceProvider,
};
use sonori_macos_sys::{SystemSpeechBackend, SystemVoiceParams};

use crate::codec::{
    decode_audio_to_pcm24k_mono, drop_id3v2, split_speech_chunks, SpeechSynthesisError,
    JOINED_MAX_AUDIO_BYTES, NORMAL_SYNTHESIS_MAX_CONCURRENCY,
};
use crate::notices::spoken_failure_notice;
use crate::providers::edge::EdgeSecMsGecClock;
use crate::providers::wire::{build_provider_request, ProviderSynthesisConfig};
use crate::providers::wire_parse::parse_provider_response;
use crate::queue::{ContinuousPcmQueue, QueuePlaybackState};

pub use crate::session_pool::*;

pub struct PlaybackSessionMachine<B: SystemSpeechBackend> {
    pub queue: ContinuousPcmQueue,
    pub session_pool: ProviderSessionPool,
    pub edge_clock: EdgeSecMsGecClock,
    pub system_backend: B,
    pub client_now_unix_secs: f64,
}

impl<B: SystemSpeechBackend> PlaybackSessionMachine<B> {
    pub fn new(initial_generation: GenerationId, system_backend: B) -> Self {
        Self {
            queue: ContinuousPcmQueue::new(initial_generation),
            session_pool: ProviderSessionPool::new(),
            edge_clock: EdgeSecMsGecClock::new(),
            system_backend,
            client_now_unix_secs: 1_794_103_200.0,
        }
    }

    fn run_candidate_chunks(
        &mut self,
        generation: GenerationId,
        chunks: &[String],
        provider: VoiceProvider,
        voice_id: &str,
        api_key: Option<&str>,
        ctx: &SpeakerVoiceContext,
        stage: FallbackStage,
        concurrency_limit: usize,
        transport: &mut dyn SpeechTransport,
        chunks_synthesized: &mut usize,
        pcm_samples_queued: &mut usize,
    ) -> Result<(), SpeechSynthesisError> {
        let origin = ProviderSessionPool::origin_for(provider, ctx.qwen_endpoint.as_ref());
        self.session_pool.ensure_session(provider, &origin, api_key);

        let mut total_joined_bytes = 0usize;
        for (chunk_idx, chunk_text) in chunks.iter().enumerate() {
            if ctx.cancelled_at_chunk == Some(chunk_idx) {
                self.queue.advance_generation(GenerationId(generation.0 + 1));
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Cancelled,
                    "utterance superseded mid-synthesis",
                ));
            }
            if self.queue.current_generation != generation {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Cancelled,
                    "generation superseded",
                ));
            }

            let cfg = ProviderSynthesisConfig {
                provider,
                voice_id: voice_id.to_string(),
                text: chunk_text.clone(),
                api_key: api_key.map(str::to_string),
                target_language: ctx.target_language.clone(),
                catalog_voice_language: ctx.catalog_voice_language.clone(),
                model: ctx.model.clone(),
                instructions: ctx.instructions.clone(),
                speed: ctx.speed,
                pitch_steps: ctx.pitch_steps,
                volume_percent: ctx.volume_percent,
                qwen_endpoint: ctx.qwen_endpoint.clone(),
                request_id: Some(format!("gen-{}-chunk-{chunk_idx}", generation.0)),
                edge_now_unix_secs: Some(self.client_now_unix_secs),
                edge_clock_skew_secs: Some(self.edge_clock.skew_secs),
            };
            let spec = build_provider_request(&cfg)?;
            let wire_resp =
                transport.synthesize_chunk(stage, chunk_idx, concurrency_limit, &spec)?;
            let raw_audio = parse_provider_response(provider, &wire_resp)?;

            let normalized_audio: &[u8] = if chunk_idx > 0 && provider != VoiceProvider::Gemini {
                drop_id3v2(&raw_audio)
            } else {
                &raw_audio
            };
            total_joined_bytes = total_joined_bytes.saturating_add(normalized_audio.len());
            if total_joined_bytes > JOINED_MAX_AUDIO_BYTES {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::ExcessiveAudio,
                    "joined audio exceeds 32MB utterance limit",
                ));
            }

            let pcm_samples = decode_audio_to_pcm24k_mono(provider, normalized_audio)?;
            if !self.queue.append_pcm_chunk(generation, &pcm_samples) {
                return Err(SpeechSynthesisError::new(
                    SpeechErrorCode::Cancelled,
                    "generation changed before chunk append",
                ));
            }
            *chunks_synthesized += 1;
            *pcm_samples_queued += pcm_samples.len();

            if chunk_idx == 0
                && (ctx.pull_first_chunk_immediately || chunks.len() > 1)
                && self.queue.state == QueuePlaybackState::Playing
            {
                let mut first_frame = [0i16; 8];
                let _ = self.queue.pull_samples(&mut first_frame);
            }
        }
        Ok(())
    }

    pub fn execute_effect(
        &mut self,
        effect: &DomainEffect,
        ctx: &SpeakerVoiceContext,
        transport: &mut dyn SpeechTransport,
    ) -> PlaybackSessionOutcome {
        match effect {
            DomainEffect::PersistSettingsOnly
            | DomainEffect::PrepareEditorial(_)
            | DomainEffect::FocusSession { .. } => PlaybackSessionOutcome::empty(),
            DomainEffect::SpeakFailureNotice {
                report_id,
                speaker: _,
                reason,
            } => {
                let gen = self.queue.current_generation;
                let reason_code = match reason {
                    FailureNoticeReason::SummaryOrTranslation => "summaryOrTranslation",
                    FailureNoticeReason::LanguageOrVoice => "languageOrVoice",
                    FailureNoticeReason::TooLong => "tooLong",
                };
                let Some(notice_text) = spoken_failure_notice(
                    *reason,
                    &ctx.speaker_title,
                    Some(&ctx.target_language),
                    ctx.is_opening,
                ) else {
                    return PlaybackSessionOutcome {
                        transitions: vec![PlaybackTransition::Failed {
                            report_id: report_id.clone(),
                            generation: gen,
                            reason_code: reason_code.into(),
                        }],
                        final_stage: None,
                        error_code: None,
                        chunks_synthesized: 0,
                        pcm_samples_queued: 0,
                        max_concurrency_used: 0,
                        edge_clock_recalibrated: false,
                        used_edge_fallback: false,
                        used_system_voice_fallback: false,
                        showed_capsule: false,
                    };
                };

                let mut chunks_synthesized = 0;
                let mut pcm_samples_queued = 0;
                let notice_chunks = vec![notice_text];
                let res = self.run_candidate_chunks(
                    gen,
                    &notice_chunks,
                    ctx.provider,
                    &ctx.voice_id,
                    ctx.api_key.as_deref(),
                    ctx,
                    FallbackStage::FailureNotice,
                    1,
                    transport,
                    &mut chunks_synthesized,
                    &mut pcm_samples_queued,
                );
                let error_code = res.err().map(|e| e.code);
                PlaybackSessionOutcome {
                    transitions: vec![PlaybackTransition::Failed {
                        report_id: report_id.clone(),
                        generation: gen,
                        reason_code: reason_code.into(),
                    }],
                    final_stage: Some(FallbackStage::FailureNotice),
                    error_code,
                    chunks_synthesized,
                    pcm_samples_queued,
                    max_concurrency_used: 1,
                    edge_clock_recalibrated: false,
                    used_edge_fallback: false,
                    used_system_voice_fallback: false,
                    showed_capsule: false,
                }
            }
            DomainEffect::SynthesizeAndSpeak {
                report_id,
                speaker: _,
                text,
                task_context: _,
                generation,
            } => {
                if *generation < self.queue.current_generation {
                    return PlaybackSessionOutcome::cancelled(None, 0, 0, 0, false, false);
                }
                if *generation > self.queue.current_generation
                    || self.queue.chunks_appended_in_current_job > 0
                {
                    self.queue.advance_generation(*generation);
                    self.system_backend.stop_immediately();
                }

                let chunks = match split_speech_chunks(text) {
                    Ok(c) => c,
                    Err(err) => {
                        return PlaybackSessionOutcome {
                            transitions: vec![PlaybackTransition::Failed {
                                report_id: report_id.clone(),
                                generation: *generation,
                                reason_code: err.code.as_str().into(),
                            }],
                            final_stage: None,
                            error_code: Some(err.code),
                            chunks_synthesized: 0,
                            pcm_samples_queued: 0,
                            max_concurrency_used: 0,
                            edge_clock_recalibrated: false,
                            used_edge_fallback: false,
                            used_system_voice_fallback: false,
                            showed_capsule: false,
                        };
                    }
                };

                let mut chunks_synthesized = 0usize;
                let mut pcm_samples_queued = 0usize;
                let primary_concurrency = if chunks.len() > 1 {
                    NORMAL_SYNTHESIS_MAX_CONCURRENCY
                } else {
                    1
                };
                let mut max_concurrency_used = primary_concurrency;
                let mut edge_clock_recalibrated = false;
                let mut used_edge_fallback = false;
                let used_system_voice_fallback = false;

                let primary_res = self.run_candidate_chunks(
                    *generation,
                    &chunks,
                    ctx.provider,
                    &ctx.voice_id,
                    ctx.api_key.as_deref(),
                    ctx,
                    FallbackStage::Primary,
                    primary_concurrency,
                    transport,
                    &mut chunks_synthesized,
                    &mut pcm_samples_queued,
                );

                let mut current_err = match primary_res {
                    Ok(()) => {
                        return PlaybackSessionOutcome::success(
                            report_id,
                            *generation,
                            FallbackStage::Primary,
                            chunks_synthesized,
                            pcm_samples_queued,
                            max_concurrency_used,
                            edge_clock_recalibrated,
                            used_edge_fallback,
                            used_system_voice_fallback,
                            !self.queue.gate.dnd_blocked,
                        );
                    }
                    Err(err) => err,
                };

                if current_err.code == SpeechErrorCode::Cancelled {
                    return PlaybackSessionOutcome::cancelled(
                        Some(FallbackStage::Primary),
                        chunks_synthesized,
                        pcm_samples_queued,
                        max_concurrency_used,
                        edge_clock_recalibrated,
                        used_edge_fallback,
                    );
                }

                if self.queue.emitted_any_frame_in_current_job {
                    return PlaybackSessionOutcome::interrupted(
                        report_id,
                        *generation,
                        FallbackStage::Primary,
                        chunks_synthesized,
                        pcm_samples_queued,
                        max_concurrency_used,
                        edge_clock_recalibrated,
                        false,
                        !self.queue.gate.dnd_blocked,
                    );
                }

                let should_retry_primary = if ctx.provider == VoiceProvider::EdgeTTS
                    && current_err.http_status == Some(403)
                {
                    if let Some(date_hdr) = current_err.response_date_header.as_deref() {
                        if self
                            .edge_clock
                            .apply_server_date_header(date_hdr, self.client_now_unix_secs)
                        {
                            edge_clock_recalibrated = true;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    current_err.code == SpeechErrorCode::RateLimited
                };

                if should_retry_primary {
                    max_concurrency_used = 1;
                    match self.run_candidate_chunks(
                        *generation,
                        &chunks,
                        ctx.provider,
                        &ctx.voice_id,
                        ctx.api_key.as_deref(),
                        ctx,
                        FallbackStage::PrimaryRetry,
                        1,
                        transport,
                        &mut chunks_synthesized,
                        &mut pcm_samples_queued,
                    ) {
                        Ok(()) => {
                            return PlaybackSessionOutcome::success(
                                report_id,
                                *generation,
                                FallbackStage::PrimaryRetry,
                                chunks_synthesized,
                                pcm_samples_queued,
                                max_concurrency_used,
                                edge_clock_recalibrated,
                                false,
                                false,
                                !self.queue.gate.dnd_blocked,
                            );
                        }
                        Err(retry_err) => {
                            current_err = retry_err;
                            if current_err.code == SpeechErrorCode::Cancelled {
                                return PlaybackSessionOutcome::cancelled(
                                    Some(FallbackStage::PrimaryRetry),
                                    chunks_synthesized,
                                    pcm_samples_queued,
                                    max_concurrency_used,
                                    edge_clock_recalibrated,
                                    false,
                                );
                            }
                            if self.queue.emitted_any_frame_in_current_job {
                                return PlaybackSessionOutcome::interrupted(
                                    report_id,
                                    *generation,
                                    FallbackStage::PrimaryRetry,
                                    chunks_synthesized,
                                    pcm_samples_queued,
                                    max_concurrency_used,
                                    edge_clock_recalibrated,
                                    false,
                                    !self.queue.gate.dnd_blocked,
                                );
                            }
                        }
                    }
                }

                if ctx.allows_fallback && ctx.provider != VoiceProvider::EdgeTTS {
                    used_edge_fallback = true;
                    max_concurrency_used = 1;
                    let edge_voice = edge_fallback_voice_for_language(&ctx.target_language);
                    match self.run_candidate_chunks(
                        *generation,
                        &chunks,
                        VoiceProvider::EdgeTTS,
                        edge_voice,
                        None,
                        ctx,
                        FallbackStage::EdgeFallback,
                        1,
                        transport,
                        &mut chunks_synthesized,
                        &mut pcm_samples_queued,
                    ) {
                        Ok(()) => {
                            return PlaybackSessionOutcome::success(
                                report_id,
                                *generation,
                                FallbackStage::EdgeFallback,
                                chunks_synthesized,
                                pcm_samples_queued,
                                max_concurrency_used,
                                edge_clock_recalibrated,
                                true,
                                false,
                                !self.queue.gate.dnd_blocked,
                            );
                        }
                        Err(edge_err) => {
                            current_err = edge_err;
                            if current_err.code == SpeechErrorCode::Cancelled {
                                return PlaybackSessionOutcome::cancelled(
                                    Some(FallbackStage::EdgeFallback),
                                    chunks_synthesized,
                                    pcm_samples_queued,
                                    max_concurrency_used,
                                    edge_clock_recalibrated,
                                    true,
                                );
                            }
                            if self.queue.emitted_any_frame_in_current_job {
                                return PlaybackSessionOutcome::interrupted(
                                    report_id,
                                    *generation,
                                    FallbackStage::EdgeFallback,
                                    chunks_synthesized,
                                    pcm_samples_queued,
                                    max_concurrency_used,
                                    edge_clock_recalibrated,
                                    true,
                                    !self.queue.gate.dnd_blocked,
                                );
                            }
                        }
                    }
                }

                if ctx.allows_fallback || ctx.provider == VoiceProvider::EdgeTTS {
                    max_concurrency_used = 1;
                    if let Ok(sys_params) = SystemVoiceParams::build(
                        &ctx.target_language,
                        text,
                        ctx.speed,
                        ctx.pitch_steps,
                        ctx.volume_percent,
                    ) {
                        if let Ok(sys_pcm) = self.system_backend.speak(&sys_params, *generation) {
                            if self.queue.append_pcm_chunk(*generation, &sys_pcm) {
                                chunks_synthesized += sys_params.chunks.len();
                                pcm_samples_queued += sys_pcm.len();
                                return PlaybackSessionOutcome::success(
                                    report_id,
                                    *generation,
                                    FallbackStage::SystemVoice,
                                    chunks_synthesized,
                                    pcm_samples_queued,
                                    max_concurrency_used,
                                    edge_clock_recalibrated,
                                    used_edge_fallback,
                                    true,
                                    !self.queue.gate.dnd_blocked,
                                );
                            }
                        }
                    }
                }

                PlaybackSessionOutcome {
                    transitions: vec![PlaybackTransition::Failed {
                        report_id: report_id.clone(),
                        generation: *generation,
                        reason_code: current_err.code.as_str().into(),
                    }],
                    final_stage: Some(if used_edge_fallback {
                        FallbackStage::EdgeFallback
                    } else {
                        FallbackStage::Primary
                    }),
                    error_code: Some(current_err.code),
                    chunks_synthesized,
                    pcm_samples_queued,
                    max_concurrency_used,
                    edge_clock_recalibrated,
                    used_edge_fallback,
                    used_system_voice_fallback,
                    showed_capsule: false,
                }
            }
        }
    }
}
