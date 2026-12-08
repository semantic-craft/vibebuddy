mod events;
mod intents;

use crate::bootstrap::StateBootstrap;
use crate::persistence::{SettingsPersister, DEFAULT_PERSIST_DEBOUNCE, MAX_PERSIST_DEFER};
use crate::runtime::AsyncResidentRuntime;
use crate::source_watchers::{SourceRunState, MANAGED_WATCHER_PLATFORMS};
use sonori_contract::{
    GenerationId, HostShellMachine, HostTransition, MobileBroadcastEvent, ProviderConnectionState,
    ShellWindowId, SpeakerIdentity, VoiceProvider, MOBILE_BROADCAST_MAX_QUEUE_LEN,
};
use sonori_domain::{is_platform_id_enabled, CoreState};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

pub(super) const EMBEDDED_HOOK_SCRIPT: &[u8] =
    include_bytes!("../../../../scripts/hooks/sonori-hook.sh");

#[derive(Debug, Clone, Default)]
pub struct DrainedEventFlags {
    pub any: bool,
    pub speaker_paths_probed: bool,
    pub report_or_playback: bool,
    pub source_status: bool,
    pub credentials: bool,
    pub bulletin: bool,
    pub update_state: bool,
    pub relaunch_ready: bool,
    pub settings_only: bool,
    pub mobile_broadcasts: bool,
    pub ingested_speakers: Vec<SpeakerIdentity>,
}

impl DrainedEventFlags {
    pub fn affects_host_state(&self, is_isolated: bool) -> bool {
        self.report_or_playback
            || self.source_status
            || self.credentials
            || self.bulletin
            || self.update_state
            || self.relaunch_ready
            || self.settings_only
            || self.mobile_broadcasts
            || (!is_isolated && self.speaker_paths_probed)
    }
}

pub struct LiveHostSession {
    pub core: CoreState,
    pub machine: HostShellMachine,
    pub provider_states: BTreeMap<VoiceProvider, ProviderConnectionState>,
    pub(super) credential_errors: BTreeMap<VoiceProvider, String>,
    pub source_states: BTreeMap<String, SourceRunState>,
    pub(super) source_errors: BTreeMap<String, String>,
    pub(super) settings_persister: Option<SettingsPersister>,
    pub runtime: AsyncResidentRuntime,
    pub state_json_path: Option<PathBuf>,
    pub last_error: Option<String>,
    pub update_state: sonori_contract::UpdateSnapshotState,
    pub relaunch_requested: bool,
    pub(super) persistence_error: Option<String>,
    pub(super) hook_bind_error: Option<String>,
    pub(super) hook_install_error: Option<String>,
    pub(super) last_capsule_shown: Option<(String, GenerationId)>,
    pub mobile_broadcast_queue: VecDeque<MobileBroadcastEvent>,
    pub(super) mobile_test_counter: u64,
}

