#!/usr/bin/env python3
"""Architecture boundary, file-budget & baseline gate for Sonori (Rust + GPUI).

Enforces four non-negotiable invariants across every agent session:
1. Layer boundary rules (`sonori-domain` stays pure; `sonori-ui` never touches ingest/network).
2. Zero glue code (`WKWebView`, `loadHTMLString`, `WebKit`, `/usr/bin/curl` are forbidden).
3. Per-crate single-file line budget (`MAX_RUST_FILE_LINES = 800` on crates listed in
   `ENFORCED_MAX_LINES_CRATES`, expanding across Slices B..E to cover all 7 workspace crates).
4. `cargo test --workspace` compiles cleanly and passes all tests above the floor baseline.
"""
from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
RATCHET_PATH = ROOT / ".scratch" / "pstack-relay" / "ratchet.json"

MAX_RUST_FILE_LINES = 800

ENFORCED_MAX_LINES_CRATES: set[str] = {
    "sonori-contract",
    "sonori-domain",
    "sonori-macos-sys",
    "sonori-ingest",
    "sonori-audio",
    "sonori-app",
}

FLOOR_PASSED_TESTS = 50
FLOOR_GOLDEN_FILES = 6
FLOOR_GOLDEN_VECTORS = 180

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

BANNED_GLUE_TOKENS = (
    "WKWebView",
    "loadHTMLString",
    '#[link(name = "WebKit"',
    "/usr/bin/curl",
)

REQUIRED_UI_MODULES = (
    "theme.rs",
    "brand.rs",
    "menu_panel.rs",
    "lineup_wall.rs",
    "voice_drawer.rs",
    "settings_view.rs",
    "onboarding_view.rs",
)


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
            f"[FAIL] sonori-ui must not depend on ingest/audio/network, found forbidden deps: {sorted(ui_bad)}"
        )

    if "gpui-kit" not in pkgs["sonori-ui"] or "gpui-tray" not in pkgs["sonori-ui"]:
        raise SystemExit(
            f"[FAIL] sonori-ui must depend on gpui-kit and gpui-tray, found: {sorted(pkgs['sonori-ui'])}"
        )

    ui_src = ROOT / "crates" / "sonori-ui" / "src"
    for mod_entry in REQUIRED_UI_MODULES:
        stem = mod_entry.removesuffix(".rs")
        file_candidate = ui_src / mod_entry
        dir_candidate = ui_src / stem / "mod.rs"
        if not file_candidate.is_file() and not dir_candidate.is_file():
            raise SystemExit(
                f"[FAIL] Missing required UI module {file_candidate.relative_to(ROOT)} (or {dir_candidate.relative_to(ROOT)})"
            )

    for rs_file in sorted((ROOT / "crates").rglob("*.rs")):
        content = rs_file.read_text(encoding="utf-8")
        for token in BANNED_GLUE_TOKENS:
            if token in content:
                rel = rs_file.relative_to(ROOT)
                raise SystemExit(
                    f"[FAIL] Banned glue token {token!r} found in {rel}; use native gpui-kit components and Rust async runtime"
                )

    print("architecture-boundaries: PASS")


def check_file_line_budgets() -> tuple[int, int]:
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
            if crate_name in ENFORCED_MAX_LINES_CRATES:
                enforced_violations.append(f"{rel} ({line_count} lines > {MAX_RUST_FILE_LINES})")

    if enforced_violations:
        joined = ", ".join(enforced_violations)
        raise SystemExit(f"[FAIL] File line budget exceeded in enforced crates: {joined}")

    print(
        f"file-line-budget: PASS (enforced_crates={len(ENFORCED_MAX_LINES_CRATES)}, "
        f"files_over_{MAX_RUST_FILE_LINES}={files_over_budget}, max_file_lines={max_lines_seen})"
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


def check_and_update_ratchet(
    passed_tests: int,
    golden_files: int,
    golden_vectors: int,
    files_over_budget: int,
    max_file_lines: int,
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

    RATCHET_PATH.parent.mkdir(parents=True, exist_ok=True)
    current = {
        "passed_tests": passed_tests,
        "golden_files": golden_files,
        "golden_vectors": golden_vectors,
        "enforced_max_lines_crates": sorted(ENFORCED_MAX_LINES_CRATES),
        "files_over_800_lines": files_over_budget,
        "max_file_lines": max_file_lines,
    }
    RATCHET_PATH.write_text(json.dumps(current, indent=2) + "\n", encoding="utf-8")
    print(
        f"ratchet-gate: PASS (tests={passed_tests}, golden_files={golden_files}, "
        f"golden_vectors={golden_vectors}, files_over_800={files_over_budget})"
    )


def main() -> int:
    check_architecture_boundaries()
    files_over_budget, max_file_lines = check_file_line_budgets()
    golden_files, golden_vectors = count_golden_vectors()
    passed_tests = run_cargo_tests()
    check_and_update_ratchet(
        passed_tests,
        golden_files,
        golden_vectors,
        files_over_budget,
        max_file_lines,
    )
    print("check-rust-migration: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
