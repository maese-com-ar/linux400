#!/bin/bash
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
l400_prepare_test_artifacts

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
TMP_RUN="$(mktemp -d)"
trap 'rm -rf "$TMP_RUN"' EXIT

cd "$ROOT_DIR"

OUTPUT="$(L400_RUN_DIR="$TMP_RUN" "${L400_TEST_BIN_DIR}/examples/workload_demo")"
printf '%s\n' "$OUTPUT"

grep -Fxq '== Workload snapshot ==' <<<"$OUTPUT"
for subsystem in QINTER QBATCH; do
    grep -Eq "^CGROUP $subsystem (ASSIGNED|DEGRADED \\(.+\\))$" <<<"$OUTPUT"
done
grep -Eq '^[0-9]+ WORKLOADDEMO .+ ACTIVE QINTER$' <<<"$OUTPUT"
grep -Eq '^[0-9]+ BATCHDEMO .+ ACTIVE QBATCH$' <<<"$OUTPUT"
grep -Fxq 'Linux/400 batch demo' <<<"$OUTPUT"
grep -Fxq 'BATCHDEMO COMPLETED' <<<"$OUTPUT"
grep -Fxq 'WORKLOADDEMO COMPLETED' <<<"$OUTPUT"
test -z "$(find "$TMP_RUN" -type f -print -quit)"
