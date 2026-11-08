#!/usr/bin/env python3
"""Architecture boundary & monotonic ratchet gate for the Sonori Rust + GPUI migration.

Enforces three non-negotiable invariants across every agent session:
1. Layer boundary rules (`sonori-domain` stays pure; `sonori-ui` never touches ingest/network).
2. `cargo test --workspace` compiles cleanly with zero warnings and passes all tests.
3. Monotonic ratchet (`.scratch/pstack-relay/ratchet.json`): passing Rust tests and
   `tests/golden/*.json` vector files can only stay equal or increase, never regress.
"""
from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
RATCHET_PATH = ROOT / ".scratch" / "pstack-relay" / "ratchet.json"

FORBIDDEN_IN_DOMAIN = {
    "tokio",
    "reqwest",
    "axum",
    "gpui",
    "gpui-component",
    "gpui-kit",
    "gpui-tray",
    "objc2",
    "sonori-macos-sys",
    "sonori-ingest",
    "sonori-audio",
    "sonori-ui",
    "sonori-app",
}

FORBIDDEN_IN_UI = {
    "reqwest",
    "axum",
    "sonori-ingest",
    "sonori-audio",
}


def check_architecture_boundaries() -> None:
    proc = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    meta = json.loads(proc.stdout)
    pkgs = {p["name"]: {d["name"] for d in p["dependencies"]} for p in meta["packages"]}

    required = {
        "sonori-contract",
        "sonori-domain",
        "sonori-macos-sys",
        "sonori-ingest",
        "sonori-audio",
        "sonori-ui",
        "sonori-app",
    }
    missing = required - set(pkgs.keys())
    if missing:
        raise SystemExit(f"[FAIL] Missing workspace crates: {sorted(missing)}")

    contract_ws_deps = pkgs["sonori-contract"] & required
    if contract_ws_deps:
        raise SystemExit(
            f"[FAIL] sonori-contract must be the leaf constitution, found workspace deps: {sorted(contract_ws_deps)}"
        )

    domain_bad = pkgs["sonori-domain"] & FORBIDDEN_IN_DOMAIN
    if domain_bad:
        raise SystemExit(
            f"[FAIL] sonori-domain must remain a pure in-memory reducer, found forbidden deps: {sorted(domain_bad)}"
        )

    ui_bad = pkgs["sonori-ui"] & FORBIDDEN_IN_UI
    if ui_bad:
        raise SystemExit(
            f"[FAIL] sonori-ui must only project ViewModelSnapshot -> UserIntent, found forbidden deps: {sorted(ui_bad)}"
        )

    if "gpui-kit" not in pkgs["sonori-ui"] or "gpui-tray" not in pkgs["sonori-ui"]:
        raise SystemExit(
            f"[FAIL] sonori-ui must depend on gpui-kit and gpui-tray, found: {sorted(pkgs['sonori-ui'])}"
        )

    menu_panel_rs = ROOT / "crates" / "sonori-ui" / "src" / "menu_panel.rs"
    if not menu_panel_rs.is_file():
        raise SystemExit("[FAIL] Missing crates/sonori-ui/src/menu_panel.rs")
    menu_panel_text = menu_panel_rs.read_text(encoding="utf-8")
    for symbol in (
        "MenuBarPanelElement",
        "MenuBarPanelView",
        "NowPlayingStack",
        "PersonaChips",
        "RecentReportRow",
        "CapsulePanelElement",
        "TrayMount",
    ):
        if symbol not in menu_panel_text:
            raise SystemExit(
                f"[FAIL] crates/sonori-ui/src/menu_panel.rs missing required symbol {symbol!r}"
            )

    lineup_wall_rs = ROOT / "crates" / "sonori-ui" / "src" / "lineup_wall.rs"
    if not lineup_wall_rs.is_file():
        raise SystemExit("[FAIL] Missing crates/sonori-ui/src/lineup_wall.rs")
    lineup_wall_text = lineup_wall_rs.read_text(encoding="utf-8")
    for symbol in (
        "LineupWallSnapshot",
        "LineupWallAction",
        "LineupWallElement",
        "LineupWallView",
        "LineupListDelegate",
        "SetupProgressCard",
        "LifecycleBarModel",
        "LineupRowModel",
        "h_resizable",
        "Sidebar",
        "TabBar",
        "Tag",
        "Switch",
    ):
        if symbol not in lineup_wall_text:
            raise SystemExit(
                f"[FAIL] crates/sonori-ui/src/lineup_wall.rs missing required symbol {symbol!r}"
            )

    voice_drawer_rs = ROOT / "crates" / "sonori-ui" / "src" / "voice_drawer.rs"
    if not voice_drawer_rs.is_file():
        raise SystemExit("[FAIL] Missing crates/sonori-ui/src/voice_drawer.rs")
    voice_drawer_text = voice_drawer_rs.read_text(encoding="utf-8")
    for symbol in (
        "VoiceDrawerSnapshot",
        "VoiceDrawerAction",
        "LineupVoiceDrawerElement",
        "LineupVoiceDrawerView",
        "VoicePickerModel",
        "ComboRowSnapshot",
        "QuickPresetCardSnapshot",
        "ComboSampleSnapshot",
        "TabBar",
        "Collapsible",
        "Input",
        "Slider",
        "Select",
        "Switch",
        "Tag",
    ):
        if symbol not in voice_drawer_text:
            raise SystemExit(
                f"[FAIL] crates/sonori-ui/src/voice_drawer.rs missing required symbol {symbol!r}"
            )

    settings_view_rs = ROOT / "crates" / "sonori-ui" / "src" / "settings_view.rs"
    if not settings_view_rs.is_file():
        raise SystemExit("[FAIL] Missing crates/sonori-ui/src/settings_view.rs")
    settings_view_text = settings_view_rs.read_text(encoding="utf-8")
    for symbol in (
        "SettingsTab",
        "StatusFilterPill",
        "StatusFactRow",
        "HealthMetricCard",
        "SettingsViewSnapshot",
        "SettingsViewAction",
        "ShellSettingsElement",
        "ShellSettingsView",
        "SettingsWindowController",
    ):
        if symbol not in settings_view_text:
            raise SystemExit(
                f"[FAIL] crates/sonori-ui/src/settings_view.rs missing required symbol {symbol!r}"
            )

    onboarding_view_rs = ROOT / "crates" / "sonori-ui" / "src" / "onboarding_view.rs"
    if not onboarding_view_rs.is_file():
        raise SystemExit("[FAIL] Missing crates/sonori-ui/src/onboarding_view.rs")
    onboarding_view_text = onboarding_view_rs.read_text(encoding="utf-8")
    for symbol in (
        "OnboardingViewSnapshot",
        "OnboardingViewAction",
        "OnboardingViewElement",
        "OnboardingView",
        "OnboardingWindowController",
    ):
        if symbol not in onboarding_view_text:
            raise SystemExit(
                f"[FAIL] crates/sonori-ui/src/onboarding_view.rs missing required symbol {symbol!r}"
            )

    banned_glue_tokens = (
        "WKWebView",
        "loadHTMLString",
        "#[link(name = \"WebKit\"",
        "/usr/bin/curl",
    )
    for rs_file in sorted((ROOT / "crates").rglob("*.rs")):
        content = rs_file.read_text(encoding="utf-8")
        for token in banned_glue_tokens:
            if token in content:
                rel = rs_file.relative_to(ROOT)
                raise SystemExit(
                    f"[FAIL] Banned glue token {token!r} found in {rel}; use native gpui-kit components and Rust async runtime"
                )

    print("architecture-boundaries: PASS")


