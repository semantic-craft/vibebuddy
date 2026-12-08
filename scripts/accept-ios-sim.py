#!/usr/bin/env python3
"""Automated iOS Simulator test, screenshot, and Demo Mode reviewer video capture.

Outputs all screenshots and recordings outside the git worktree (`--out-dir`) so
the repository tree stays completely clean.
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
IOS_ROOT = ROOT / "platforms" / "ios"
BUNDLE_ID = "com.vibebuddy.app"


def run(cmd: list[str], *, cwd: Path | None = None, env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, check=False)


def find_simulator_udid(preferred_name: str) -> tuple[str, str]:
    proc = run(["xcrun", "simctl", "list", "devices", "available", "--json"])
    if proc.returncode != 0:
        raise RuntimeError(f"simctl list failed: {proc.stderr}")
    data = json.loads(proc.stdout)
    fallback: tuple[str, str] | None = None
    for runtime, devices in data.get("devices", {}).items():
        if "iOS" not in runtime:
            continue
        for dev in devices:
            if not dev.get("isAvailable"):
                continue
            name = dev.get("name", "")
            udid = dev.get("udid", "")
            if name == preferred_name:
                return name, udid
            if "iPhone" in name and fallback is None:
                fallback = (name, udid)
    if fallback:
        return fallback
    raise RuntimeError("No available iPhone Simulator found")


def main() -> int:
    parser = argparse.ArgumentParser(description="Run VibeBuddy iOS 2.0 Simulator verification and captures.")
    parser.add_argument("--out-dir", type=Path, required=True, help="Output directory outside repo for screenshots/video/report")
    parser.add_argument("--device", default="iPhone 17", help="Preferred simulator name")
    parser.add_argument("--skip-video", action="store_true", help="Skip short MP4 reviewer clip recording")
    args = parser.parse_args()

    out_dir = args.out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    derived_dir = Path(tempfile.mkdtemp(prefix="vibebuddy-ios-dd-"))

    env = os.environ.copy()
    env["USER"] = env.get("USER") or "vibebuddy"

    summary: dict[str, object] = {
        "passed": False,
        "device": None,
        "unitTestsPassed": False,
        "screenshots": {},
        "video": None,
        "errors": [],
    }
    errors: list[str] = []

    try:
        gen = run(["xcodegen", "generate"], cwd=IOS_ROOT, env=env)
        if gen.returncode != 0:
            errors.append(f"xcodegen failed: {gen.stderr[-400:]}")
            raise RuntimeError("xcodegen failed")

        sim_name, sim_udid = find_simulator_udid(args.device)
        summary["device"] = f"{sim_name} ({sim_udid})"

        run(["xcrun", "simctl", "boot", sim_udid])
        run(["xcrun", "simctl", "bootstatus", sim_udid, "-b"])

        test_proc = run(
            [
                "xcodebuild",
                "-project",
                "VibeBuddyApp.xcodeproj",
                "-scheme",
                "VibeBuddyApp",
                "-destination",
                f"id={sim_udid}",
                "-derivedDataPath",
                str(derived_dir),
                "-parallel-testing-enabled",
                "NO",
                "CODE_SIGNING_ALLOWED=NO",
                "CODE_SIGNING_REQUIRED=NO",
                "CODE_SIGN_IDENTITY=",
                "test",
            ],
            cwd=IOS_ROOT,
            env=env,
        )
        if test_proc.returncode != 0:
            errors.append(f"xcodebuild test failed:\n{test_proc.stdout[-800:]}\n{test_proc.stderr[-400:]}")
            raise RuntimeError("xcodebuild test failed")
        summary["unitTestsPassed"] = True

        app_path = derived_dir / "Build" / "Products" / "Debug-iphonesimulator" / "VibeBuddyApp.app"
        if not app_path.is_dir():
            errors.append(f"Built app not found at {app_path}")
            raise RuntimeError("Built app missing")

        inst = run(["xcrun", "simctl", "install", sim_udid, str(app_path)])
        if inst.returncode != 0:
            errors.append(f"simctl install failed: {inst.stderr}")
            raise RuntimeError("simctl install failed")

        # Keep status bar crisp for App Store screenshots
        run(
            [
                "xcrun",
                "simctl",
                "status_bar",
                sim_udid,
                "override",
                "--time",
                "9:41",
                "--batteryState",
                "charged",
                "--batteryLevel",
                "100",
                "--wifiBars",
                "3",
                "--cellularBars",
                "4",
            ]
        )

        captures = (
            ("feed", "01-feed.png", ["--demo-mode"]),
            ("detail", "02-detail.png", ["--demo-mode", "--open-detail"]),
            ("settings", "03-settings.png", ["--demo-mode", "--open-settings"]),
        )
        shots: dict[str, str] = {}
        for key, filename, launch_args in captures:
            run(["xcrun", "simctl", "terminate", sim_udid, BUNDLE_ID])
            launch = run(["xcrun", "simctl", "launch", sim_udid, BUNDLE_ID, *launch_args])
            if launch.returncode != 0:
                errors.append(f"simctl launch ({key}) failed: {launch.stderr}")
                raise RuntimeError(f"launch {key} failed")
            time.sleep(2.2)
            shot_path = out_dir / filename
            cap = run(["xcrun", "simctl", "io", sim_udid, "screenshot", str(shot_path)])
            if cap.returncode != 0 or not shot_path.is_file() or shot_path.stat().st_size == 0:
                errors.append(f"screenshot ({key}) failed: {cap.stderr}")
                raise RuntimeError(f"screenshot {key} failed")
            shots[key] = str(shot_path)
        summary["screenshots"] = shots

        if not args.skip_video:
            video_path = out_dir / "demo-reviewer-flow.mp4"
            if video_path.exists():
                video_path.unlink()
            rec = subprocess.Popen(
                ["xcrun", "simctl", "io", sim_udid, "recordVideo", "--codec=h264", "--force", str(video_path)],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            try:
                for launch_args in (["--demo-mode"], ["--demo-mode", "--open-detail"], ["--demo-mode", "--open-settings"]):
                    run(["xcrun", "simctl", "terminate", sim_udid, BUNDLE_ID])
                    run(["xcrun", "simctl", "launch", sim_udid, BUNDLE_ID, *launch_args])
                    time.sleep(2.4)
            finally:
                rec.send_signal(signal.SIGINT)
                try:
                    rec.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    rec.kill()
            if video_path.is_file() and video_path.stat().st_size > 1024:
                summary["video"] = str(video_path)

        run(["xcrun", "simctl", "terminate", sim_udid, BUNDLE_ID])
        run(["xcrun", "simctl", "status_bar", sim_udid, "clear"])
        summary["passed"] = True
    except Exception as exc:
        if not errors:
            errors.append(str(exc))
    finally:
        shutil.rmtree(derived_dir, ignore_errors=True)
        summary["errors"] = errors
        (out_dir / "ios-sim-report.json").write_text(
            json.dumps(summary, indent=2, ensure_ascii=False),
            encoding="utf-8",
        )

    print(json.dumps(summary, indent=2, ensure_ascii=False))
    return 0 if summary["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
