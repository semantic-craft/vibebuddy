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
  antigravity:Stop:*) trap 'printf "{\"decision\":\"stop\"}\n"' EXIT ;;
  *'"UserPromptSubmit"'*) ;;
  *) trap 'printf "{}\n"' EXIT ;;
esac
if [ -n "${SONORI_HOOK_TOKEN_FILE:-}" ]; then
  TOKEN_FILE="$SONORI_HOOK_TOKEN_FILE"
elif [ -f "$HOME/Library/Application Support/VibeBuddy/hook-token" ]; then
  TOKEN_FILE="$HOME/Library/Application Support/VibeBuddy/hook-token"
else
  TOKEN_FILE="$HOME/Library/Application Support/Sonori/hook-token"
fi
TOKEN=$(head -c 257 "$TOKEN_FILE" 2>/dev/null) || exit 0
[ "${#TOKEN}" -ge 32 ] && [ "${#TOKEN}" -le 256 ] || exit 0
clean_hdr() { printf '%s' "${1:-}" | tr -d '\r\n\000-\037' | cut -c1-160; }
PARENT_TTY=""
WALK_PID="${PPID:-0}"
for _ in 1 2 3 4 5 6; do
  [ "$WALK_PID" -gt 1 ] 2>/dev/null || break
  PS_ROW=$(ps -o ppid=,tty= -p "$WALK_PID" 2>/dev/null || true)
  NEXT_PID=$(printf '%s' "$PS_ROW" | awk '{print $1}')
  RAW_TTY=$(printf '%s' "$PS_ROW" | awk '{print $2}')
  case "$RAW_TTY" in
    ""|"??"|"-") WALK_PID="${NEXT_PID:-0}" ;;
    /dev/*) PARENT_TTY=$(clean_hdr "$RAW_TTY"); break ;;
    *) PARENT_TTY=$(clean_hdr "/dev/$RAW_TTY"); break ;;
  esac
done
CLIENT_PID=$(clean_hdr "${PPID:-}")
TERM_PROG=$(clean_hdr "${TERM_PROGRAM:-}")
BUNDLE_ID=$(clean_hdr "${__CFBundleIdentifier:-}")
HERDR_PANE=$(clean_hdr "${HERDR_PANE_ID:-}")
HERDR_SOCK=$(clean_hdr "${HERDR_SOCKET_PATH:-}")
TMUX_PANE_VAL=$(clean_hdr "${TMUX_PANE:-}")
printf '%s' "$BODY" | curl --silent --connect-timeout 0.25 --max-time 2 -o /dev/null \
  -H @/dev/fd/3 -X POST --data-binary @- \
  "http://127.0.0.1:${SONORI_HOOK_PORT:-9876}/hook?agent=${1:-}&event=${2:-}" 3<<AUTH || true
Authorization: Bearer $TOKEN
X-Sonori-Client-Pid: $CLIENT_PID
X-Sonori-Tty: $PARENT_TTY
X-Sonori-Term-Program: $TERM_PROG
X-Sonori-Bundle-Id: $BUNDLE_ID
X-Sonori-Herdr-Pane: $HERDR_PANE
X-Sonori-Herdr-Socket: $HERDR_SOCK
X-Sonori-Tmux-Pane: $TMUX_PANE_VAL
AUTH
exit 0
