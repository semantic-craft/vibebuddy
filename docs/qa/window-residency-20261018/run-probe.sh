#!/bin/bash
# Manual native diagnostic, deliberately outside the default test suite.
set -euo pipefail
cd "$(dirname "$0")/../../.."
source_file="docs/qa/window-residency-20261018/WindowResidencyProbeTests.swift"
target_file="Tests/SonoriAppTests/WindowResidencyProbeTests.swift"
if [[ -e "$target_file" ]]; then
  echo "Refusing to replace an existing probe: $target_file" >&2
  exit 2
fi
cp "$source_file" "$target_file"
trap 'rm -f "$target_file"' EXIT
swift test --filter WindowResidencyProbeTests
