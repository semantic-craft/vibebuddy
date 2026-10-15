#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Development previews are isolated; real credentials belong to the installed App.
env -u XAI_API_KEY bash scripts/build-app.sh
exec python3 scripts/app-lifecycle.py run "$@"
