#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
task_tmp=$(mktemp -d)
trap 'rm -rf "$task_tmp"' EXIT
baseline=bcb67629340337cbd14f1f116017d1189e177ab8
git show "$baseline:Sources/SonoriCore/Models.swift" > "$task_tmp/Models.swift"
git show "$baseline:Sources/SonoriCore/ReadingSettings.swift" > "$task_tmp/ReadingSettings.swift"
git show "$baseline:Sources/SonoriCore/Lineup.swift" | sed '/public enum LineupFailure/,$d' > "$task_tmp/Lineup.swift"
cp Tests/SonoriCoreTests/Fixtures/m2-fixture.swift.txt "$task_tmp/main.swift"
swiftc "$task_tmp/Models.swift" "$task_tmp/ReadingSettings.swift" "$task_tmp/Lineup.swift" "$task_tmp/main.swift" -o "$task_tmp/generate"
"$task_tmp/generate" > Tests/SonoriCoreTests/Fixtures/inbox-v2-m2.json
