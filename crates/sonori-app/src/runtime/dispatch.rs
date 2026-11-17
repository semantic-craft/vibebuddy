use super::{AsyncResidentRuntime, RuntimeCommand, RuntimeEvent};
use crate::audio_worker::AudioWorkerCommand;
use crate::editorial::{EditorialCommand, VoiceDispatchTarget};
use crate::source_watchers::SourceCoordinatorCommand;
use sonori_contract::{ConversationKey, EditorialRequest, VoiceProvider};
use sonori_macos_sys::{
    FocusPlan, IsolatedSessionFocusBackend, MacosSessionFocusBackend, SessionFocusBackend, WakePipe,
};
use std::os::fd::RawFd;
use std::sync::atomic::Ordering;
use std::thread;

impl AsyncResidentRuntime {
    fn next_cred_gen(&self, provider: VoiceProvider) -> u64 {
        let mut gens = self.cred_gens.lock().unwrap_or_else(|e| e.into_inner());
        let entry = gens.entry(provider).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(1);
        entry.0
    }

    fn rollback_cred_gen(&self, provider: VoiceProvider, expected: u64) {
        let mut gens = self.cred_gens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = gens.get_mut(&provider) {
            if entry.0 == expected {
                entry.0 = entry.1;
            }
        }
    }

