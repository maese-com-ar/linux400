#!/bin/bash
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
l400_prepare_test_artifacts

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
TMP_ROOT="$(mktemp -d)"
trap 'rm -rf "$TMP_ROOT"' EXIT

cd "$ROOT_DIR"

OUTPUT="$("${L400_TEST_BIN_DIR}/examples/objects_v1_demo" "$TMP_ROOT")"
printf '%s\n' "$OUTPUT"

grep -q "Library QSYS:" <<<"$OUTPUT"
grep -q "HELLO \*PGM C Demo cataloged program" <<<"$OUTPUT"
grep -q "CUSTOMERS \*FILE PF Physical file" <<<"$OUTPUT"
grep -q "CUSTBYNAME \*FILE LF Logical file" <<<"$OUTPUT"
grep -q "Library QUSRSYS:" <<<"$OUTPUT"
grep -q "QEZJOBLOG \*DTAQ DTAQ Data queue" <<<"$OUTPUT"
grep -q "PF CUSTOMERS records: 2" <<<"$OUTPUT"
grep -q "LF CUSTBYNAME index entries: 4" <<<"$OUTPUT"
grep -q "DTAQ QEZJOBLOG messages: 1" <<<"$OUTPUT"
