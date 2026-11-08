#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
version="${SONORI_VERSION:-0.14.0}"
build="${SONORI_BUILD:-33}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]+$ ]] || { echo "Invalid version or build" >&2; exit 2; }
if [[ -f Cargo.toml && -z "${FIXTURE_PRODUCTS:-}" ]]; then
  cargo build --release -p sonori-app --bin Sonori
  bin_dir="$PWD/target/release"
else
  swift build -c release "$@"
  bin_dir="$(swift build -c release "$@" --show-bin-path)"
fi
# SONORI_APP_DIR lets the development script stage its own bundle without
# overwriting the release output in dist/Sonori.app.
app_dir="${SONORI_APP_DIR:-$PWD/dist/Sonori.app}"
mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
cp "$bin_dir/Sonori" "$app_dir/Contents/MacOS/Sonori"
cat > "$app_dir/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.sonori.agentvoice</string>
<key>CFBundleName</key><string>Sonori</string>
<key>CFBundleDisplayName</key><string>Sonori Agent Voice</string>
<key>CFBundleExecutable</key><string>Sonori</string>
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
for bundle in Sonori_SonoriApp Sonori_SonoriCore; do
  rm -rf "$app_dir/Contents/Resources/$bundle.bundle"
  if [ -d "$bin_dir/$bundle.bundle" ]; then
    cp -R "$bin_dir/$bundle.bundle" "$app_dir/Contents/Resources/"
  fi
done
cp LICENSE "$app_dir/Contents/Resources/LICENSE"
if [ -d LICENSES ]; then cp -R LICENSES "$app_dir/Contents/Resources/"; fi
# Default ad hoc for packaging and verification. A build meant for the daily install
# passes SONORI_SIGN_IDENTITY=auto (or a name); app-lifecycle.py install refuses ad hoc.
if [[ -n "${SONORI_SIGN_IDENTITY:-}" ]]; then
  codesign --force --sign "$(bash scripts/stable-sign-identity.sh)" "$app_dir"
else
  codesign --force --sign - "$app_dir"
fi
codesign --verify --strict "$app_dir"
if [[ -z "${SONORI_APP_DIR:-}" ]] && ! python3 scripts/finish-app-registration.py --generated standard; then
  echo "warning: App built and signed; launch-entry cleanup incomplete. Retry registration cleanup after validation." >&2
fi
echo "$app_dir"
