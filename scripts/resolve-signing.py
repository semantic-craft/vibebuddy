#!/usr/bin/env python3
"""Resolve macOS signing identity and matching provisioning profile."""
from __future__ import annotations

import sys
sys.dont_write_bytecode = True

import argparse
from dataclasses import dataclass
import datetime
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
from typing import Any, Sequence

DEFAULT_BUNDLE_ID = "com.vibebuddy.mac"
DEFAULT_ICLOUD_CONTAINER = "iCloud.com.vibebuddy.app"
IDENTITY_LINE_RE = re.compile(r'^\s*\d+\)\s+([0-9A-Fa-f]{40})\s+"([^"]+)"')
UDID_LINE_RE = re.compile(r"Provisioning UDID:\s*([A-Za-z0-9-]+)")
KIND_PRIORITY = {
    "developer_id": 0,
    "apple_development": 1,
    "other": 2,
}


@dataclass(frozen=True)
class SigningIdentity:
    sha1: str
    name: str
    kind: str


@dataclass(frozen=True)
class ProvisioningProfile:
    path: Path
    name: str
    app_id: str
    team_id: str
    is_direct: bool
    provisions_all_devices: bool
    provisioned_devices: tuple[str, ...]
    cert_sha1s: tuple[str, ...]
    expiration_utc: datetime.datetime | None
    icloud_containers: tuple[str, ...]


@dataclass(frozen=True)
class ResolvedSigning:
    identity: SigningIdentity
    profile: ProvisioningProfile | None
    team_id: str | None
    reason: str


def classify_identity_kind(name: str) -> str:
    if name.startswith("Developer ID Application:"):
        return "developer_id"
    if name.startswith("Apple Development:"):
        return "apple_development"
    if name.startswith("Apple Distribution:"):
        return "distribution"
    return "other"


def parse_identities(raw_output: str) -> list[SigningIdentity]:
    identities: list[SigningIdentity] = []
    seen: set[tuple[str, str]] = set()
    for line in raw_output.splitlines():
        match = IDENTITY_LINE_RE.match(line)
        if not match:
            continue
        sha1 = match.group(1).upper()
        name = match.group(2)
        key = (sha1, name)
        if key in seen:
            continue
        seen.add(key)
        identities.append(
            SigningIdentity(
                sha1=sha1,
                name=name,
                kind=classify_identity_kind(name),
            )
        )
    return identities


def _normalize_utc(value: Any) -> datetime.datetime | None:
    if not isinstance(value, datetime.datetime):
        return None
    if value.tzinfo is None:
        return value.replace(tzinfo=datetime.timezone.utc)
    return value.astimezone(datetime.timezone.utc)


def parse_profile_plist(path: Path, data: dict[str, Any]) -> ProvisioningProfile:
    name = str(data.get("Name") or "")
    entitlements = data.get("Entitlements")
    ent = entitlements if isinstance(entitlements, dict) else {}
    app_id = str(ent.get("com.apple.application-identifier") or "")
    team_id = str(ent.get("com.apple.developer.team-identifier") or "")
    provisions_all_devices = bool(data.get("ProvisionsAllDevices", False))
    is_direct = provisions_all_devices or ("Direct Provisioning Profile" in name)
    raw_devices = data.get("ProvisionedDevices") or ()
    provisioned_devices = tuple(str(device) for device in raw_devices)
    raw_certs = data.get("DeveloperCertificates") or ()
    cert_sha1s = tuple(
        hashlib.sha1(cert).hexdigest().upper()
        for cert in raw_certs
        if isinstance(cert, (bytes, bytearray))
    )
    expiration_utc = _normalize_utc(data.get("ExpirationDate"))
    raw_containers = ent.get("com.apple.developer.icloud-container-identifiers") or ()
    if isinstance(raw_containers, str):
        icloud_containers = (raw_containers,)
    else:
        icloud_containers = tuple(str(item) for item in raw_containers)
    return ProvisioningProfile(
        path=Path(path),
        name=name,
        app_id=app_id,
        team_id=team_id,
        is_direct=is_direct,
        provisions_all_devices=provisions_all_devices,
        provisioned_devices=provisioned_devices,
        cert_sha1s=cert_sha1s,
        expiration_utc=expiration_utc,
        icloud_containers=icloud_containers,
    )


