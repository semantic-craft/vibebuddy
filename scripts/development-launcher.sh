#!/bin/bash
# Local opt-in bundle entry point. Never write or print the credential export.
set -euo pipefail
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
bundle_contents="$(cd "$(dirname "$0")/.." && pwd)"
configuration="$bundle_contents/Resources/DevelopmentEnvironment.plist"
project=$(/usr/libexec/PlistBuddy -c 'Print ProjectDirectory' "$configuration")
direnv_binary=$(/usr/libexec/PlistBuddy -c 'Print DirenvExecutable' "$configuration")
# Re-evaluate the approved project on every launch, including from a shell
# that already has direnv loaded. Missing/locked credentials cannot fall back.
unset XAI_API_KEY DIRENV_DIFF DIRENV_DIR DIRENV_FILE DIRENV_WATCHES
if [[ -d "$project" && -x "$direnv_binary" ]]; then
  if credential_export=$(cd "$project" && "$direnv_binary" export bash 2>/dev/null); then
    eval "$credential_export"
  fi
fi
unset credential_export
export SONORI_DEVELOPMENT_CREDENTIALS=1
exec "$bundle_contents/MacOS/Sonori" "$@"
