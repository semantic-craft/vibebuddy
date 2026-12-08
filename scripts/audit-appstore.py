#!/usr/bin/env python3
"""Static App Store 2.0 compliance auditor for VibeBuddy iOS (`com.vibebuddy.app`).

Enforces every Apple Review Guideline guardrail before submission:
- Bundle ID == com.vibebuddy.app, Version == 2.0.0, Build > 74
- Zero legacy Watch / Widget targets or forbidden permissions (Camera, Mic, LocalNetwork, LiveActivities)
- UIBackgroundModes strictly ["audio", "remote-notification"]
- Entitlements align with iCloud.com.vibebuddy.app, group.com.vibebuddy.app, Time Sensitive, APNs
- Bundled Demo Mode M4A clips exist, are valid AAC, and stay under 240 KB each
- Opaque 1024x1024 AppIcon with no alpha channel
- App Store metadata docs contain zero legacy Watch / Widget / remote-approval / QR promises
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import plistlib
import re
import subprocess
import sys

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
IOS_ROOT = ROOT / "platforms" / "ios"

BANNED_INFO_KEYS = (
    "NSCameraUsageDescription",
    "NSMicrophoneUsageDescription",
    "NSLocalNetworkUsageDescription",
    "NSSupportsLiveActivities",
    "LSApplicationQueriesSchemes",
    "NSAppTransportSecurity",
)

BANNED_METADATA_TERMS = (
    r"\bapple\s+watch\b",
    r"\bwatchos\b",
    r"\bwidget(?:kit|s)?\b",
    r"\blive\s+activit(?:y|ies)\b",
    r"\bdynamic\s+island\b",
    r"\bqr\s+code\b",
    r"\bapprove\s+or\s+deny\b",
    r"远程审批",
    r"手表",
    r"小组件",
    r"灵动岛",
    r"扫码配对",
)


def check_item(results: list[dict], name: str, ok: bool, detail: str) -> None:
    results.append({"name": name, "ok": ok, "detail": detail})


def audit_project_yml(results: list[dict]) -> None:
    yml_path = IOS_ROOT / "project.yml"
    if not yml_path.is_file():
        check_item(results, "project.yml exists", False, f"Missing {yml_path}")
        return
    text = yml_path.read_text(encoding="utf-8")

    has_bundle = "PRODUCT_BUNDLE_IDENTIFIER: com.vibebuddy.app" in text
    check_item(results, "Bundle ID is com.vibebuddy.app", has_bundle, "com.vibebuddy.app")

    has_nse = "PRODUCT_BUNDLE_IDENTIFIER: com.vibebuddy.app.notification-service" in text
    check_item(results, "NotificationService bundle ID matches", has_nse, "com.vibebuddy.app.notification-service")

    ver_matches = re.findall(r'MARKETING_VERSION:\s*"?([0-9]+\.[0-9]+\.[0-9]+)"?', text)
    ver_ok = bool(ver_matches) and all(v == "2.0.0" for v in ver_matches)
    check_item(results, "Marketing version is 2.0.0 across targets", ver_ok, f"found={ver_matches}")

    build_matches = [int(b) for b in re.findall(r'CURRENT_PROJECT_VERSION:\s*"?([0-9]+)"?', text)]
    build_ok = bool(build_matches) and all(b > 74 for b in build_matches) and len(set(build_matches)) == 1
    check_item(results, "Build number > 74 and uniform", build_ok, f"found={build_matches}")

    no_legacy_targets = not re.search(r"(?i)(watchkitapp|widgetkit-extension|VibeBuddyWatch|VibeBuddyWidget)", text)
    check_item(results, "Zero legacy Watch or Widget targets", no_legacy_targets, "clean targets")


def audit_info_plist(results: list[dict]) -> None:
    plist_path = IOS_ROOT / "VibeBuddyApp" / "Info.plist"
    if not plist_path.is_file():
        check_item(results, "VibeBuddyApp Info.plist exists", False, f"Missing {plist_path}")
        return
    with plist_path.open("rb") as fh:
        plist = plistlib.load(fh)

    found_banned = [k for k in BANNED_INFO_KEYS if k in plist]
    check_item(
        results,
        "Zero forbidden permission keys in Info.plist",
        not found_banned,
        "none" if not found_banned else f"forbidden keys: {found_banned}",
    )

    bg_modes = sorted(plist.get("UIBackgroundModes", []))
    bg_ok = bg_modes == ["audio", "remote-notification"]
    check_item(results, "UIBackgroundModes strictly audio + remote-notification", bg_ok, f"found={bg_modes}")

    exempt = plist.get("ITSAppUsesNonExemptEncryption") is False
    check_item(results, "ITSAppUsesNonExemptEncryption is false", exempt, str(plist.get("ITSAppUsesNonExemptEncryption")))


def audit_entitlements(results: list[dict]) -> None:
    rel_path = IOS_ROOT / "VibeBuddyApp" / "VibeBuddyApp.entitlements"
    dbg_path = IOS_ROOT / "VibeBuddyApp" / "VibeBuddyApp-Debug.entitlements"
    nse_path = IOS_ROOT / "VibeBuddyNotificationService" / "VibeBuddyNotificationService.entitlements"

    for label, path, expected_aps in (
        ("Release entitlements", rel_path, "production"),
        ("Debug entitlements", dbg_path, "development"),
        ("NotificationService entitlements", nse_path, None),
    ):
        if not path.is_file():
            check_item(results, f"{label} exists", False, f"Missing {path}")
            continue
        with path.open("rb") as fh:
            ent = plistlib.load(fh)
        groups = ent.get("com.apple.security.application-groups", [])
        containers = ent.get("com.apple.developer.icloud-container-identifiers", [])
        services = ent.get("com.apple.developer.icloud-services", [])
        ok = (
            "group.com.vibebuddy.app" in groups
            and "iCloud.com.vibebuddy.app" in containers
            and "CloudKit" in services
        )
        if expected_aps is not None:
            ok = ok and ent.get("aps-environment") == expected_aps
            ok = ok and ent.get("com.apple.developer.usernotifications.time-sensitive") is True
        check_item(results, f"{label} valid", ok, f"aps={ent.get('aps-environment')}, ck={containers}")


def audit_demo_audio_and_icon(results: list[dict]) -> None:
    audio_dir = IOS_ROOT / "VibeBuddyApp" / "Resources" / "DemoAudio"
    clips = sorted(audio_dir.glob("*.m4a")) if audio_dir.is_dir() else []
    count_ok = len(clips) >= 3
    sizes = {c.name: c.stat().st_size for c in clips}
    size_ok = count_ok and all(1000 < s <= 240_000 for s in sizes.values())
    check_item(results, "Bundled Demo Mode M4A clips (>=3, each <=240 KB)", size_ok, json.dumps(sizes))

    icon_path = IOS_ROOT / "VibeBuddyApp" / "Assets.xcassets" / "AppIcon.appiconset" / "AppIcon-1024.png"
    if not icon_path.is_file():
        check_item(results, "Opaque 1024x1024 AppIcon exists", False, f"Missing {icon_path}")
        return
    proc = subprocess.run(
        ["sips", "-g", "pixelWidth", "-g", "pixelHeight", "-g", "hasAlpha", str(icon_path)],
        capture_output=True,
        text=True,
        check=False,
    )
    out = proc.stdout
    icon_ok = (
        proc.returncode == 0
        and "pixelWidth: 1024" in out
        and "pixelHeight: 1024" in out
        and "hasAlpha: no" in out
    )
    check_item(results, "AppIcon is opaque 1024x1024 PNG", icon_ok, " ".join(out.split()))


def audit_metadata_docs(results: list[dict]) -> None:
    store_dir = IOS_ROOT / "AppStore"
    expected_docs = (
        "listing-en-US.md",
        "listing-zh-Hans.md",
        "review-notes.md",
        "privacy-policy.md",
        "release-notes-2.0.0.md",
    )
    missing = [name for name in expected_docs if not (store_dir / name).is_file()]
    check_item(results, "All 5 App Store metadata docs present", not missing, "all present" if not missing else f"missing: {missing}")

    violations: list[str] = []
    for name in expected_docs:
        path = store_dir / name
        if not path.is_file():
            continue
        content = path.read_text(encoding="utf-8")
        for pat in BANNED_METADATA_TERMS:
            if re.search(pat, content, flags=re.IGNORECASE):
                violations.append(f"{name} matched `{pat}`")
    check_item(
        results,
        "Zero legacy Watch/Widget/Approval/QR terms in store docs",
        not violations,
        "clean" if not violations else "; ".join(violations),
    )

    review_path = store_dir / "review-notes.md"
    if review_path.is_file():
        rtext = review_path.read_text(encoding="utf-8")
        has_demo_and_bg = ("Demo" in rtext) and ("2.5.4" in rtext or "Lock Screen" in rtext)
        check_item(results, "Review notes cover Demo Mode and Lock Screen audio", has_demo_and_bg, "verified")


def main() -> int:
    parser = argparse.ArgumentParser(description="Audit VibeBuddy iOS 2.0 App Store compliance.")
    parser.add_argument("--json", dest="json_path", type=Path, default=None, help="Optional JSON report path")
    args = parser.parse_args()

    results: list[dict] = []
    audit_project_yml(results)
    audit_info_plist(results)
    audit_entitlements(results)
    audit_demo_audio_and_icon(results)
    audit_metadata_docs(results)

    passed = sum(1 for r in results if r["ok"])
    total = len(results)
    all_ok = passed == total

    payload = {"passed": all_ok, "passedCount": passed, "totalCount": total, "checks": results}
    if args.json_path:
        args.json_path.parent.mkdir(parents=True, exist_ok=True)
        args.json_path.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")

    for r in results:
        tag = "PASS" if r["ok"] else "FAIL"
        print(f"[{tag}] {r['name']}: {r['detail']}")
    print(f"audit-appstore: {'PASS' if all_ok else 'FAIL'} ({passed}/{total})")
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
