#!/bin/bash
# Prints the signing identity for a build that will be installed as the daily App.
# Keychain items and privacy grants trust the App's designated requirement; ad hoc
# signing ties it to the per-build cdhash, so every reinstall asks for the login
# password again.
set -euo pipefail
identity="${SONORI_SIGN_IDENTITY:-auto}"
if [[ "$identity" == - ]]; then
  echo "No stable signing identity: a daily install needs a certificate identity; set SONORI_SIGN_IDENTITY." >&2
  exit 2
fi
script_dir="$(cd "$(dirname "$0")" && pwd)"
exec python3 -B "$script_dir/resolve-signing.py" --identity "$identity" --format identity
