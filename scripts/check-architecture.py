#!/usr/bin/env python3
"""Architecture boundary, file-budget & baseline gate for Sonori (Pure Rust Kernel + Native macOS Host).

Enforces seven non-negotiable invariants across every agent session:
1. Layer boundary rules (`sonori-contract` is the leaf constitution; `sonori-domain` stays a pure reducer).
2. Zero GPUI or WebView dependencies (`gpui`, `gpui-kit`, `gpui-tray`, `gpui-component` are forbidden).
3. Zero glue code (`WKWebView`, `loadHTMLString`, `WebKit`, `/usr/bin/curl` are forbidden).
4. Workspace-wide single-file line budget (`MAX_RUST_FILE_LINES = 800` across crates, `MAX_SWIFT_FILE_LINES = 500` across `platforms/macos`).
5. `cargo test --workspace` compiles cleanly and passes all tests above the floor baseline.
6. Overlay panel host gate (`ResidentOverlayPanel` is the sole `NSPanel` subclass; `hidesOnDeactivate = true` is forbidden).
7. Repository hygiene gate (zero orphan/legacy tracking, forbidden paths, line limits and link integrity on markdown files).
"""
from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import urllib.parse

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent

MAX_RUST_FILE_LINES = 800
MAX_SWIFT_FILE_LINES = 500

REQUIRED_MACOS_HOST_FILES = (
    "platforms/macos/Package.swift",
    "platforms/macos/Sources/CSonoriHostAPI/include/sonori_client.h",
    "platforms/macos/Sources/CSonoriHostAPI/include/module.modulemap",
    "platforms/macos/Sources/CSonoriHostAPI/shim.c",
    "platforms/macos/Sources/SonoriMacOS/CoreSnapshotTypes.swift",
    "platforms/macos/Sources/SonoriMacOS/BulletinSnapshots.swift",
    "platforms/macos/Sources/SonoriMacOS/LineupSnapshots.swift",
    "platforms/macos/Sources/SonoriMacOS/SettingsSnapshots.swift",
    "platforms/macos/Sources/SonoriMacOS/WorkbenchSnapshots.swift",
    "platforms/macos/Sources/SonoriMacOS/SurfaceStates.swift",
    "platforms/macos/Sources/SonoriMacOS/HostIntent.swift",
    "platforms/macos/Sources/SonoriMacOS/SonoriBridge.swift",
    "platforms/macos/Sources/SonoriMacOS/Theme.swift",
    "platforms/macos/Sources/SonoriMacOS/AppDelegate.swift",
    "platforms/macos/Sources/SonoriMacOS/AppDelegate+MainMenu.swift",
    "platforms/macos/Sources/SonoriMacOS/ResidentOverlayPanel.swift",
    "platforms/macos/Sources/SonoriMacOS/SuzuGlyph.swift",
    "platforms/macos/Sources/SonoriMacOS/SuzuStatusController.swift",
    "platforms/macos/Sources/SonoriMacOS/MenuBarPanel.swift",
    "platforms/macos/Sources/SonoriMacOS/MenuBarPanelView.swift",
    "platforms/macos/Sources/SonoriMacOS/MenuBarPanelSections.swift",
    "platforms/macos/Sources/SonoriMacOS/CapsulePanel.swift",
    "platforms/macos/Sources/SonoriMacOS/BulletinPanel.swift",
    "platforms/macos/Sources/SonoriMacOS/LineupWallView.swift",
    "platforms/macos/Sources/SonoriMacOS/LineupSidebarView.swift",
    "platforms/macos/Sources/SonoriMacOS/LineupSpeakerCardRowView.swift",
    "platforms/macos/Sources/SonoriMacOS/LineupVoiceDrawerView.swift",
    "platforms/macos/Sources/SonoriMacOS/VoiceDrawerTabsContent.swift",
    "platforms/macos/Sources/SonoriMacOS/BufferedControls.swift",
    "platforms/macos/Sources/SonoriMacOS/DebouncedTextControls.swift",
    "platforms/macos/Sources/SonoriMacOS/ShellSettingsView.swift",
    "platforms/macos/Sources/SonoriMacOS/SettingsGeneralAndPlatformsPanes.swift",
    "platforms/macos/Sources/SonoriMacOS/SettingsVoicesAndPersonasPanes.swift",
    "platforms/macos/Sources/SonoriMacOS/SettingsAnnounceAndStatusPanes.swift",
    "platforms/macos/Sources/SonoriMacOS/OnboardingView.swift",
    "platforms/macos/Sources/SonoriMacOS/OnboardingStepViews.swift",
    "platforms/macos/Sources/SonoriMacOS/AboutSettingsView.swift",
    "platforms/macos/Sources/SonoriMacOS/ProcessLifecycle.swift",
    "platforms/macos/Sources/SonoriMacOS/UpdateSnapshots.swift",
    "platforms/macos/Sources/SonoriMacOS/BrandPaths.swift",
    "platforms/macos/Sources/SonoriMacOS/BulletinSettingsSection.swift",
    "platforms/macos/Sources/SonoriMacOS/BulletinViews.swift",
    "platforms/macos/Sources/SonoriMacOS/SVGPathShape.swift",
    "platforms/macos/Sources/Sonori/main.swift",
)

