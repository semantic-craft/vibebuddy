#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
task_tmp=$(mktemp -d)
trap 'rm -rf "$task_tmp"' EXIT
baseline=65fddc535c7c245e55034575636dd73e367e4b6c
git show "$baseline:Sources/SonoriCore/Models.swift" > "$task_tmp/Models.swift"
git show "$baseline:Sources/SonoriCore/ReadingSettings.swift" > "$task_tmp/ReadingSettings.swift"
cp Tests/SonoriCoreTests/Fixtures/m1-fixture.swift.txt "$task_tmp/main.swift"
swiftc "$task_tmp/Models.swift" "$task_tmp/ReadingSettings.swift" "$task_tmp/main.swift" -o "$task_tmp/generate"
"$task_tmp/generate" > Tests/SonoriCoreTests/Fixtures/inbox-v1-m1.json
