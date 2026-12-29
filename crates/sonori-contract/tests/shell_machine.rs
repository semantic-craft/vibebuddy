use serde::Deserialize;
use sonori_contract::{
    ActivationPolicy, CapsulePanelState, DomainCommand, DomainEffect, GenerationId, HostShellMachine,
    HostTransition, PlaybackTransition, ScreenRect, SettingsTabId, ShellShortcut, ShellWindowId,
    SpeakerIdentity, UserIntent,
};

#[derive(Debug, Deserialize)]
struct GoldenHostInvariants {
    activation_policy_cases: Vec<ActivationPolicyCase>,
    capsule_cases: Vec<CapsuleCase>,
}

#[derive(Debug, Deserialize)]
struct ActivationPolicyCase {
    description: String,
    show_menu_bar: bool,
    visible_windows: Vec<ShellWindowId>,
    expected_policy: ActivationPolicy,
    expected_key_window: Option<ShellWindowId>,
}

#[derive(Debug, Deserialize)]
struct CapsuleCase {
    description: String,
    initial_key_window: Option<ShellWindowId>,
    manual_dnd: bool,
    speaker_title: String,
    text: String,
    expected_visible: bool,
    expected_key_window: Option<ShellWindowId>,
    can_become_key: bool,
    can_become_main: bool,
}

fn load_golden() -> GoldenHostInvariants {
    let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
    serde_json::from_str(raw).expect("valid host golden JSON")
}

#[test]
fn host_shell_machine_matches_golden_activation_and_capsule_vectors() {
    let golden = load_golden();
    for case in golden.activation_policy_cases {
        let mut machine = HostShellMachine::default();
        machine.step(HostTransition::SetShowMenuBar {
            show: case.show_menu_bar,
        });
        for w in &case.visible_windows {
            machine.step(HostTransition::OpenWindow { window: *w });
        }
        assert_eq!(
            machine.activation_policy(),
            case.expected_policy,
            "policy mismatch in {}",
            case.description
        );
        assert_eq!(
            machine.key_window(), case.expected_key_window,
            "key_window mismatch in {}",
            case.description
        );
    }

    for case in golden.capsule_cases {
        let mut machine = HostShellMachine::default();
        if let Some(w) = case.initial_key_window {
            machine.step(HostTransition::OpenWindow { window: w });
        }
        machine.step(HostTransition::ShowCapsule {
            speaker_title: case.speaker_title.clone(),
            text: case.text.clone(),
        });
        if case.manual_dnd {
            machine.step(HostTransition::SetManualDoNotDisturb { enabled: true });
        }
        assert_eq!(
            machine.capsule_snapshot().is_visible, case.expected_visible,
            "capsule visibility mismatch in {}",
            case.description
        );
        assert_eq!(
            machine.key_window(), case.expected_key_window,
            "capsule altered key_window in {}",
            case.description
        );
        assert_eq!(machine.capsule_snapshot().can_become_key(), case.can_become_key);
        assert_eq!(machine.capsule_snapshot().can_become_main(), case.can_become_main);
        assert_eq!(
            CapsulePanelState::style_mask(),
            CapsulePanelState::STYLE_MASK_NONACTIVATING_PANEL
        );
    }
}

#[test]
fn reopening_open_lineup_window_reuses_same_instance_id() {
    let mut machine = HostShellMachine::default();
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });
    let first_id = machine.window_instance_id(ShellWindowId::Lineup);
    assert!(first_id.is_some());

    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });
    assert_eq!(machine.window_instance_id(ShellWindowId::Lineup), first_id);
    assert_eq!(machine.visible_windows().len(), 1);
}

#[test]
fn onboarding_window_and_menu_panel_preserve_shell_invariants() {
    let mut machine = HostShellMachine::default();
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Onboarding,
    });
    assert_eq!(machine.activation_policy(), ActivationPolicy::Regular);
    assert_eq!(machine.key_window(), Some(ShellWindowId::Onboarding));
    machine.step(HostTransition::CloseWindow {
        window: ShellWindowId::Onboarding,
    });
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    assert_eq!(machine.key_window(), None);

    assert!(!machine.is_menu_panel_open());
    assert!(machine.toggle_menu_panel());
    assert!(machine.is_menu_panel_open());
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);
    assert_eq!(machine.key_window(), None);
    assert!(machine
        .window_instance_id(ShellWindowId::MenuPanelPreview)
        .is_some());

    assert!(!machine.toggle_menu_panel());
    assert!(!machine.is_menu_panel_open());
    assert_eq!(
        machine.window_instance_id(ShellWindowId::MenuPanelPreview),
        None
    );
}