impl LiveHostSession {
    pub fn new(
        mut core: CoreState,
        runtime: AsyncResidentRuntime,
        state_json_path: Option<PathBuf>,
    ) -> Self {
        core.ephemeral.local_utc_offset_secs = sonori_macos_sys::local_utc_offset_secs();
        runtime.set_decision_triage_enabled(core.settings.bulletin.decision_triage_enabled);
        let mut machine = HostShellMachine::default();
        machine.step(HostTransition::SetShowMenuBar {
            show: core.settings.playback.show_menu_bar,
        });
        let mut source_states = BTreeMap::new();
        for platform_id in MANAGED_WATCHER_PLATFORMS {
            if runtime.manages_source(platform_id) {
                let state = if is_platform_id_enabled(platform_id, &core.settings.preferences) {
                    SourceRunState::Starting
                } else {
                    SourceRunState::Disabled
                };
                source_states.insert(platform_id.to_string(), state);
            }
        }
        let (channel, eligibility, bundle_path) =
            crate::updater::detect_bundle_environment(runtime.is_isolated());
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x86_64"
        };
        let update_state = sonori_contract::UpdateSnapshotState {
            auto_check_enabled: core.settings.playback.auto_check_updates,
            eligibility,
            channel,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            current_build: sonori_contract::SONORI_BUILD_NUMBER.to_string(),
            current_architecture: arch.to_string(),
            bundle_path,
            phase: sonori_contract::UpdatePhase::Idle,
            last_checked_secs: None,
        };
        let settings_persister = state_json_path.as_ref().map(|p| {
            SettingsPersister::spawn(
                p.clone(),
                DEFAULT_PERSIST_DEBOUNCE,
                MAX_PERSIST_DEFER,
                runtime.event_sender(),
            )
        });
        Self {
            core,
            machine,
            provider_states: BTreeMap::new(),
            credential_errors: BTreeMap::new(),
            source_states,
            source_errors: BTreeMap::new(),
            settings_persister,
            runtime,
            state_json_path,
            last_error: None,
            update_state,
            relaunch_requested: false,
            persistence_error: None,
            hook_bind_error: None,
            hook_install_error: None,
            last_capsule_shown: None,
            mobile_broadcast_queue: VecDeque::new(),
            mobile_test_counter: 0,
        }
    }

    pub fn enqueue_mobile_broadcast(&mut self, event: MobileBroadcastEvent) {
        while self.mobile_broadcast_queue.len() >= MOBILE_BROADCAST_MAX_QUEUE_LEN {
            self.mobile_broadcast_queue.pop_front();
        }
        self.mobile_broadcast_queue.push_back(event);
    }

    pub fn drain_mobile_broadcasts(&mut self) -> Vec<MobileBroadcastEvent> {
        self.mobile_broadcast_queue.drain(..).collect()
    }

    pub fn set_persistence_error(&mut self, error: Option<String>) {
        self.persistence_error = error;
        self.sync_last_error();
    }

    pub fn flush_settings(&mut self) {
        if let Some(ref persister) = self.settings_persister {
            if let Some(res) = persister.flush() {
                self.set_persistence_error(res.err());
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn override_persister_for_test(
        &mut self,
        path: PathBuf,
        debounce: std::time::Duration,
        max_defer: std::time::Duration,
    ) {
        if let Some(mut old) = self.settings_persister.take() {
            let _ = old.shutdown();
        }
        self.state_json_path = Some(path.clone());
        self.settings_persister = Some(SettingsPersister::spawn(
            path,
            debounce,
            max_defer,
            self.runtime.event_sender(),
        ));
    }

    pub fn credential_error(&self, provider: VoiceProvider) -> Option<&str> {
        self.credential_errors.get(&provider).map(String::as_str)
    }

    pub fn clear_credential_error(&mut self, provider: VoiceProvider) {
        self.credential_errors.remove(&provider);
        self.sync_last_error();
    }

    pub(super) fn sync_last_error(&mut self) {
        self.last_error = self
            .hook_bind_error
            .clone()
            .or_else(|| self.hook_install_error.clone())
            .or_else(|| self.source_errors.values().next().cloned())
            .or_else(|| self.persistence_error.clone())
            .or_else(|| self.credential_errors.values().next().cloned());
    }

    pub fn source_state(&self, platform_id: &str) -> Option<&SourceRunState> {
        self.source_states.get(platform_id)
    }

    pub fn default_voice_for_provider(provider: VoiceProvider) -> &'static str {
        match provider {
            VoiceProvider::EdgeTTS => "zh-CN-XiaoxiaoNeural",
            VoiceProvider::Openai => "marin",
            VoiceProvider::Minimax => "female-shaonv",
            VoiceProvider::Qwen => "Cherry",
            VoiceProvider::Doubao => "zh_female_vv_uranus_bigtts",
            VoiceProvider::Gemini => "Kore",
            VoiceProvider::Grok => "Eve",
            VoiceProvider::Mimo => "mimo_default",
            VoiceProvider::Deepseek => "stella",
        }
    }

    pub fn resolve_speaker_voice(
        &self,
        speaker: &SpeakerIdentity,
    ) -> (Option<VoiceProvider>, String) {
        let resolution = self
            .core
            .settings
            .resolve_voice(speaker, "zh-CN-XiaoxiaoNeural");
        StateBootstrap::split_voice_token(&resolution.voice_id)
    }

    pub(super) fn safe_hook_home_dir(&self) -> Option<PathBuf> {
        if self.runtime.is_isolated() {
            self.runtime.data_directory().map(Path::to_path_buf)
        } else {
            self.runtime
                .data_directory()
                .map(Path::to_path_buf)
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        }
    }

    pub fn open_window(&mut self, window: ShellWindowId) {
        self.machine.step(HostTransition::OpenWindow { window });
    }

    pub fn shutdown(&mut self) {
        self.machine.step(HostTransition::CloseAllWindows);
        if let Some(mut p) = self.settings_persister.take() {
            if let Some(res) = p.shutdown() {
                self.set_persistence_error(res.err());
            }
        }
        self.runtime.shutdown();
    }
}

impl Drop for LiveHostSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}
