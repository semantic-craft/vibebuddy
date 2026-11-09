use sonori_contract::VoiceProvider;
use std::path::PathBuf;
use std::time::Duration;

pub(crate) const ALL_VOICE_PROVIDERS: [VoiceProvider; 9] = [
    VoiceProvider::EdgeTTS,
    VoiceProvider::Openai,
    VoiceProvider::Qwen,
    VoiceProvider::Doubao,
    VoiceProvider::Gemini,
    VoiceProvider::Grok,
    VoiceProvider::Minimax,
    VoiceProvider::Mimo,
    VoiceProvider::Deepseek,
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CliArgs {
    pub version_json: bool,
    pub ui_smoke_test: bool,
    pub lineup_preview: bool,
    pub onboarding_preview: bool,
    pub hook_preview: bool,
    pub hook_pipeline_fixture: bool,
    pub installation_check: bool,
    pub open_settings: bool,
    pub open_menu_panel: bool,
    pub open_lineup: bool,
    pub open_lineup_after_secs: Option<f64>,
    pub menu_bar_capture: bool,
    pub qa_lifetime_seconds: Option<u64>,
    pub data_directory: Option<PathBuf>,
    pub hook_port: Option<u16>,
    pub hook_token_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeHoldPolicy {
    pub max_hold: Duration,
    pub orphan_grace: Duration,
}

impl CliArgs {
    pub fn parse_from<I, S>(iter: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let raw: Vec<String> = iter.into_iter().map(Into::into).collect();
        let mut args = Self::default();
        let mut idx = 0;
        while idx < raw.len() {
            match raw[idx].as_str() {
                "--version-json" => args.version_json = true,
                "--ui-smoke-test" => args.ui_smoke_test = true,
                "--lineup-preview" => args.lineup_preview = true,
                "--onboarding-preview" => args.onboarding_preview = true,
                "--hook-preview" => args.hook_preview = true,
                "--hook-pipeline_fixture" | "--hook-pipeline-fixture" => {
                    args.hook_pipeline_fixture = true
                }
                "--installation-check" => args.installation_check = true,
                "--open-settings" => args.open_settings = true,
                "--open-menu-panel" => args.open_menu_panel = true,
                "--open-lineup" => args.open_lineup = true,
                "--menu-bar-capture" => args.menu_bar_capture = true,
                "--open-lineup-after" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --open-lineup-after".to_string())?;
                    args.open_lineup_after_secs = Some(
                        val.parse::<f64>()
                            .map_err(|e| format!("invalid --open-lineup-after: {e}"))?,
                    );
                }
                "--qa-lifetime-seconds" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --qa-lifetime-seconds".to_string())?;
                    args.qa_lifetime_seconds = Some(
                        val.parse::<u64>()
                            .map_err(|e| format!("invalid --qa-lifetime-seconds: {e}"))?,
                    );
                }
                "--data-directory" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --data-directory".to_string())?;
                    args.data_directory = Some(PathBuf::from(val));
                }
                "--hook-port" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --hook-port".to_string())?;
                    args.hook_port = Some(
                        val.parse::<u16>()
                            .map_err(|e| format!("invalid --hook-port: {e}"))?,
                    );
                }
                "--hook-token-file" => {
                    idx += 1;
                    let val = raw
                        .get(idx)
                        .ok_or_else(|| "missing value for --hook-token-file".to_string())?;
                    args.hook_token_file = Some(PathBuf::from(val));
                }
                _ => {}
            }
            idx += 1;
        }
        Ok(args)
    }

    pub fn is_isolated(&self) -> bool {
        self.ui_smoke_test || self.installation_check
    }

    pub fn hold_duration(&self) -> Option<Duration> {
        let is_preview = self.lineup_preview || self.onboarding_preview || self.hook_preview;
        match self.qa_lifetime_seconds {
            Some(0) => None,
            Some(secs) => Some(Duration::from_secs(secs)),
            None if is_preview => Some(Duration::from_secs(30 * 60)),
            None => None,
        }
    }

    pub fn runtime_hold_policy(&self) -> Option<RuntimeHoldPolicy> {
        let nominal = self.hold_duration()?;
        let max_hold = if self.ui_smoke_test
            && nominal == Duration::from_secs(30 * 60)
            && std::env::var_os("SONORI_QA_HOLD_FULL").is_none()
        {
            Duration::from_millis(3500)
        } else {
            nominal
        };
        Some(RuntimeHoldPolicy {
            max_hold,
            orphan_grace: Duration::from_secs(5),
        })
    }
}