def profile_rejection_reason(
    profile: ProvisioningProfile,
    identity: SigningIdentity,
    local_udid: str | None,
    bundle_id: str = DEFAULT_BUNDLE_ID,
    now: datetime.datetime | None = None,
    icloud_container: str = DEFAULT_ICLOUD_CONTAINER,
) -> str | None:
    if not profile.team_id:
        return "missing_team_id"
    if profile.app_id != f"{profile.team_id}.{bundle_id}":
        return "bundle_id_mismatch"
    now_utc = _normalize_utc(now) if now is not None else datetime.datetime.now(datetime.timezone.utc)
    if profile.expiration_utc is None or profile.expiration_utc <= now_utc:
        return "expired"
    if profile.is_direct != (identity.kind == "developer_id"):
        return "profile_kind_mismatch"
    if identity.sha1.upper() not in {sha.upper() for sha in profile.cert_sha1s}:
        return "cert_sha1_mismatch"
    if icloud_container not in profile.icloud_containers and "*" not in profile.icloud_containers:
        return "icloud_container_mismatch"
    if not profile.provisions_all_devices:
        if not local_udid or local_udid not in profile.provisioned_devices:
            return "udid_mismatch"
    return None


def _best_profile_for(
    identity: SigningIdentity,
    profiles: Sequence[ProvisioningProfile],
    local_udid: str | None,
    bundle_id: str,
    now_utc: datetime.datetime,
    icloud_container: str = DEFAULT_ICLOUD_CONTAINER,
) -> tuple[ProvisioningProfile | None, list[str]]:
    matches: list[ProvisioningProfile] = []
    reasons: list[str] = []
    for profile in profiles:
        reason = profile_rejection_reason(
            profile,
            identity,
            local_udid,
            bundle_id=bundle_id,
            now=now_utc,
            icloud_container=icloud_container,
        )
        if reason is None:
            matches.append(profile)
        elif reason == "bundle_id_mismatch":
            if profile.app_id.endswith(f".{bundle_id}"):
                reasons.append(f"{profile.path.name}:{reason}")
        elif reason == "missing_team_id":
            if not profile.app_id or profile.app_id.endswith(f".{bundle_id}"):
                reasons.append(f"{profile.path.name}:{reason}")
        else:
            reasons.append(f"{profile.path.name}:{reason}")
    if not matches:
        return None, reasons
    best = max(
        matches,
        key=lambda p: (
            p.expiration_utc.timestamp() if p.expiration_utc is not None else 0.0,
            str(p.path),
        ),
    )
    return best, reasons


def _format_identity_diagnostics(
    checked: list[tuple[SigningIdentity, list[str]]],
    bundle_id: str,
    scope: str,
) -> str:
    if not checked:
        return f"No eligible {scope} signing identities found in keychain."
    details = []
    for identity, reasons in checked:
        summary = ", ".join(reasons) if reasons else "no_profile_for_bundle_id"
        details.append(f"{identity.name} [{summary}]")
    return (
        f"No {scope} signing identity with a matching provisioning profile for {bundle_id}. "
        f"Checked: {'; '.join(details)}"
    )


