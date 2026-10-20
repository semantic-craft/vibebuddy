#!/bin/bash
# Bounded fail-open transport; token is never placed in argv or logs.
# $1 is the platform; $2 names the event for agents whose payload omits it (Antigravity).
set -u
# The payload is read once: it is forwarded as is, and its event decides the reply below.
BODY=$(head -c 532480)
# Stop hooks require a JSON result even when the receiver is unavailable. A UserPromptSubmit
# hook's stdout would be injected into the agent's context, so that one stays silent.
# Antigravity's Stop expects a decision; anything but "continue" lets the agent stop.
case "${1:-}:${2:-}:$BODY" in
  grok-build:*) ;; # Grok passive hooks ignore stdout.
  antigravity:Stop:*) trap 'printf "{\"decision\":\"stop\"}\n"' EXIT ;;
  *'"UserPromptSubmit"'*) ;;
  *) trap 'printf "{}\n"' EXIT ;;
esac
TOKEN_FILE="${SONORI_HOOK_TOKEN_FILE:-$HOME/Library/Application Support/Sonori/hook-token}"
TOKEN=$(head -c 257 "$TOKEN_FILE" 2>/dev/null) || exit 0
[ "${#TOKEN}" -ge 32 ] && [ "${#TOKEN}" -le 256 ] || exit 0
printf '%s' "$BODY" | curl --silent --connect-timeout 0.25 --max-time 2 -o /dev/null \
  -H @/dev/fd/3 -X POST --data-binary @- \
  "http://127.0.0.1:${SONORI_HOOK_PORT:-9876}/hook?agent=${1:-}&event=${2:-}" 3<<AUTH || true
Authorization: Bearer $TOKEN
AUTH
exit 0