#[test]
fn opening_lineup_or_settings_auto_dismisses_menu_panel_and_elevates_activation_policy() {
    let mut machine = HostShellMachine::default();
    assert!(machine.toggle_menu_panel());
    assert!(machine.is_menu_panel_open());

    let policy = machine.step(HostTransition::TriggerShortcut {
        shortcut: ShellShortcut::LineupToggle,
    });
    assert_eq!(policy, ActivationPolicy::Regular);
    assert!(!machine.is_menu_panel_open());
    assert_eq!(machine.key_window(), Some(ShellWindowId::Lineup));

    machine.step(HostTransition::CloseWindow {
        window: ShellWindowId::Lineup,
    });
    assert_eq!(machine.activation_policy(), ActivationPolicy::Accessory);

    assert!(machine.toggle_menu_panel());
    assert!(machine.is_menu_panel_open());
    let policy = machine.step(HostTransition::TriggerShortcut {
        shortcut: ShellShortcut::SettingsOpen,
    });
    assert_eq!(policy, ActivationPolicy::Regular);
    assert!(!machine.is_menu_panel_open());
    assert_eq!(machine.key_window(), Some(ShellWindowId::Settings));

    machine.step(HostTransition::SelectSettingsTab {
        tab: SettingsTabId::Platforms,
    });
    assert_eq!(machine.settings_window_title(), "平台");
    machine.step(HostTransition::CloseWindow {
        window: ShellWindowId::Settings,
    });
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Settings,
    });
    assert_eq!(machine.active_settings_tab, SettingsTabId::Platforms);
}

#[test]
fn capsule_panel_frame_computes_centered_520x48_at_top_offset_and_clamps_narrow_screens() {
    let capsule = CapsulePanelState::default();
    let wide_screen = ScreenRect::new(0.0, 0.0, 1728.0, 1117.0);
    let frame = capsule.compute_frame(wide_screen);
    assert_eq!(frame.width, 520.0);
    assert_eq!(frame.height, 48.0);
    assert!((frame.x - (864.0 - 260.0)).abs() < 1e-4);
    assert!((frame.y - (1117.0 - 80.0)).abs() < 1e-4);

    let narrow_screen = ScreenRect::new(100.0, 40.0, 400.0, 800.0);
    let clamped = capsule.compute_frame(narrow_screen);
    assert_eq!(clamped.width, 368.0);
    assert_eq!(clamped.height, 48.0);
    assert!((clamped.x - (300.0 - 184.0)).abs() < 1e-4);
    assert!((clamped.y - (840.0 - 80.0)).abs() < 1e-4);
}

#[test]
fn capsule_auto_dismiss_enforces_4s_timer_generation_superseding_and_manual_dnd() {
    let mut machine = HostShellMachine::default();
    machine.frontmost_pid = 9001;
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::Lineup,
    });

    let gen1 = machine.show_capsule_with_auto_dismiss(
        "Codex · sonori",
        "首条回报已播报",
        Some("codex".to_string()),
        false,
        100,
    );
    assert!(machine.capsule_snapshot().is_visible);
    assert_eq!(machine.capsule_snapshot().source_platform.as_deref(), Some("codex"));
    assert_eq!(machine.key_window(), Some(ShellWindowId::Lineup));
    assert_eq!(machine.frontmost_pid, 9001);
    assert!(!machine.expire_capsule_if_due(gen1, 103));
    assert!(machine.capsule_snapshot().is_visible);

    let gen2 = machine.show_capsule_with_auto_dismiss(
        "Antigravity · sonori",
        "第二条回报取代旧定时器",
        Some("antigravity".to_string()),
        false,
        102,
    );
    assert_ne!(gen1, gen2);
    assert!(!machine.expire_capsule_if_due(gen1, 105));
    assert!(machine.capsule_snapshot().is_visible);
    assert_eq!(
        machine.capsule_snapshot().speaker_title,
        "Antigravity · sonori".to_string()
    );

    assert!(!machine.expire_capsule_if_due(gen2, 105));
    assert!(machine.expire_capsule_if_due(gen2, 106));
    assert!(!machine.capsule_snapshot().is_visible);
    assert!(!machine.expire_capsule_if_due(gen2, 110));

    let gen3 = machine.show_capsule_with_auto_dismiss(
        "Codex · sonori",
        "勿扰期间不显示",
        Some("codex".to_string()),
        true,
        200,
    );
    assert!(!machine.capsule_snapshot().is_visible);
    assert!(!machine.expire_capsule_if_due(gen3, 210));
    assert_eq!(machine.key_window(), Some(ShellWindowId::Lineup));
    assert_eq!(machine.frontmost_pid, 9001);
}