    pub fn dispatch(&self, cmd: RuntimeCommand) {
        match cmd {
            RuntimeCommand::SaveProviderSecret {
                provider,
                ref secret,
            } => {
                self.key_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(provider, secret.clone());
                let gen = self.next_cred_gen(provider);
                if self.cred_tx.send((gen, cmd)).is_err() {
                    self.rollback_cred_gen(provider, gen);
                }
            }
            RuntimeCommand::DeleteProviderSecret { provider } => {
                self.key_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&provider);
                let gen = self.next_cred_gen(provider);
                if self.cred_tx.send((gen, cmd)).is_err() {
                    self.rollback_cred_gen(provider, gen);
                }
            }
            RuntimeCommand::RefreshCredentials | RuntimeCommand::RetryProviderCredential { .. } => {
                let _ = self.cred_tx.send((0, cmd));
            }
            RuntimeCommand::SetDecisionTriageEnabled(enabled) => {
                self.set_decision_triage_enabled(enabled);
            }
            RuntimeCommand::SynthesizeAndPlay(payload) => {
                let p = *payload;
                self.cancelled_reports.remove(&p.report_id);
                let cancel_epoch = self.audio_cancel_epoch.load(Ordering::SeqCst);
                let request = Box::new(EditorialRequest {
                    conversation_key: ConversationKey::new(
                        p.speaker.source.clone(),
                        p.speaker.session_id.clone(),
                    ),
                    report_id: p.report_id,
                    speaker: p.speaker,
                    raw_text: p.text,
                    task_context: p.task_context,
                    persona_id: p.persona_id,
                    style_prompt: p.style_prompt,
                    custom_delivery_cue: p.custom_delivery_cue,
                    generation: p.generation,
                    refine_bulletin: false,
                    speak_audio: true,
                    prepared_status: p.prepared_status,
                });
                let _ = self.editorial_tx.send(EditorialCommand::Process {
                    request,
                    summary_provider: p.summary_provider,
                    summary_form: p.summary_form,
                    voice_target: Some(VoiceDispatchTarget {
                        provider: p.provider,
                        voice_id: p.voice_id,
                        instructions: p.instructions,
                        rate: p.rate,
                        volume: p.volume,
                    }),
                    cancel_epoch,
                });
            }
            RuntimeCommand::RunEditorial {
                request,
                summary_provider,
                summary_form,
                voice_target,
            } => {
                self.cancelled_reports.remove(&request.report_id);
                let cancel_epoch = self.audio_cancel_epoch.load(Ordering::SeqCst);
                let _ = self.editorial_tx.send(EditorialCommand::Process {
                    request,
                    summary_provider,
                    summary_form,
                    voice_target,
                    cancel_epoch,
                });
            }
            RuntimeCommand::FocusSession {
                conversation_key,
                locator,
            } => {
                let tx = self.event_tx.clone();
                let isolated = self.is_isolated;
                let _ = thread::Builder::new()
                    .name("sonori-focus-task".to_string())
                    .spawn(move || {
                        let plan = FocusPlan::resolve(&locator);
                        let failure = if isolated {
                            let mut backend = IsolatedSessionFocusBackend::default();
                            backend.execute(&plan)
                        } else {
                            let mut backend = MacosSessionFocusBackend;
                            backend.execute(&plan)
                        };
                        let _ = tx.send(RuntimeEvent::SessionFocusFinished {
                            conversation_key,
                            failure,
                        });
                    });
            }
            RuntimeCommand::AuditionVoice(payload) => {
                let p = *payload;
                let cancel_epoch = self.audio_cancel_epoch.load(Ordering::SeqCst);
                let _ = self.audio_tx.send(AudioWorkerCommand::AuditionVoice {
                    speaker: p.speaker,
                    provider: p.provider,
                    voice_id: p.voice_id,
                    instructions: p.instructions,
                    text: p.text,
                    rate: p.rate,
                    volume: p.volume,
                    cancel_epoch,
                });
            }
            RuntimeCommand::SkipReport { report_id } => {
                self.cancelled_reports.insert(report_id);
            }
            RuntimeCommand::StopPlayback => {
                self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
                let _ = self.audio_tx.send(AudioWorkerCommand::StopPlayback);
            }
            RuntimeCommand::CheckForUpdates => {
                let _ = self
                    .updater_tx
                    .send(crate::updater::UpdaterCommand::CheckForUpdates);
            }
            RuntimeCommand::DownloadUpdate => {
                let _ = self
                    .updater_tx
                    .send(crate::updater::UpdaterCommand::DownloadUpdate);
            }
            RuntimeCommand::InstallUpdateAndRelaunch => {
                let _ = self
                    .updater_tx
                    .send(crate::updater::UpdaterCommand::InstallUpdateAndRelaunch);
            }
            RuntimeCommand::SetAutoCheckUpdates(enabled) => {
                let _ = self
                    .updater_tx
                    .send(crate::updater::UpdaterCommand::SetAutoCheckUpdates(enabled));
            }
            RuntimeCommand::DismissUpdateError => {
                let _ = self
                    .updater_tx
                    .send(crate::updater::UpdaterCommand::DismissUpdateError);
            }
            RuntimeCommand::Shutdown => {
                self.shutdown.store(true, Ordering::SeqCst);
                self.audio_cancel_epoch.fetch_add(1, Ordering::SeqCst);
                let _ = self.cred_tx.send((0, RuntimeCommand::Shutdown));
                let _ = self.editorial_tx.send(EditorialCommand::Shutdown);
                let _ = self.audio_tx.send(AudioWorkerCommand::Shutdown);
                let _ = self.source_coord_tx.send(SourceCoordinatorCommand::Shutdown);
                let _ = self
                    .updater_tx
                    .send(crate::updater::UpdaterCommand::Shutdown);
                if let Some(ref w) = self.hook_waker {
                    w.wake();
                }
            }
        }
    }

    pub fn event_wakeup_fd(&self) -> Option<RawFd> {
        self.event_wake_pipe.as_ref().map(WakePipe::read_raw_fd)
    }

    pub fn drain_events(&self) -> Vec<RuntimeEvent> {
        if let Some(ref pipe) = self.event_wake_pipe {
            pipe.drain();
        }
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            if let RuntimeEvent::CredentialStatusUpdated { provider, .. } = &ev {
                let settled = self
                    .cred_gens
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(provider)
                    .is_none_or(|&(d, a)| d == a);
                if !settled {
                    continue;
                }
            }
            out.push(ev);
        }
        out
    }
}
