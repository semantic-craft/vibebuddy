#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
version="${SONORI_VERSION:-2.0.0}"
build="${SONORI_BUILD:-75}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]+$ ]] || { echo "Invalid version or build" >&2; exit 2; }
cargo build --release -p sonori-host-api
if [[ -n "${FIXTURE_PRODUCTS:-}" ]]; then
  bin_dir="$FIXTURE_PRODUCTS"
else
  bin_dir="$(swift build -c release --package-path platforms/macos --show-bin-path)"
  rm -f "$bin_dir/Sonori"
  swift build -c release --package-path platforms/macos --product Sonori
fi
app_dir="${SONORI_APP_DIR:-$PWD/dist/VibeBuddy.app}"
mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
cp "$bin_dir/Sonori" "$app_dir/Contents/MacOS/VibeBuddy"
rm -f "$app_dir/Contents/MacOS/Sonori"
rm -rf "$app_dir/Contents/Resources/SonoriMacOS_SonoriMacOS.bundle"
cp -R "$bin_dir/SonoriMacOS_SonoriMacOS.bundle" "$app_dir/Contents/Resources/"
cat > "$app_dir/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.vibebuddy.mac</string>
<key>CFBundleName</key><string>VibeBuddy</string>
<key>CFBundleDisplayName</key><string>VibeBuddy</string>
<key>CFBundleExecutable</key><string>VibeBuddy</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
if [ -f Resources/AppIcon.icns ]; then cp Resources/AppIcon.icns "$app_dir/Contents/Resources/AppIcon.icns"; fi
cp LICENSE "$app_dir/Contents/Resources/LICENSE"
rm -f "$app_dir/Contents/embedded.provisionprofile"

entitlements_tmp=""
cleanup_entitlements() {
  if [[ -n "$entitlements_tmp" && -f "$entitlements_tmp" ]]; then
    rm -f "$entitlements_tmp"
  fi
}
trap cleanup_entitlements EXIT

if [[ -n "${SONORI_SIGN_IDENTITY:-}" ]]; then
  sign_identity="$(bash scripts/stable-sign-identity.sh)"
  profiles_dir="${SONORI_PROVISIONING_PROFILES_DIR:-${HOME:-}/Library/Developer/Xcode/UserData/Provisioning Profiles}"
  profile_match=""
  team_id=""
  if [[ -d "$profiles_dir" ]]; then
    profile_info="$(python3 -B - "$profiles_dir" "$sign_identity" <<'PY' || true
import datetime, plistlib, subprocess, sys
from pathlib import Path

profiles_dir = Path(sys.argv[1])
identity = sys.argv[2]
want_direct = identity.startswith("Developer ID Application:")
now = datetime.datetime.now(datetime.timezone.utc)
best = None

for path in sorted(profiles_dir.glob("*.provisionprofile")):
    try:
        raw = subprocess.check_output(["/usr/bin/security", "cms", "-D", "-i", str(path)], stderr=subprocess.DEVNULL)
        data = plistlib.loads(raw)
    except Exception:
        continue
    ent = data.get("Entitlements", {})
    app_id = ent.get("com.apple.application-identifier", "")
    if not app_id.endswith(".com.vibebuddy.mac"):
        continue
    name = data.get("Name", "")
    is_direct = "Direct Provisioning Profile" in name
    if is_direct != want_direct:
        continue
    exp = data.get("ExpirationDate")
    if isinstance(exp, datetime.datetime):
        exp_utc = exp if exp.tzinfo else exp.replace(tzinfo=datetime.timezone.utc)
        if exp_utc <= now:
            continue
    team = ent.get("com.apple.developer.team-identifier", "")
    if not team:
        continue
    key = (exp.timestamp() if isinstance(exp, datetime.datetime) else 0.0, str(path))
    if best is None or key > best[0]:
        best = (key, str(path), team)

if best is not None:
    print(f"{best[1]}\t{best[2]}")
PY
)"
    if [[ -n "$profile_info" ]]; then
      profile_match="${profile_info%%$'\t'*}"
      team_id="${profile_info#*$'\t'}"
    fi
  fi

  if [[ -n "$profile_match" && -f "$profile_match" && -n "$team_id" ]]; then
    cp "$profile_match" "$app_dir/Contents/embedded.provisionprofile"
    entitlements_tmp="$(mktemp "${TMPDIR:-/tmp}/vibebuddy-entitlements.XXXXXX.plist")"
    cat > "$entitlements_tmp" <<ENT
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>com.apple.application-identifier</key><string>${team_id}.com.vibebuddy.mac</string>
<key>com.apple.developer.team-identifier</key><string>${team_id}</string>
<key>com.apple.developer.icloud-container-identifiers</key><array><string>iCloud.com.vibebuddy.app</string></array>
<key>com.apple.developer.icloud-services</key><array><string>CloudKit</string></array>
<key>com.apple.developer.icloud-container-environment</key><string>Production</string>
<key>keychain-access-groups</key><array><string>${team_id}.com.vibebuddy.mac</string></array>
</dict></plist>
ENT
    if [[ "$sign_identity" == "Developer ID Application:"* ]]; then
      codesign --force --options runtime --timestamp --entitlements "$entitlements_tmp" --sign "$sign_identity" "$app_dir"
    else
      codesign --force --entitlements "$entitlements_tmp" --sign "$sign_identity" "$app_dir"
    fi
  else
    codesign --force --sign "$sign_identity" "$app_dir"
  fi
else
  codesign --force --sign - "$app_dir"
fi
codesign --verify --strict "$app_dir"
if [[ -z "${SONORI_APP_DIR:-}" ]] && ! python3 -B scripts/finish-app-registration.py --generated standard; then
  echo "warning: App built and signed; launch-entry cleanup incomplete. Retry registration cleanup after validation." >&2
fi
echo "$app_dir"
