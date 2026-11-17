use sonori_contract::LaunchPolicySnapshot;
use std::path::PathBuf;
use std::time::Duration;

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

fn next_flag_value<'a>(
    flag: &str,
    inline: Option<&'a str>,
    raw: &'a [String],
    idx: &mut usize,
) -> Result<&'a str, String> {
    if let Some(val) = inline {
        return Ok(val);
    }
    *idx += 1;
    raw.get(*idx)
        .map(String::as_str)
        .ok_or_else(|| format!("missing value for {flag}"))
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
            let token = raw[idx].as_str();
            let (flag, inline_val) = match token.split_once('=') {
                Some((f, v)) => (f, Some(v)),
                None => (token, None),
            };
            match flag {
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
                    let val = next_flag_value(flag, inline_val, &raw, &mut idx)?;
                    args.open_lineup_after_secs = Some(
                        val.parse::<f64>()
                            .map_err(|e| format!("invalid --open-lineup-after: {e}"))?,
                    );
                }
                "--qa-lifetime-seconds" => {
                    let val = next_flag_value(flag, inline_val, &raw, &mut idx)?;
                    args.qa_lifetime_seconds = Some(
                        val.parse::<u64>()
                            .map_err(|e| format!("invalid --qa-lifetime-seconds: {e}"))?,
                    );
                }
                "--data-directory" => {
                    let val = next_flag_value(flag, inline_val, &raw, &mut idx)?;
                    args.data_directory = Some(PathBuf::from(val));
                }
                "--hook-port" => {
                    let val = next_flag_value(flag, inline_val, &raw, &mut idx)?;
                    args.hook_port = Some(
                        val.parse::<u16>()
                            .map_err(|e| format!("invalid --hook-port: {e}"))?,
                    );
                }
                "--hook-token-file" => {
                    let val = next_flag_value(flag, inline_val, &raw, &mut idx)?;
                    args.hook_token_file = Some(PathBuf::from(val));
                }
                _ => {}
            }
            idx += 1;
        }
        Ok(args)
    }

    pub fn is_preview(&self) -> bool {
        self.lineup_preview || self.onboarding_preview || self.hook_preview
    }

    pub fn is_isolated(&self) -> bool {
        self.ui_smoke_test || self.installation_check || self.is_preview()
    }

    pub fn hold_duration(&self) -> Option<Duration> {
        let is_preview = self.is_preview();
        match self.qa_lifetime_seconds {
            Some(0) => None,
            Some(secs) => Some(Duration::from_secs(secs)),
            None if is_preview => Some(Duration::from_secs(30 * 60)),
            None => None,
        }
    }

    pub fn runtime_hold_policy(&self) -> Option<RuntimeHoldPolicy> {
        Some(RuntimeHoldPolicy {
            max_hold: self.hold_duration()?,
            orphan_grace: Duration::from_secs(5),
        })
    }

    pub fn launch_policy(&self) -> LaunchPolicySnapshot {
        let hold_duration_seconds = self.hold_duration().map(|d| d.as_secs());
        let should_run_resident_loop = if self.version_json {
            false
        } else if self.ui_smoke_test {
            hold_duration_seconds.is_some()
        } else {
            true
        };
        LaunchPolicySnapshot {
            version_json_only: self.version_json,
            ui_smoke_test: self.ui_smoke_test,
            is_preview: self.is_preview(),
            is_isolated: self.is_isolated(),
            hold_duration_seconds,
            should_run_resident_loop,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_equals_syntax_for_qa_lifetime_seconds_and_computes_launch_policy() {
        let parsed = CliArgs::parse_from([
            "Sonori",
            "--ui-smoke-test",
            "--lineup-preview",
            "--qa-lifetime-seconds=45",
            "--hook-port=19800",
        ])
        .expect("parse equals flags");
        assert_eq!(parsed.qa_lifetime_seconds, Some(45));
        assert_eq!(parsed.hook_port, Some(19800));
        assert_eq!(parsed.hold_duration(), Some(Duration::from_secs(45)));

        let policy = parsed.launch_policy();
        assert!(policy.is_isolated);
        assert!(policy.is_preview);
        assert!(policy.ui_smoke_test);
        assert!(!policy.version_json_only);
        assert_eq!(policy.hold_duration_seconds, Some(45));
        assert!(policy.should_run_resident_loop);

        let one_shot = CliArgs::parse_from(["Sonori", "--ui-smoke-test", "--qa-lifetime-seconds=0"])
            .expect("parse zero lifetime");
        assert!(!one_shot.launch_policy().should_run_resident_loop);
    }
}
