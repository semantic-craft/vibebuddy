#!/bin/bash
# Offline fixtures only. XCTest owns the numerical budgets; any failure is fatal.
set -euo pipefail
cd "$(dirname "$0")/.."
swift test --filter 'SourcePerformanceTests|LongRunningTests|BotPipelineTests|InboxWriteBudgetTests'
