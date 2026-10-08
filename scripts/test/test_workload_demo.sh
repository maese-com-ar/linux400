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

grep -q "== Workload snapshot ==" <<<"$OUTPUT"
grep -q "WORKLOADDEMO" <<<"$OUTPUT"
grep -q "BATCHDEMO" <<<"$OUTPUT"
grep -Eq "ACTIVE|DEGRADED" <<<"$OUTPUT"
grep -q "QBATCH" <<<"$OUTPUT"
grep -q "Linux/400 batch demo" <<<"$OUTPUT"
