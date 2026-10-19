#!/bin/bash
# Prints the signing identity for a build that will be installed as the daily App.
# Keychain items and privacy grants trust the App's designated requirement; ad hoc
# signing ties it to the per-build cdhash, so every reinstall asks for the login
# password again (#156, 2026-10-19). SONORI_SIGN_IDENTITY overrides the default:
# the first "Apple Development" identity in the login keychain.
set -euo pipefail
identity="${SONORI_SIGN_IDENTITY:-auto}"
if [[ "$identity" == auto ]]; then
  identity=$(security find-identity -v -p codesigning | sed -nE 's/.*"(Apple Development: [^"]+)".*/\1/p' | head -1)
fi
if [[ -z "$identity" || "$identity" == - ]]; then
  echo "No stable signing identity: a daily install needs an Apple Development (or other certificate) identity; set SONORI_SIGN_IDENTITY." >&2
  exit 2
fi
printf '%s\n' "$identity"
