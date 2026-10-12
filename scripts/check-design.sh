#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
# S6 owns the two lineup files; remove their exclusions when its migration lands.
pattern='\.font\(\.system\(size:|cornerRadius: *[0-9]|padding\([0-9]|controlSize\(\.(small|mini)\)|Color\(red:|\.font\(\.(caption2?|footnote)\b'
if rg -n "$pattern" Sources/SonoriApp --glob '!Design/**' --glob '!**/Design/**' --glob '!LineupWall.swift' --glob '!LineupVoiceDrawer.swift'; then
    echo 'Design check failed: use Theme tokens and regular controls.' >&2
    exit 1
else
    status=$?
    if [ "$status" -ne 1 ]; then exit "$status"; fi
fi
echo 'Design check passed (S6 lineup exclusions remain).'