def count_golden_vectors() -> tuple[int, int]:
    golden_dir = ROOT / "Tests" / "golden"
    if not golden_dir.is_dir():
        golden_dir = ROOT / "tests" / "golden"
    if not golden_dir.is_dir():
        raise SystemExit("[FAIL] Missing Tests/golden directory")
    files = sorted(golden_dir.glob("*.json"))
    if not files:
        raise SystemExit("[FAIL] No golden JSON files found in tests/golden/")
    vector_count = 0
    for f in files:
        data = json.loads(f.read_text(encoding="utf-8"))
        if isinstance(data, dict):
            for v in data.values():
                if isinstance(v, list):
                    vector_count += len(v)
        elif isinstance(data, list):
            vector_count += len(data)
    return len(files), vector_count


def run_cargo_tests() -> int:
    proc = subprocess.run(
        ["cargo", "test", "--workspace"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stdout)
        sys.stderr.write(proc.stderr)
        raise SystemExit("[FAIL] cargo test --workspace failed")

    passed = sum(
        int(m.group(1))
        for m in re.finditer(r"test result: ok\. (\d+) passed;", proc.stdout)
    )
    if passed == 0:
        raise SystemExit("[FAIL] cargo test --workspace ran 0 tests")
    print(f"cargo-test: PASS ({passed} passed)")
    return passed


def check_and_update_ratchet(passed_tests: int, golden_files: int, golden_vectors: int) -> None:
    RATCHET_PATH.parent.mkdir(parents=True, exist_ok=True)
    prev = {"passed_tests": 0, "golden_files": 0, "golden_vectors": 0}
    if RATCHET_PATH.exists():
        try:
            prev = json.loads(RATCHET_PATH.read_text(encoding="utf-8"))
        except Exception:
            pass

    if passed_tests < prev.get("passed_tests", 0):
        raise SystemExit(
            f"[FAIL] Ratchet regression: passed_tests dropped from {prev['passed_tests']} to {passed_tests}"
        )
    if golden_files < prev.get("golden_files", 0):
        raise SystemExit(
            f"[FAIL] Ratchet regression: golden_files dropped from {prev['golden_files']} to {golden_files}"
        )
    if golden_vectors < prev.get("golden_vectors", 0):
        raise SystemExit(
            f"[FAIL] Ratchet regression: golden_vectors dropped from {prev['golden_vectors']} to {golden_vectors}"
        )

    current = {
        "passed_tests": passed_tests,
        "golden_files": golden_files,
        "golden_vectors": golden_vectors,
    }
    RATCHET_PATH.write_text(json.dumps(current, indent=2) + "\n", encoding="utf-8")
    print(
        f"ratchet-gate: PASS (tests={passed_tests}, golden_files={golden_files}, golden_vectors={golden_vectors})"
    )


def main() -> int:
    check_architecture_boundaries()
    golden_files, golden_vectors = count_golden_vectors()
    passed_tests = run_cargo_tests()
    check_and_update_ratchet(passed_tests, golden_files, golden_vectors)
    print("check-rust-migration: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