#[test]
fn capsule_dismiss_for_generation_and_hidden_menu_bar_rejects_menu_panel() {
    let mut state = CapsulePanelState::default();
    state.show("Codex", "Done", false);
    let gen1 = state.dismissal_generation;
    assert!(state.is_visible);
    assert_eq!(gen1, 1);

    state.show("Codex", "Done 2", false);
    let gen2 = state.dismissal_generation;
    assert_eq!(gen2, 2);

    assert!(!state.dismiss_for_generation(Some(gen1)));
    assert!(state.is_visible);
    assert!(state.dismiss_for_generation(Some(gen2)));
    assert!(!state.is_visible);
    assert!(!state.dismiss_for_generation(Some(gen2)));

    state.show("Codex", "Done 3", false);
    assert!(state.is_visible);
    assert!(state.dismiss_for_generation(None));
    assert!(!state.is_visible);

    let mut machine = HostShellMachine::default();
    machine.toggle_menu_panel();
    assert!(machine.is_menu_panel_open());
    machine.step(HostTransition::SetShowMenuBar { show: false });
    assert!(!machine.is_menu_panel_open());
    assert!(!machine.toggle_menu_panel());
    machine.step(HostTransition::OpenWindow {
        window: ShellWindowId::MenuPanelPreview,
    });
    assert!(!machine.is_menu_panel_open());
}

#[test]
fn user_intent_and_playback_transition_use_camel_case_fields() {
    let spk = SpeakerIdentity::platform_speaker("codex");
    let intent = UserIntent::SetSpeakerVoice {
        speaker: spk.clone(),
        voice_id: "openai:marin".to_string(),
    };
    let json = serde_json::to_string(&intent).expect("serialize intent");
    assert!(json.contains("\"voiceId\":\"openai:marin\""));
    assert!(!json.contains("voice_id"));
    let parsed: UserIntent = serde_json::from_str(&json).expect("roundtrip intent");
    assert_eq!(parsed, intent);

    let preview = UserIntent::PreviewSpeaker { speaker: spk };
    let p_json = serde_json::to_string(&preview).expect("serialize previewSpeaker");
    assert!(p_json.contains("\"intent\":\"previewSpeaker\""));
    assert_eq!(
        serde_json::from_str::<UserIntent>(&p_json).expect("roundtrip previewSpeaker"),
        preview
    );

    let tr = PlaybackTransition::Failed {
        report_id: "r1".to_string(),
        generation: GenerationId(3),
        reason_code: "transport".to_string(),
    };
    let tr_json = serde_json::to_string(&tr).expect("serialize transition");
    assert!(tr_json.contains("\"reportId\":\"r1\""));
    assert!(tr_json.contains("\"reasonCode\":\"transport\""));
    assert!(!tr_json.contains("report_id"));
    assert_eq!(
        serde_json::from_str::<PlaybackTransition>(&tr_json).expect("roundtrip transition"),
        tr
    );

    let cmd = DomainCommand::TickRetention { now_secs: 42 };
    let cmd_json = serde_json::to_string(&cmd).expect("serialize cmd");
    assert!(cmd_json.contains("\"nowSecs\":42"));

    let eff = DomainEffect::StopPlayback;
    let eff_json = serde_json::to_string(&eff).expect("serialize stop effect");
    assert!(eff_json.contains("\"effect\":\"stopPlayback\""));
}

#[test]
fn closing_lineup_clears_search_and_rejects_late_key_notifications() {
    let mut shell = HostShellMachine::default();
    for window in [ShellWindowId::Settings, ShellWindowId::Lineup] {
        shell.step(HostTransition::OpenWindow { window });
    }
    shell.step(HostTransition::TriggerShortcut { shortcut: ShellShortcut::Search });
    assert!(shell.is_search_focused());
    shell.window_became_key(ShellWindowId::Settings);
    assert_eq!(shell.key_window(), Some(ShellWindowId::Settings));
    shell.step(HostTransition::CloseWindow { window: ShellWindowId::Lineup });
    shell.window_became_key(ShellWindowId::Lineup);
    assert!(!shell.is_search_focused());
    assert_eq!(shell.key_window(), Some(ShellWindowId::Settings));
    assert_eq!(shell.visible_windows().collect::<Vec<_>>(), [ShellWindowId::Settings]);
}
