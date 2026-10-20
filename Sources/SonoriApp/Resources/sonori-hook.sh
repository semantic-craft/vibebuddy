#!/bin/bash
# Bounded fail-open transport; token is never placed in argv or logs.
set -u
# The payload is read once: it is forwarded as is, and its event decides the reply below.
BODY=$(head -c 532480)
# Stop hooks require a JSON result even when the receiver is unavailable. A UserPromptSubmit
# hook's stdout would be injected into the agent's context, so that one stays silent.
case "$BODY" in
  *'"UserPromptSubmit"'*) ;;
  *) trap 'printf "{}\n"' EXIT ;;
esac
TOKEN_FILE="${SONORI_HOOK_TOKEN_FILE:-$HOME/Library/Application Support/Sonori/hook-token}"
TOKEN=$(head -c 257 "$TOKEN_FILE" 2>/dev/null) || exit 0
[ "${#TOKEN}" -ge 32 ] && [ "${#TOKEN}" -le 256 ] || exit 0
printf '%s' "$BODY" | curl --silent --connect-timeout 0.25 --max-time 2 -o /dev/null \
  -H @/dev/fd/3 -X POST --data-binary @- \
  "http://127.0.0.1:${SONORI_HOOK_PORT:-9876}/hook?agent=${1:-}" 3<<AUTH || true
Authorization: Bearer $TOKEN
AUTH
exit 0
