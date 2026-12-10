#!/usr/bin/env python3
"""Architecture boundary and build gate for VibeBuddy."""
from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent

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

WORKSPACE_CRATES = {
    "sonori-contract",
    "sonori-domain",
    "sonori-macos-sys",
    "sonori-ingest",
    "sonori-audio",
    "sonori-app",
    "sonori-host-api",
}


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

    missing = WORKSPACE_CRATES - set(pkgs.keys())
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
                raise SystemExit(f"[FAIL] Banned token {token!r} found in {rel}")

    for swift_file in sorted((ROOT / "platforms" / "macos").rglob("*.swift")):
        if ".build" in swift_file.parts:
            continue
        content = swift_file.read_text(encoding="utf-8")
        for token in BANNED_GLUE_TOKENS:
            if token in content:
                rel = swift_file.relative_to(ROOT)
                raise SystemExit(f"[FAIL] Banned token {token!r} found in {rel}")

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


def run_cargo_clippy(root: Path = ROOT) -> None:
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
    print("cargo-clippy: PASS")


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


def check_repository_hygiene(root: Path = ROOT) -> None:
    root = root.resolve()
    git_dir = root / ".git"
    if not git_dir.exists():
        print("repository-hygiene: PASS")
        return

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
        rel = manifest_path.relative_to(root).as_posix()
        for lineno, raw_line in enumerate(
            manifest_path.read_text(encoding="utf-8").splitlines(), 1
        ):
            entry = raw_line.split("#", 1)[0].strip()
            if not entry or entry == "inherit":
                continue
            if entry.startswith("inherit") and len(entry) > 7 and entry[7].isspace():
                rel_target = entry[7:].strip()
                if not rel_target or any(c in rel_target for c in forbidden_manifest_chars):
                    raise SystemExit(f"[FAIL] Invalid .secrets entry at {rel}:{lineno}")
                continue
            if any(c in entry for c in forbidden_manifest_chars) or not secret_name_re.fullmatch(entry):
                raise SystemExit(
                    f"[FAIL] Invalid .secrets entry at {rel}:{lineno} (name-only manifest required)"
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
    if root_toml.get("profile", {}).get("release", {}).get("panic") != "unwind":
        raise SystemExit('[FAIL] [profile.release] must set panic = "unwind" for FFI catch_unwind safety')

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
    check_architecture_boundaries()
    run_cargo_clippy()
    run_cargo_tests()
    print("check-architecture: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
