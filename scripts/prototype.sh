#!/bin/bash
set -euo pipefail

PROTOTYPE_DIR="$(cd "$(dirname "$0")/../prototype" && pwd)"
TARGET_HTML="$PROTOTYPE_DIR/index.html"

if [ ! -f "$TARGET_HTML" ]; then
  echo "Error: Prototype not found at $TARGET_HTML"
  exit 1
fi

echo "Opening Sonori Cursor-style UI Prototype..."
open "$TARGET_HTML"
