#!/usr/bin/env python3
"""Architecture boundary, file-budget & baseline gate for Sonori (Pure Rust Kernel + Native macOS Host).

Enforces six non-negotiable invariants across every agent session:
1. Layer boundary rules (`sonori-contract` is the leaf constitution; `sonori-domain` stays a pure reducer).
2. Zero GPUI or WebView dependencies (`gpui`, `gpui-kit`, `gpui-tray`, `gpui-component` are forbidden).
3. Zero glue code (`WKWebView`, `loadHTMLString`, `WebKit`, `/usr/bin/curl` are forbidden).
4. Workspace-wide single-file line budget (`MAX_RUST_FILE_LINES = 800` across crates, `MAX_SWIFT_FILE_LINES = 500` across `platforms/macos`).
5. `cargo test --workspace` compiles cleanly and passes all tests above the floor baseline.
6. Overlay panel host gate (`ResidentOverlayPanel` is the sole `NSPanel` subclass; `hidesOnDeactivate = true` is forbidden).
"""
from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent

MAX_RUST_FILE_LINES = 800
MAX_SWIFT_FILE_LINES = 500

REQUIRED_MACOS_HOST_FILES = (
    "platforms/macos/Package.swift",
    "platforms/macos/Sources/CSonoriHostAPI/include/sonori_client.h",
    "platforms/macos/Sources/CSonoriHostAPI/include/module.modulemap",
    "platforms/macos/Sources/SonoriMacOS/WorkbenchSnapshots.swift",
    "platforms/macos/Sources/SonoriMacOS/HostIntent.swift",
    "platforms/macos/Sources/SonoriMacOS/SonoriBridge.swift",
    "platforms/macos/Sources/SonoriMacOS/Theme.swift",
    "platforms/macos/Sources/SonoriMacOS/AppDelegate.swift",
    "platforms/macos/Sources/SonoriMacOS/ResidentOverlayPanel.swift",
    "platforms/macos/Sources/SonoriMacOS/SuzuGlyph.swift",
    "platforms/macos/Sources/SonoriMacOS/MenuBarPanel.swift",
    "platforms/macos/Sources/SonoriMacOS/MenuBarPanelView.swift",
    "platforms/macos/Sources/SonoriMacOS/CapsulePanel.swift",
    "platforms/macos/Sources/SonoriMacOS/BulletinPanel.swift",
    "platforms/macos/Sources/SonoriMacOS/LineupWallView.swift",
    "platforms/macos/Sources/SonoriMacOS/LineupVoiceDrawerView.swift",
    "platforms/macos/Sources/SonoriMacOS/ShellSettingsView.swift",
    "platforms/macos/Sources/SonoriMacOS/OnboardingView.swift",
    "platforms/macos/Sources/SonoriMacOS/AboutSettingsView.swift",
    "platforms/macos/Sources/SonoriMacOS/ProcessLifecycle.swift",
    "platforms/macos/Sources/SonoriMacOS/UpdateSnapshots.swift",
    "platforms/macos/Sources/Sonori/main.swift",
)

FLOOR_PASSED_TESTS = 50
FLOOR_GOLDEN_FILES = 6
FLOOR_GOLDEN_VECTORS = 168

FORBIDDEN_IN_WORKSPACE = {
    "gpui",
    "gpui-component",
    "gpui-kit",
    "gpui-tray",
    "sonori-ui",
}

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
    "sonori-app",
    "sonori-host-api",
}

BANNED_GLUE_TOKENS = (
    "WKWebView",
    "loadHTMLString",
    '#[link(name = "WebKit"',
    "/usr/bin/curl",
    "gpui_kit::",
    "gpui_tray::",
)


def check_architecture_boundaries() -> set[str]:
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
        "sonori-app",
        "sonori-host-api",
    }
    missing = required - set(pkgs.keys())
    if missing:
        raise SystemExit(f"[FAIL] Missing workspace crates: {sorted(missing)}")

    if (ROOT / "crates" / "sonori-ui").exists():
        raise SystemExit("[FAIL] Legacy GPUI crate crates/sonori-ui must not exist")

    for pkg_name, deps in pkgs.items():
        bad_ws = deps & FORBIDDEN_IN_WORKSPACE
        if bad_ws:
            raise SystemExit(
                f"[FAIL] {pkg_name} depends on forbidden GPUI/legacy crates: {sorted(bad_ws)}"
            )

    contract_ws_deps = pkgs["sonori-contract"] & set(pkgs.keys())
    if contract_ws_deps:
        raise SystemExit(
            f"[FAIL] sonori-contract must be the leaf constitution, found workspace deps: {sorted(contract_ws_deps)}"
        )

    domain_bad = pkgs["sonori-domain"] & FORBIDDEN_IN_DOMAIN
    if domain_bad:
        raise SystemExit(
            f"[FAIL] sonori-domain must remain a pure in-memory reducer, found forbidden deps: {sorted(domain_bad)}"
        )

    for rs_file in sorted((ROOT / "crates").rglob("*.rs")):
        content = rs_file.read_text(encoding="utf-8")
        for token in BANNED_GLUE_TOKENS:
            if token in content:
                rel = rs_file.relative_to(ROOT)
                raise SystemExit(
                    f"[FAIL] Banned token {token!r} found in {rel}"
                )

    missing_macos = [
        rel for rel in REQUIRED_MACOS_HOST_FILES if not (ROOT / rel).is_file()
    ]
    if missing_macos:
        raise SystemExit(
            f"[FAIL] Missing required platforms/macos files: {missing_macos}"
        )

    for swift_file in sorted((ROOT / "platforms" / "macos").rglob("*.swift")):
        if ".build" in swift_file.parts:
            continue
        content = swift_file.read_text(encoding="utf-8")
        for token in BANNED_GLUE_TOKENS:
            if token in content:
                rel = swift_file.relative_to(ROOT)
                raise SystemExit(
                    f"[FAIL] Banned token {token!r} found in {rel}"
                )

    check_macos_overlay_panel_invariants(ROOT / "platforms" / "macos" / "Sources")

    print("architecture-boundaries: PASS")
    return set(pkgs.keys())