def resolve_signing(
    identities: Sequence[SigningIdentity],
    profiles: Sequence[ProvisioningProfile],
    requested: str = "auto",
    local_udid: str | None = None,
    bundle_id: str = DEFAULT_BUNDLE_ID,
    now: datetime.datetime | None = None,
    require_profile: bool = False,
    icloud_container: str = DEFAULT_ICLOUD_CONTAINER,
) -> ResolvedSigning:
    req = requested.strip()
    if not req or req == "-":
        raise ValueError(
            "No stable signing identity: ad-hoc '-' is not allowed; set SONORI_SIGN_IDENTITY or use 'auto'."
        )
    now_utc = _normalize_utc(now) if now is not None else datetime.datetime.now(datetime.timezone.utc)

    if req in ("auto", "auto-developer-id"):
        if req == "auto-developer-id":
            candidates = [i for i in identities if i.kind == "developer_id"]
            scope = "Developer ID Application"
        else:
            candidates = [i for i in identities if i.kind != "distribution"]
            scope = "signing"

        matched_pairs: list[tuple[int, float, int, SigningIdentity, ProvisioningProfile]] = []
        checked: list[tuple[SigningIdentity, list[str]]] = []
        for idx, identity in enumerate(candidates):
            best_profile, reasons = _best_profile_for(
                identity, profiles, local_udid, bundle_id, now_utc, icloud_container=icloud_container
            )
            checked.append((identity, reasons))
            if best_profile is not None:
                priority = KIND_PRIORITY.get(identity.kind, 2)
                exp_ts = (
                    best_profile.expiration_utc.timestamp()
                    if best_profile.expiration_utc is not None
                    else 0.0
                )
                matched_pairs.append((priority, -exp_ts, idx, identity, best_profile))

        if not matched_pairs:
            raise ValueError(_format_identity_diagnostics(checked, bundle_id, scope))

        matched_pairs.sort(key=lambda item: (item[0], item[1], item[2]))
        _, _, _, best_identity, best_profile = matched_pairs[0]
        return ResolvedSigning(
            identity=best_identity,
            profile=best_profile,
            team_id=best_profile.team_id,
            reason="",
        )

    req_upper = req.upper()
    matched_identity = next(
        (i for i in identities if i.name == req or i.sha1.upper() == req_upper),
        None,
    )
    if matched_identity is None:
        raise ValueError(f"Signing identity not found in keychain: {req}")

    best_profile, reasons = _best_profile_for(
        matched_identity, profiles, local_udid, bundle_id, now_utc, icloud_container=icloud_container
    )
    if best_profile is not None:
        return ResolvedSigning(
            identity=matched_identity,
            profile=best_profile,
            team_id=best_profile.team_id,
            reason="",
        )

    summary = ", ".join(reasons) if reasons else "no_profile_for_bundle_id"
    diagnostic = (
        f"No matching provisioning profile for {matched_identity.name} ({bundle_id}): {summary}"
    )
    if require_profile:
        raise ValueError(diagnostic)
    return ResolvedSigning(
        identity=matched_identity,
        profile=None,
        team_id=None,
        reason=diagnostic,
    )


def render_entitlements_plist(
    team_id: str,
    bundle_id: str = DEFAULT_BUNDLE_ID,
    icloud_container: str = DEFAULT_ICLOUD_CONTAINER,
) -> bytes:
    clean_team = team_id.strip()
    if not clean_team:
        raise ValueError("team_id is required to render entitlements plist")
    payload = {
        "com.apple.application-identifier": f"{clean_team}.{bundle_id}",
        "com.apple.developer.team-identifier": clean_team,
        "com.apple.developer.icloud-container-identifiers": [icloud_container],
        "com.apple.developer.icloud-services": ["CloudKit"],
        "com.apple.developer.icloud-container-environment": "Production",
        "keychain-access-groups": [f"{clean_team}.{bundle_id}"],
    }
    return plistlib.dumps(payload, fmt=plistlib.FMT_XML, sort_keys=False)


def _security_bin() -> str:
    return shutil.which("security") or "/usr/bin/security"


def _system_profiler_bin() -> str:
    return shutil.which("system_profiler") or "/usr/sbin/system_profiler"


def discover_identities() -> list[SigningIdentity]:
    override = os.environ.get("SONORI_SIGN_IDENTITIES_OUTPUT")
    if override is not None:
        return parse_identities(override)
    raw = subprocess.check_output(
        [_security_bin(), "find-identity", "-v", "-p", "codesigning"],
        text=True,
    )
    return parse_identities(raw)


