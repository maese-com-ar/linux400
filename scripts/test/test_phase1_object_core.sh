#!/bin/bash
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
l400_prepare_test_artifacts

ROOT_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
TMP_ROOT="$(mktemp -d)"
TMP_RUN="$(mktemp -d)"
trap 'rm -rf "$TMP_ROOT" "$TMP_RUN"' EXIT

cd "$ROOT_DIR"


L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400-bootstrap" >/dev/null

L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" WRKOBJ 'LIB(QSYS)' 'OBJ(QSYSOPR)' | grep '*MSGQ' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" WRKOBJ 'LIB(QSYS)' 'OBJ(QINTER)' | grep '*SBSD' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" WRKOBJ 'LIB(QSYS)' 'OBJ(QPGMRAUT)' | grep '*AUTL' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" WRKOBJ 'LIB(QUSRSYS)' 'OBJ(QSAVF)' | grep '*SAVF' >/dev/null

L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" CRTLIB 'LIB(QPHASE1)' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" CRTCMD \
    'CMD(QPHASE1/TESTCMD)' 'TEXT(Phase 1 test command)' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" CPYOBJ \
    'OBJ(QPHASE1/TESTCMD)' 'TOOBJ(TESTCPY)' 'TOLIB(QPHASE1)' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" RNMOBJ \
    'OBJ(QPHASE1/TESTCPY)' 'NEWNAME(TESTRNM)' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" CHGOBJD \
    'OBJ(QPHASE1/TESTRNM)' 'TEXT(Renamed command)' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" WRKOBJ 'LIB(QPHASE1)' 'OBJ(TEST*)' | grep 'TESTRNM' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" DSPOBJD 'OBJ(QPHASE1/TESTRNM)' | grep 'Public authority' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" CHKOBJINT 'OBJ(QPHASE1/TESTRNM)' | grep 'Result . . . . . . . : OK' >/dev/null

L400_ROOT="$TMP_ROOT" L400_RUN_DIR="$TMP_RUN" L400_SESSION_ID=phase1 \
    "${L400_TEST_BIN_DIR}/l400cmd" ADDLIBLE 'LIB(QPHASE1)' | grep 'QPHASE1' >/dev/null
L400_ROOT="$TMP_ROOT" L400_RUN_DIR="$TMP_RUN" L400_SESSION_ID=phase1 \
    "${L400_TEST_BIN_DIR}/l400cmd" CHGCURLIB 'LIB(QPHASE1)' | grep 'Current library changed' >/dev/null
L400_ROOT="$TMP_ROOT" L400_RUN_DIR="$TMP_RUN" L400_SESSION_ID=phase1 \
    "${L400_TEST_BIN_DIR}/l400cmd" DSPLIBL | grep 'QPHASE1' >/dev/null

mkdir -p "$TMP_ROOT/QUSRSYS/QSPL"
printf 'spool_version=1 status=READY job=PHASE1 user=QPGMR outq=QUSRSYS/QPRINT\nhello spool\n' \
    > "$TMP_ROOT/QUSRSYS/QSPL/QPRINT_PHASE1"
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" WRKSPLF | grep 'PHASE1' >/dev/null
L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" DSPSPLF 'SPLF(QPRINT_PHASE1)' | grep '*SPLF' >/dev/null

L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" DLTOBJ \
    'OBJ(QPHASE1/TESTRNM)' 'CONFIRM(*YES)' >/dev/null
! L400_ROOT="$TMP_ROOT" "${L400_TEST_BIN_DIR}/l400cmd" WRKOBJ 'LIB(QPHASE1)' 'OBJ(TESTRNM)' | grep 'TESTRNM' >/dev/null

echo "Phase 1 object/library core smoke passed."