def check_macos_overlay_panel_invariants(macos_sources_dir: Path) -> None:
    for swift_file in sorted(macos_sources_dir.rglob("*.swift")):
        if ".build" in swift_file.parts:
            continue
        content = swift_file.read_text(encoding="utf-8")
        rel = swift_file.relative_to(macos_sources_dir).as_posix()
        if re.search(r"\bhidesOnDeactivate\s*=\s*true\b", content):
            raise SystemExit(
                f"[FAIL] Forbidden hidesOnDeactivate = true in platforms/macos/Sources/{rel}"
            )
        if swift_file.name != "ResidentOverlayPanel.swift" and re.search(
            r":\s*(?:AppKit\.)?NSPanel\b", content
        ):
            raise SystemExit(
                f"[FAIL] Raw NSPanel inheritance outside ResidentOverlayPanel.swift in platforms/macos/Sources/{rel}"
            )


def check_file_line_budgets(enforced_crates: set[str]) -> tuple[int, int]:
    max_lines_seen = 0
    files_over_budget = 0
    enforced_violations: list[str] = []

    for rs_file in sorted((ROOT / "crates").rglob("*.rs")):
        rel = rs_file.relative_to(ROOT)
        crate_name = rel.parts[1] if len(rel.parts) >= 2 else ""
        line_count = len(rs_file.read_text(encoding="utf-8").splitlines())
        if line_count > max_lines_seen:
            max_lines_seen = line_count
        if line_count > MAX_RUST_FILE_LINES:
            files_over_budget += 1
            if crate_name in enforced_crates:
                enforced_violations.append(f"{rel} ({line_count} lines > {MAX_RUST_FILE_LINES})")

    if enforced_violations:
        joined = ", ".join(enforced_violations)
        raise SystemExit(f"[FAIL] File line budget exceeded in enforced crates: {joined}")

    swift_violations: list[str] = []
    max_swift_lines_seen = 0
    for swift_file in sorted((ROOT / "platforms" / "macos").rglob("*.swift")):
        if ".build" in swift_file.parts:
            continue
        rel = swift_file.relative_to(ROOT)
        line_count = len(swift_file.read_text(encoding="utf-8").splitlines())
        if line_count > max_swift_lines_seen:
            max_swift_lines_seen = line_count
        if line_count > MAX_SWIFT_FILE_LINES:
            swift_violations.append(f"{rel} ({line_count} lines > {MAX_SWIFT_FILE_LINES})")

    if swift_violations:
        joined = ", ".join(swift_violations)
        raise SystemExit(f"[FAIL] Swift file line budget exceeded in platforms/macos: {joined}")

    print(
        f"file-line-budget: PASS (enforced_crates={len(enforced_crates)}, "
        f"files_over_{MAX_RUST_FILE_LINES}={files_over_budget}, max_file_lines={max_lines_seen}, "
        f"max_swift_lines={max_swift_lines_seen})"
    )
    return files_over_budget, max_lines_seen


def count_golden_vectors() -> tuple[int, int]:
    golden_dir = ROOT / "Tests" / "golden"
    if not golden_dir.is_dir():
        golden_dir = ROOT / "tests" / "golden"
    if not golden_dir.is_dir():
        raise SystemExit("[FAIL] Missing Tests/golden directory")
    files = sorted(golden_dir.glob("*.json"))
    if not files:
        raise SystemExit("[FAIL] No golden JSON files found in Tests/golden/")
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


def check_baseline(
    passed_tests: int,
    golden_files: int,
    golden_vectors: int,
    files_over_budget: int,
) -> None:
    if passed_tests < FLOOR_PASSED_TESTS:
        raise SystemExit(
            f"[FAIL] passed_tests ({passed_tests}) fell below floor ({FLOOR_PASSED_TESTS})"
        )
    if golden_files < FLOOR_GOLDEN_FILES:
        raise SystemExit(
            f"[FAIL] golden_files ({golden_files}) fell below floor ({FLOOR_GOLDEN_FILES})"
        )
    if golden_vectors < FLOOR_GOLDEN_VECTORS:
        raise SystemExit(
            f"[FAIL] golden_vectors ({golden_vectors}) fell below floor ({FLOOR_GOLDEN_VECTORS})"
        )

    print(
        f"ratchet-gate: PASS (tests={passed_tests}, golden_files={golden_files}, "
        f"golden_vectors={golden_vectors}, files_over_800={files_over_budget})"
    )


def main() -> int:
    enforced_crates = check_architecture_boundaries()
    files_over_budget, _ = check_file_line_budgets(enforced_crates)
    golden_files, golden_vectors = count_golden_vectors()
    passed_tests = run_cargo_tests()
    check_baseline(
        passed_tests,
        golden_files,
        golden_vectors,
        files_over_budget,
    )
    print("check-architecture: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