def discover_local_udid() -> str | None:
    override = os.environ.get("SONORI_LOCAL_UDID")
    if override is not None:
        cleaned = override.strip()
        return cleaned or None
    proc = subprocess.run(
        [_system_profiler_bin(), "SPHardwareDataType"],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return None
    match = UDID_LINE_RE.search(proc.stdout)
    return match.group(1) if match else None


def decode_profile_file(path: Path) -> ProvisioningProfile | None:
    try:
        raw = subprocess.check_output(
            [_security_bin(), "cms", "-D", "-i", str(path)],
            stderr=subprocess.DEVNULL,
        )
        data = plistlib.loads(raw)
    except (OSError, subprocess.CalledProcessError, plistlib.InvalidFileException, ValueError):
        return None
    if not isinstance(data, dict):
        return None
    return parse_profile_plist(path, data)


def discover_profiles(profiles_dir: Path) -> list[ProvisioningProfile]:
    if not profiles_dir.is_dir():
        return []
    profiles: list[ProvisioningProfile] = []
    for path in sorted(profiles_dir.glob("*.provisionprofile")):
        profile = decode_profile_file(path)
        if profile is not None:
            profiles.append(profile)
    return profiles


def _serialize_resolved(resolved: ResolvedSigning) -> dict[str, Any]:
    profile_payload: dict[str, Any] | None = None
    if resolved.profile is not None:
        p = resolved.profile
        profile_payload = {
            "path": str(p.path),
            "name": p.name,
            "app_id": p.app_id,
            "team_id": p.team_id,
            "is_direct": p.is_direct,
            "provisions_all_devices": p.provisions_all_devices,
            "provisioned_devices": list(p.provisioned_devices),
            "cert_sha1s": list(p.cert_sha1s),
            "expiration_utc": p.expiration_utc.isoformat() if p.expiration_utc else None,
            "icloud_containers": list(p.icloud_containers),
        }
    return {
        "identity": {
            "sha1": resolved.identity.sha1,
            "name": resolved.identity.name,
            "kind": resolved.identity.kind,
        },
        "profile": profile_payload,
        "team_id": resolved.team_id,
        "reason": resolved.reason,
    }


def default_profiles_dir() -> Path:
    env_dir = os.environ.get("SONORI_PROVISIONING_PROFILES_DIR", "").strip()
    if env_dir:
        return Path(env_dir).expanduser()
    return Path.home() / "Library/Developer/Xcode/UserData/Provisioning Profiles"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--identity",
        default=os.environ.get("SONORI_SIGN_IDENTITY") or "auto",
        help="Signing identity name, SHA-1, 'auto', or 'auto-developer-id'",
    )
    parser.add_argument("--bundle-id", default=DEFAULT_BUNDLE_ID)
    parser.add_argument("--icloud-container", default=DEFAULT_ICLOUD_CONTAINER)
    parser.add_argument("--profiles-dir", type=Path, default=default_profiles_dir())
    parser.add_argument("--require-profile", action="store_true")
    parser.add_argument("--write-entitlements", type=Path, default=None)
    parser.add_argument(
        "--format",
        choices=("identity", "tsv", "json"),
        default="identity",
    )
    args = parser.parse_args(argv)

    try:
        identities = discover_identities()
        profiles = discover_profiles(args.profiles_dir)
        local_udid = discover_local_udid()
        resolved = resolve_signing(
            identities=identities,
            profiles=profiles,
            requested=args.identity,
            local_udid=local_udid,
            bundle_id=args.bundle_id,
            require_profile=args.require_profile,
            icloud_container=args.icloud_container,
        )
    except ValueError as error:
        print(str(error), file=sys.stderr)
        return 2
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"Failed to query macOS signing environment: {error}", file=sys.stderr)
        return 2

    if resolved.profile is None and resolved.reason:
        print(f"warning: {resolved.reason}", file=sys.stderr)

    if args.write_entitlements is not None and resolved.profile is not None and resolved.team_id:
        args.write_entitlements.write_bytes(
            render_entitlements_plist(
                resolved.team_id,
                bundle_id=args.bundle_id,
                icloud_container=args.icloud_container,
            )
        )

    if args.format == "identity":
        print(resolved.identity.name)
    elif args.format == "tsv":
        profile_str = str(resolved.profile.path) if resolved.profile is not None else ""
        team_str = resolved.team_id or ""
        print(
            f"{resolved.identity.name}\t{resolved.identity.sha1}\t{profile_str}\t{team_str}\t{resolved.reason}"
        )
    else:
        print(json.dumps(_serialize_resolved(resolved), ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
