#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Build before reading 1Password. Execute the bundle directly so it inherits
# the project's allowlisted credentials instead of using LaunchServices.
env -u XAI_API_KEY bash scripts/build-app.sh
exec direnv exec "$PWD" /bin/bash -c '
  if [[ -z ${XAI_API_KEY:-} || ${SONORI_DEVELOPMENT_CREDENTIALS:-} != 1 ]]; then
    echo "Missing XAI_API_KEY from the project 1Password environment." >&2
    exit 1
  fi
  exec "$PWD/dist/Sonori.app/Contents/MacOS/Sonori" "$@"
' -- "$@"
