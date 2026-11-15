//! Compile-time architectural contract for Sonori (Rust + native macOS host).
//!
//! All workspace crates communicate through the algebraic types and traits in this crate:
//! 1. `sonori-ingest` parses untrusted external bytes into [`IngestEvent`].
//! 2. `sonori-domain` reduces [`DomainCommand`] over pure memory state into [`DomainEffect`]s
//!    and projects [`ViewModelSnapshot`] and [`AppStoreSnapshot`].
//! 3. `sonori-audio` and `sonori-macos-sys` execute [`DomainEffect`]s with [`GenerationId`].
//! 4. The native macOS host renders snapshots and emits [`UserIntent`] through `sonori-host-api`.

pub mod bulletin;
pub mod delivery;
pub mod intents;
pub mod platforms;
pub mod providers;
pub mod style;
pub mod update;

pub use bulletin::*;
pub use delivery::*;
pub use intents::*;
pub use platforms::*;
pub use providers::*;
pub use style::*;
pub use update::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Deserialize)]
    struct GoldenHostFile {
        activation_policy_cases: Vec<ActivationPolicyCase>,
        required_smoke_checks: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    struct ActivationPolicyCase {
        description: String,
        show_menu_bar: bool,
        visible_windows: Vec<ShellWindowId>,
        expected_policy: ActivationPolicy,
    }

    #[test]
    fn activation_policy_compute_matches_golden_cases() {
        let raw = include_str!("../../../Tests/golden/host_smoke_invariants.json");
        let golden: GoldenHostFile = serde_json::from_str(raw).expect("valid host golden json");
        assert_eq!(golden.required_smoke_checks.len(), 39);
        assert!(ShellWindowId::Lineup.allows_zoom());
        assert!(!ShellWindowId::Settings.allows_zoom());
        for case in golden.activation_policy_cases {
            let has_shell = case.visible_windows.iter().any(|w| w.is_shell_window());
            assert_eq!(
                ActivationPolicy::compute(case.show_menu_bar, has_shell),
                case.expected_policy,
                "policy mismatch for {}",
                case.description
            );
        }
    }

    #[test]
    fn settings_panel_titles_and_ax_identifiers_match_spec() {
        assert_eq!(SettingsPanelId::General.title(), "通用");
        assert_eq!(SettingsPanelId::Voices.title(), "声音与摘要");
        assert_eq!(SettingsPanelId::Personas.title(), "播报风格");
        assert_eq!(SettingsPanelId::Sources.title(), "来源");
        assert_eq!(ShellWindowId::Lineup.ax_identifier(), "lineup");
        assert_eq!(
            ShellWindowId::Settings.ax_identifier(),
            AxIdentifier::SETTINGS_WINDOW
        );
    }

    #[test]
    fn broadcast_style_normalizers_retire_legacy_presets_and_dedupe_custom_hints() {
        assert_eq!(BroadcastStyle::ALL.len(), 7);
        assert_eq!(StyleCategory::Editorial.title(), "纪实文体");
        assert_eq!(StyleCategory::Character.title(), "角色口吻");
        assert_eq!(BroadcastStyle::normalize_global_slug(None), None);
        assert_eq!(BroadcastStyle::normalize_global_slug(Some("standard")), None);
        assert_eq!(BroadcastStyle::normalize_global_slug(Some("coquettish")), None);
        assert_eq!(BroadcastStyle::normalize_global_slug(Some("sultry")), None);
        assert_eq!(
            BroadcastStyle::normalize_global_slug(Some("actionBrief")),
            Some("shape.action".to_string())
        );
        assert_eq!(
            BroadcastStyle::normalize_override_slug(Some("standard")),
            Some("standard".to_string())
        );
        assert_eq!(BroadcastStyle::normalize_override_slug(Some("coquettish")), None);
        assert_eq!(BroadcastStyle::normalize_override_slug(Some("sultry")), None);
        assert_eq!(
            BroadcastStyle::normalize_override_slug(Some("reviewer")),
            Some("reviewer".to_string())
        );
        assert_eq!(
            BroadcastStyle::normalize_override_slug(Some("butler")),
            Some("butler".to_string())
        );
        assert_eq!(persona_display_title(Some("coquettish")), "标准");
        assert_eq!(persona_display_title(Some("reviewer")), "毒舌主审");
        assert_eq!(
            compose_style_custom_hint("  少用感叹号 ", " 突出代价 "),
            "少用感叹号；突出代价"
        );
        assert_eq!(
            compose_style_custom_hint("先说结论", " 先说结论 "),
            "先说结论"
        );
        let legacy_intent: UserIntent = serde_json::from_str(
            r#"{"intent":"setBulletinStyle","preset":"custom","prompt":"突出未决风险"}"#,
        )
        .expect("legacy setBulletinStyle deserializes");
        assert_eq!(
            legacy_intent,
            UserIntent::SetBulletinStyle {
                prompt: "突出未决风险".to_string()
            }
        );
    }

    #[test]
    fn speaker_identity_and_profile_serialization_honor_contract_rules() {
        let herdr_proj = SpeakerIdentity {
            source: "herdr".to_string(),
            session_id: "codex|sonori".to_string(),
        };
        assert!(herdr_proj.is_project_speaker());
        assert!(!herdr_proj.is_platform_speaker());
        assert!(is_canonical_platform("antigravity"));
        assert!(!is_canonical_platform("cursor"));
        assert!(!is_canonical_platform("claude-code"));
        assert!(!is_canonical_platform("zcode"));
        assert!(!is_canonical_platform("grok-build"));

        let profile = SpeakerProfile {
            identity: herdr_proj,
            project_speaker: None,
            overrides_defaults: true,
            custom_voice: Some("voice-1".to_string()),
        };
        let serialized = serde_json::to_string(&profile).expect("serialize profile");
        let roundtrip: SpeakerProfile =
            serde_json::from_str(&serialized).expect("deserialize profile");
        assert_eq!(roundtrip.custom_voice.as_deref(), Some("voice-1"));
        assert_eq!(
            IngestEvent::canonical_report_id("codex", "local:test:codex-rollout", "sess-1", "turn-9"),
            "5:codex24:local:test:codex-rollout6:sess-16:turn-9"
        );
    }
}
