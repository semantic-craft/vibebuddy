use sonori_contract::{JumpFailureReason, SessionLocator};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusStep {
    HerdrPane { pane_id: String, socket_path: Option<String> },
    TmuxPane { pane_id: String },
    OpenDeepLink { url: String, bundle_id: String },
    OpenWorkspaceFolder { bundle_id: String, cwd: String },
    ActivateAppWindow { bundle_id: Option<String>, tty_device: Option<String>, title_hint: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FocusPlan {
    pub steps: Vec<FocusStep>,
}

fn infer_bundle_from_term_program(term: &str) -> Option<&'static str> {
    match term.trim().to_ascii_lowercase().as_str() {
        "ghostty" => Some("com.mitchellh.ghostty"),
        "iterm.app" | "iterm2" => Some("com.googlecode.iterm2"),
        "apple_terminal" | "terminal" => Some("com.apple.Terminal"),
        "wezterm" => Some("com.github.wez.wezterm"),
        "warpterminal" | "warp" => Some("dev.warp.Warp-Stable"),
        "vscode" => Some("com.microsoft.VSCode"),
        "zed" => Some("dev.zed.Zed"),
        "cmux" => Some("com.cmuxterm.app"),
        _ => None,
    }
}

fn cwd_basename(cwd: Option<&str>) -> Option<String> {
    cwd.and_then(|p| p.rsplit('/').find(|s| !s.is_empty())).map(str::to_string)
}

pub fn is_valid_tty_device(tty: &str) -> bool {
    let Some(rest) = tty.strip_prefix("/dev/tty") else {
        return false;
    };
    !rest.is_empty() && rest.len() <= 32 && rest.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub fn is_valid_thread_id(tid: &str) -> bool {
    !tid.is_empty()
        && tid.len() <= 128
        && !tid.starts_with('.')
        && !tid.contains("..")
        && tid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn escape_applescript_string(s: &str) -> Option<String> {
    if s.chars().any(|c| c.is_control()) {
        return None;
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
    out.push('"');
    Some(out)
}

impl FocusPlan {
    pub fn resolve(locator: &SessionLocator) -> Self {
        let mut steps = Vec::new();
        let resolved_bundle = locator.host_bundle_id.clone().or_else(|| {
            locator.term_program.as_deref().and_then(infer_bundle_from_term_program).map(str::to_string)
        });
        let title_hint = cwd_basename(locator.cwd.as_deref());
        let valid_tty = locator
            .tty_device
            .as_deref()
            .filter(|t| is_valid_tty_device(t))
            .map(str::to_string);

        if let Some(pane) = locator.herdr_pane_id.as_ref().filter(|s| !s.is_empty()) {
            steps.push(FocusStep::HerdrPane {
                pane_id: pane.clone(),
                socket_path: locator.herdr_socket_path.clone(),
            });
            if resolved_bundle.is_some() || valid_tty.is_some() {
                steps.push(FocusStep::ActivateAppWindow {
                    bundle_id: resolved_bundle,
                    tty_device: valid_tty,
                    title_hint,
                });
            }
            return Self { steps };
        }

        if let Some(tmux_pane) = locator.tmux_pane_id.as_ref().filter(|s| !s.is_empty()) {
            steps.push(FocusStep::TmuxPane { pane_id: tmux_pane.clone() });
        }

        if valid_tty.is_some() || resolved_bundle.is_some() {
            let is_ide = matches!(
                resolved_bundle.as_deref(),
                Some("com.google.antigravity" | "com.microsoft.VSCode" | "dev.zed.Zed")
            );
            if is_ide {
                if let (Some(b), Some(c)) = (resolved_bundle.clone(), locator.cwd.clone()) {
                    steps.push(FocusStep::OpenWorkspaceFolder { bundle_id: b, cwd: c });
                }
            }
            steps.push(FocusStep::ActivateAppWindow {
                bundle_id: resolved_bundle,
                tty_device: valid_tty,
                title_hint,
            });
            return Self { steps };
        }

        match locator.conversation_key.platform.as_str() {
            "codex" => {
                if let Some(tid) = locator.thread_id.as_deref().filter(|s| is_valid_thread_id(s)) {
                    steps.push(FocusStep::OpenDeepLink {
                        url: format!("codex://threads/{tid}"),
                        bundle_id: "com.openai.codex".to_string(),
                    });
                }
                steps.push(FocusStep::ActivateAppWindow {
                    bundle_id: Some("com.apple.Terminal".to_string()),
                    tty_device: None,
                    title_hint,
                });
            }
            "antigravity" => {
                if let Some(cwd) = &locator.cwd {
                    steps.push(FocusStep::OpenWorkspaceFolder {
                        bundle_id: "com.google.antigravity".to_string(),
                        cwd: cwd.clone(),
                    });
                }
                steps.push(FocusStep::ActivateAppWindow {
                    bundle_id: Some("com.google.antigravity".to_string()),
                    tty_device: None,
                    title_hint,
                });
            }
            "grok-bot" => steps.push(FocusStep::ActivateAppWindow {
                bundle_id: Some("com.anysphere.sand".to_string()),
                tty_device: None,
                title_hint: Some(locator.conversation_key.session_key.clone()),
            }),
            _ => steps.push(FocusStep::ActivateAppWindow { bundle_id: None, tty_device: None, title_hint }),
        }
        Self { steps }
    }
}

pub trait SessionFocusBackend: Send {
    fn execute(&mut self, plan: &FocusPlan) -> Option<JumpFailureReason>;
}

#[derive(Debug, Default)]
pub struct IsolatedSessionFocusBackend {
    pub executed_plans: Vec<FocusPlan>,
}

impl SessionFocusBackend for IsolatedSessionFocusBackend {
    fn execute(&mut self, plan: &FocusPlan) -> Option<JumpFailureReason> {
        self.executed_plans.push(plan.clone());
        None
    }
}

#[derive(Debug, Default)]
pub struct MacosSessionFocusBackend;

fn run_bounded(mut cmd: Command, timeout: Duration) -> bool {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else { return false };
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

fn find_cli_binary(name: &str) -> Option<String> {
    let home_bin = std::env::var_os("HOME")
        .map(|h| format!("{}/.local/bin/{name}", h.to_string_lossy()))
        .unwrap_or_default();
    let brew = format!("/opt/homebrew/bin/{name}");
    let local = format!("/usr/local/bin/{name}");
    let sys = format!("/usr/bin/{name}");
    let found = [brew.as_str(), local.as_str(), home_bin.as_str(), sys.as_str()]
        .into_iter()
        .find(|cand| !cand.is_empty() && Path::new(cand).is_file())
        .map(str::to_string);
    found
}

fn build_focus_terminal_applescript(bundle_id: Option<&str>, tty: &str) -> Option<String> {
    if !is_valid_tty_device(tty) {
        return None;
    }
    let tty_lit = escape_applescript_string(tty)?;
    match bundle_id {
        Some("com.googlecode.iterm2") => Some(format!(
            "tell application id \"com.googlecode.iterm2\"\nactivate\nrepeat with w in windows\nrepeat with t in tabs of w\nrepeat with s in sessions of t\nif tty of s is {tty_lit} then\nselect t\nselect s\nset index of w to 1\nreturn\nend if\nend repeat\nend repeat\nend repeat\nend tell"
        )),
        Some("com.apple.Terminal") => Some(format!(
            "tell application id \"com.apple.Terminal\"\nactivate\nrepeat with w in windows\nrepeat with t in tabs of w\nif tty of t is {tty_lit} then\nset selected tab of w to t\nset index of w to 1\nreturn\nend if\nend repeat\nend repeat\nend tell"
        )),
        _ => None,
    }
}

fn focus_terminal_tty(bundle_id: Option<&str>, tty: &str) -> bool {
    let Some(script) = build_focus_terminal_applescript(bundle_id, tty) else {
        return false;
    };
    let mut cmd = Command::new("/usr/bin/osascript");
    cmd.args(["-e", &script]);
    run_bounded(cmd, Duration::from_millis(900))
}

impl SessionFocusBackend for MacosSessionFocusBackend {
    fn execute(&mut self, plan: &FocusPlan) -> Option<JumpFailureReason> {
        let mut any_succeeded = false;
        let mut saw_closed_pane = false;
        for step in &plan.steps {
            match step {
                FocusStep::HerdrPane { pane_id, socket_path } => {
                    if let Some(bin) = find_cli_binary("herdr") {
                        let mut cmd = Command::new(bin);
                        cmd.args(["agent", "focus", "--", pane_id]);
                        if let Some(sock) = socket_path {
                            cmd.env("HERDR_SOCKET_PATH", sock);
                        }
                        if run_bounded(cmd, Duration::from_millis(1200)) {
                            any_succeeded = true;
                        } else {
                            saw_closed_pane = true;
                        }
                    }
                }
                FocusStep::TmuxPane { pane_id } => {
                    if let Some(bin) = find_cli_binary("tmux") {
                        let mut cmd = Command::new(bin);
                        cmd.args(["select-window", "-t", pane_id, ";", "select-pane", "-t", pane_id]);
                        if run_bounded(cmd, Duration::from_millis(900)) {
                            any_succeeded = true;
                        }
                    }
                }
                FocusStep::OpenDeepLink { url, .. } => {
                    if url.strip_prefix("codex://threads/").is_some_and(is_valid_thread_id) {
                        let mut open_cmd = Command::new("/usr/bin/open");
                        open_cmd.arg(url);
                        if run_bounded(open_cmd, Duration::from_millis(900)) {
                            return None;
                        }
                    }
                }
                FocusStep::OpenWorkspaceFolder { bundle_id, cwd } => {
                    if Path::new(cwd).is_dir() {
                        let mut cmd = Command::new("/usr/bin/open");
                        cmd.args(["-b", bundle_id, cwd]);
                        if run_bounded(cmd, Duration::from_millis(1200)) {
                            return None;
                        }
                    }
                }
                FocusStep::ActivateAppWindow { bundle_id, tty_device, .. } => {
                    if let Some(tty) = tty_device.as_deref() {
                        if focus_terminal_tty(bundle_id.as_deref(), tty) {
                            return None;
                        }
                    }
                    if let Some(bid) = bundle_id.as_deref() {
                        let mut cmd = Command::new("/usr/bin/open");
                        cmd.args(["-b", bid]);
                        if run_bounded(cmd, Duration::from_millis(900)) {
                            any_succeeded = true;
                        }
                    }
                }
            }
        }
        if any_succeeded {
            None
        } else if saw_closed_pane {
            Some(JumpFailureReason::SessionClosed)
        } else {
            Some(JumpFailureReason::AppNotRunning)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_contract::ConversationKey;

    #[test]
    fn resolves_herdr_antigravity_codex_and_terminal_focus_plans() {
        let herdr = SessionLocator {
            conversation_key: ConversationKey::new("herdr", "pane-9"),
            herdr_pane_id: Some("pane-9".to_string()),
            term_program: Some("ghostty".to_string()),
            cwd: Some("/Users/dev/sonori".to_string()),
            ..Default::default()
        };
        let p_herdr = FocusPlan::resolve(&herdr);
        assert!(matches!(&p_herdr.steps[0], FocusStep::HerdrPane { pane_id, .. } if pane_id == "pane-9"));

        let agy = SessionLocator {
            conversation_key: ConversationKey::new("antigravity", "conv-1"),
            cwd: Some("/Users/dev/sonori".to_string()),
            host_bundle_id: Some("com.google.antigravity".to_string()),
            ..Default::default()
        };
        let p_agy = FocusPlan::resolve(&agy);
        assert!(matches!(
            &p_agy.steps[0],
            FocusStep::OpenWorkspaceFolder { bundle_id, cwd }
                if bundle_id == "com.google.antigravity" && cwd == "/Users/dev/sonori"
        ));

        let codex_gui = SessionLocator {
            conversation_key: ConversationKey::new("codex", "thread-abc"),
            thread_id: Some("thread-abc".to_string()),
            ..Default::default()
        };
        let p_codex = FocusPlan::resolve(&codex_gui);
        assert!(matches!(
            &p_codex.steps[0],
            FocusStep::OpenDeepLink { url, .. } if url == "codex://threads/thread-abc"
        ));

        let mut iso = IsolatedSessionFocusBackend::default();
        assert_eq!(iso.execute(&p_codex), None);
        assert_eq!(iso.executed_plans.len(), 1);
    }

    #[test]
    fn rejects_malformed_tty_and_thread_id_and_escapes_applescript_strings() {
        assert!(is_valid_tty_device("/dev/ttys012"));
        assert!(is_valid_tty_device("/dev/ttyp0"));
        for bad_tty in [
            "",
            "/dev/tty",
            "/tmp/ttys012",
            "/dev/pts/0",
            "/dev/ttys012\" & do shell script \"id",
            "/dev/tty../s0",
            "/dev/ttys012\n",
            "/dev/ttys012\\evil",
            "/dev/ttys 012",
        ] {
            assert!(!is_valid_tty_device(bad_tty), "must reject tty {bad_tty:?}");
            assert!(
                build_focus_terminal_applescript(Some("com.apple.Terminal"), bad_tty).is_none(),
                "must refuse applescript for bad tty {bad_tty:?}"
            );
            let plan = FocusPlan::resolve(&SessionLocator {
                conversation_key: ConversationKey::new("codex", "s1"),
                host_bundle_id: Some("com.apple.Terminal".to_string()),
                tty_device: Some(bad_tty.to_string()),
                ..Default::default()
            });
            assert!(
                plan.steps.iter().all(|step| !matches!(
                    step,
                    FocusStep::ActivateAppWindow { tty_device: Some(_), .. }
                )),
                "malformed tty leaked into FocusPlan: {bad_tty:?}"
            );
        }

        let valid_script =
            build_focus_terminal_applescript(Some("com.apple.Terminal"), "/dev/ttys012")
                .expect("valid tty script");
        assert!(valid_script.contains("tty of t is \"/dev/ttys012\""));
        assert_eq!(
            escape_applescript_string(r#"a"b\c"#).as_deref(),
            Some(r#""a\"b\\c""#)
        );
        assert_eq!(escape_applescript_string("bad\nline"), None);

        assert!(is_valid_thread_id("thread-abc_123.0"));
        for bad_tid in [
            "",
            "../escape",
            "abc/def",
            "abc?cmd=1",
            "abc#frag",
            "abc\"quote",
            "abc\nid",
            ".hidden",
            "a..b",
        ] {
            assert!(
                !is_valid_thread_id(bad_tid),
                "must reject thread_id {bad_tid:?}"
            );
            let plan = FocusPlan::resolve(&SessionLocator {
                conversation_key: ConversationKey::new("codex", "s1"),
                thread_id: Some(bad_tid.to_string()),
                ..Default::default()
            });
            assert!(
                plan.steps
                    .iter()
                    .all(|step| !matches!(step, FocusStep::OpenDeepLink { .. })),
                "malformed thread_id leaked into FocusPlan: {bad_tid:?}"
            );
        }
    }
}