FLOOR_PASSED_TESTS = 202
FLOOR_GOLDEN_FILES = 6
FLOOR_GOLDEN_VECTORS = 171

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

WORKSPACE_CRATES = (
    "sonori-contract",
    "sonori-domain",
    "sonori-macos-sys",
    "sonori-ingest",
    "sonori-audio",
    "sonori-app",
    "sonori-host-api",
)


def check_build_and_enum_layout(
    root: Path = ROOT,
    *,
    run_clippy: bool | None = None,
) -> None:
    root = root.resolve()
    if run_clippy is None:
        run_clippy = root == ROOT.resolve()

    cargo_toml_path = root / "Cargo.toml"
    if not cargo_toml_path.is_file():
        raise SystemExit("[FAIL] Missing root Cargo.toml")
    root_toml = tomllib.loads(cargo_toml_path.read_text(encoding="utf-8"))

    release = root_toml.get("profile", {}).get("release")
    if not isinstance(release, dict):
        raise SystemExit("[FAIL] Root Cargo.toml missing [profile.release]")
    if type(release.get("opt-level")) is not int or release.get("opt-level") != 3:
        raise SystemExit("[FAIL] [profile.release] must set opt-level = 3")
    if release.get("lto") != "thin":
        raise SystemExit('[FAIL] [profile.release] must set lto = "thin"')
    if type(release.get("codegen-units")) is not int or release.get("codegen-units") != 1:
        raise SystemExit("[FAIL] [profile.release] must set codegen-units = 1")
    if release.get("panic") != "unwind":
        raise SystemExit('[FAIL] [profile.release] must set panic = "unwind" for FFI catch_unwind safety')

    clippy_lints = root_toml.get("workspace", {}).get("lints", {}).get("clippy")
    large_enum_cfg = clippy_lints.get("large_enum_variant") if isinstance(clippy_lints, dict) else None
    large_enum_denied = large_enum_cfg == "deny" or (
        isinstance(large_enum_cfg, dict) and large_enum_cfg.get("level") == "deny"
    )
    if not large_enum_denied:
        raise SystemExit(
            '[FAIL] Root Cargo.toml [workspace.lints.clippy] must set large_enum_variant = "deny"'
        )

    for crate in WORKSPACE_CRATES:
        crate_manifest = root / "crates" / crate / "Cargo.toml"
        if not crate_manifest.is_file():
            raise SystemExit(f"[FAIL] Missing workspace crate manifest: crates/{crate}/Cargo.toml")
        crate_toml = tomllib.loads(crate_manifest.read_text(encoding="utf-8"))
        lints = crate_toml.get("lints")
        if not (isinstance(lints, dict) and lints.get("workspace") is True):
            raise SystemExit(
                f"[FAIL] crates/{crate}/Cargo.toml must inherit workspace lints via [lints] workspace = true"
            )

    build_rs_path = root / "crates" / "sonori-macos-sys" / "build.rs"
    if not build_rs_path.is_file():
        raise SystemExit("[FAIL] Missing crates/sonori-macos-sys/build.rs")
    build_rs = build_rs_path.read_text(encoding="utf-8")
    build_rs_uncommented = re.sub(r"/\*[\s\S]*?\*/", "", build_rs)
    build_rs_uncommented = re.sub(r"//[^\n]*", "", build_rs_uncommented)
    if not re.search(
        r'Command::new\(\s*"clang"\s*\)[\s\S]*?"-O2"',
        build_rs_uncommented,
    ):
        raise SystemExit('[FAIL] crates/sonori-macos-sys/build.rs must pass "-O2" to clang')

    if run_clippy:
        proc = subprocess.run(
            [
                "cargo",
                "clippy",
                "--offline",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
            cwd=root,
            capture_output=True,
            text=True,
        )
        if proc.returncode != 0:
            sys.stderr.write(proc.stdout)
            sys.stderr.write(proc.stderr)
            raise SystemExit(
                "[FAIL] cargo clippy --offline --workspace --all-targets -- -D warnings failed"
            )

    print("build-and-enum-layout: PASS")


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

    actual_swift = {
        p.relative_to(ROOT).as_posix()
        for p in (ROOT / "platforms" / "macos" / "Sources").rglob("*.swift")
        if ".build" not in p.parts
    }
    unlisted_swift = actual_swift - set(REQUIRED_MACOS_HOST_FILES)
    if unlisted_swift:
        raise SystemExit(
            f"[FAIL] Unlisted platforms/macos Swift files: {sorted(unlisted_swift)}"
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


FORBIDDEN_REPO_PATHS = (
    "LESSONS.md",
    "lessons.md",
    "CLAUDE.md",
    ".claude/CLAUDE.md",
    "paseo.json",
    "progress",
    "docs/HANDOFF.md",
    "docs/agents",
    "Resources/AppIcon.png",
)


def check_repository_hygiene(root: Path = ROOT) -> None:
    root = root.resolve()
    for rel in FORBIDDEN_REPO_PATHS:
        target = root / rel
        if target.exists():
            raise SystemExit(f"[FAIL] Forbidden legacy or orphan path exists: {rel}")

    if (root / "Resources").exists():
        resources_files = sorted(
            p.relative_to(root).as_posix()
            for p in (root / "Resources").rglob("*")
            if p.is_file()
        )
        if resources_files != ["Resources/AppIcon.icns"]:
            raise SystemExit(
                f"[FAIL] Unexpected files in Resources directory: {resources_files} (only Resources/AppIcon.icns is allowed)"
            )

    git_dir = root / ".git"
    if git_dir.exists():
        proc = subprocess.run(
            ["git", "-C", str(root), "ls-files"],
            capture_output=True,
            text=True,
            check=True,
        )
        tracked_files = proc.stdout.splitlines()
        forbidden_prefixes = (
            "dist/",
            "target/",
            ".build/",
            "platforms/macos/.build/",
            ".swiftpm/",
            ".vscode/",
            ".idea/",
            ".cursor/",
            ".claude/",
            ".agents/",
        )
        forbidden_basenames = {".DS_Store", ".env", ".envrc"}
        secret_name_re = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
        forbidden_manifest_chars = ("=", '"', "'", "$", ";")
        manifest_paths: set[Path] = set()
        for f in tracked_files:
            parts = Path(f).parts
            if (
                any(f.startswith(pfx) for pfx in forbidden_prefixes)
                or "__pycache__" in parts
                or f.endswith(".pyc")
                or f.endswith(".xcuserstate")
                or Path(f).name in forbidden_basenames
            ):
                raise SystemExit(f"[FAIL] Tracked file violates repository hygiene: {f}")
            if Path(f).name == ".secrets":
                manifest_paths.add((root / f).resolve())
        if (root / ".secrets").is_file():
            manifest_paths.add((root / ".secrets").resolve())
        for manifest_path in sorted(manifest_paths):
            rel = manifest_path.relative_to(root.resolve()).as_posix()
            for lineno, raw_line in enumerate(
                manifest_path.read_text(encoding="utf-8").splitlines(), 1
            ):
                entry = raw_line.split("#", 1)[0].strip()
                if not entry or entry == "inherit":
                    continue
                if entry.startswith("inherit") and len(entry) > 7 and entry[7].isspace():
                    rel_target = entry[7:].strip()
                    if not rel_target or any(c in rel_target for c in forbidden_manifest_chars):
                        raise SystemExit(
                            f"[FAIL] Invalid .secrets entry at {rel}:{lineno}"
                        )
                    continue
                if any(c in entry for c in forbidden_manifest_chars) or not secret_name_re.fullmatch(entry):
                    raise SystemExit(
                        f"[FAIL] Invalid .secrets entry at {rel}:{lineno} (name-only manifest required)"
                    )

        proc_md = subprocess.run(
            ["git", "-C", str(root), "ls-files", "--cached", "--others", "--exclude-standard", "*.md"],
            capture_output=True,
            text=True,
            check=True,
        )
        md_paths = set()
        for line in proc_md.stdout.splitlines():
            line = line.strip()
            if not line:
                continue
            md_file = root / line
            if not md_file.is_file():
                raise SystemExit(f"[FAIL] Tracked markdown file missing on disk: {line}")
            md_paths.add(md_file.resolve())
        md_files = sorted(md_paths)
    else:
        md_files = sorted(p.resolve() for p in root.rglob("*.md") if p.is_file())

    inline_link_pattern = re.compile(
        r"\[(?:[^\[\]]|\[[^\]]*\])*\]\(\s*(?:<([^>\n]+)>|((?:[^()\s]|\([^()\s]*\))+))(?:\s+[^)]*)?\)"
    )
    ref_link_pattern = re.compile(
        r"^\s*\[[^\]]+\]:\s*<?([^\s>]+)>?",
        re.MULTILINE,
    )

    for md_file in md_files:
        rel_to_root = md_file.resolve().relative_to(root)
        if len(rel_to_root.parts) == 1 or (len(rel_to_root.parts) > 1 and rel_to_root.parts[0] == "docs"):
            lines = len(md_file.read_text(encoding="utf-8").splitlines())
            if lines > 200:
                raise SystemExit(
                    f"[FAIL] Markdown file exceeds 200 lines: {rel_to_root} ({lines} lines)"
                )

        content = md_file.read_text(encoding="utf-8")
        content_no_code = re.sub(r"<!--[\s\S]*?-->", "", content)
        content_no_code = re.sub(r"```[\s\S]*?```", "", content_no_code)
        content_no_code = re.sub(r"~~~[\s\S]*?~~~", "", content_no_code)
        content_no_code = re.sub(r"`[^`]*`", "", content_no_code)

        targets = []
        for match in inline_link_pattern.finditer(content_no_code):
            target = match.group(1) or match.group(2)
            if target:
                targets.append(target.strip())
        for match in ref_link_pattern.finditer(content_no_code):
            target = match.group(1)
            if target:
                targets.append(target.strip())

        for target in targets:
            if any(target.startswith(scheme) for scheme in ("http://", "https://", "mailto:")):
                continue
            if target.startswith("#"):
                continue
            if target.startswith("/"):
                raise SystemExit(
                    f"[FAIL] Root-leading absolute markdown link in {rel_to_root}: {target}"
                )
            target_path = target.split("#", 1)[0]
            if not target_path:
                continue
            decoded = urllib.parse.unquote(target_path)
            resolved = (md_file.parent / decoded).resolve()
            try:
                resolved.relative_to(root)
            except ValueError:
                raise SystemExit(
                    f"[FAIL] Markdown link escapes repository root in {rel_to_root}: {target}"
                )
            if not resolved.exists():
                raise SystemExit(
                    f"[FAIL] Broken markdown link in {rel_to_root}: {target} -> {resolved}"
                )

    print("repository-hygiene: PASS")


def check_version_sync(root: Path = ROOT) -> None:
    root = root.resolve()
    cargo_toml_path = root / "Cargo.toml"
    if not cargo_toml_path.is_file():
        raise SystemExit("[FAIL] Missing root Cargo.toml for version sync")
    root_toml = tomllib.loads(cargo_toml_path.read_text(encoding="utf-8"))
    cargo_version = root_toml.get("workspace", {}).get("package", {}).get("version")
    if not cargo_version or not re.match(r"^\d+\.\d+\.\d+$", str(cargo_version)):
        raise SystemExit(f"[FAIL] Invalid or missing Cargo.toml version: {cargo_version}")

    contract_update_path = root / "crates" / "sonori-contract" / "src" / "update.rs"
    if not contract_update_path.is_file():
        raise SystemExit("[FAIL] Missing crates/sonori-contract/src/update.rs for build sync")
    update_text = contract_update_path.read_text(encoding="utf-8")
    build_num_match = re.search(r'pub const SONORI_BUILD_NUMBER: &str = "(\d+)";', update_text)
    if not build_num_match:
        raise SystemExit("[FAIL] Missing or invalid SONORI_BUILD_NUMBER in crates/sonori-contract/src/update.rs")
    contract_build = build_num_match.group(1)

    build_app_path = root / "scripts" / "build-app.sh"
    if not build_app_path.is_file():
        raise SystemExit("[FAIL] Missing scripts/build-app.sh for version sync")
    build_app_text = build_app_path.read_text(encoding="utf-8")
    build_app_ver_match = re.search(r'version="\$\{SONORI_VERSION:-([^"]+)\}"', build_app_text)
    build_app_build_match = re.search(r'build="\$\{SONORI_BUILD:-([^"]+)\}"', build_app_text)
    if not build_app_ver_match or not build_app_build_match:
        raise SystemExit("[FAIL] Missing SONORI_VERSION or SONORI_BUILD pattern in scripts/build-app.sh")
    script_version = build_app_ver_match.group(1)
    script_build = build_app_build_match.group(1)

    if cargo_version != script_version:
        raise SystemExit(
            f"[FAIL] Version mismatch: Cargo.toml ({cargo_version}) != scripts/build-app.sh ({script_version})"
        )
    if contract_build != script_build:
        raise SystemExit(
            f"[FAIL] Build number mismatch: SONORI_BUILD_NUMBER ({contract_build}) != scripts/build-app.sh ({script_build})"
        )

    print(f"version-sync: PASS (version={cargo_version}, build={contract_build})")


def main() -> int:
    check_version_sync()
    check_repository_hygiene()
    enforced_crates = check_architecture_boundaries()
    files_over_budget, _ = check_file_line_budgets(enforced_crates)
    check_build_and_enum_layout(run_clippy=True)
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
