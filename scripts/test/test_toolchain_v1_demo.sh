#!/bin/bash
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
l400_prepare_test_artifacts

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
TMP_ROOT="$(mktemp -d)"
trap 'rm -rf "$TMP_ROOT"' EXIT

cd "$ROOT_DIR"

"${L400_TEST_BIN_DIR}/examples/objects_v1_demo" "$TMP_ROOT" >/dev/null

C400_BUILD="$("${L400_TEST_BIN_DIR}/c400c" --input tests/hola_mundo.c --output "$TMP_ROOT/QSYS/HELLOC")"
printf '%s\n' "$C400_BUILD"
grep -q "Tipificación ZFS completada" <<<"$C400_BUILD"

C400_RUN="$("$TMP_ROOT/QSYS/HELLOC")"
printf '%s\n' "$C400_RUN"
grep -q "Hola Mundo desde Linux/400 (C/400)" <<<"$C400_RUN"

CLC_BUILD="$("${L400_TEST_BIN_DIR}/clc" --input tests/prueba.clp --output "$TMP_ROOT/QSYS/HELLOCL")"
printf '%s\n' "$CLC_BUILD"
grep -q "Objeto nativo L400 creado" <<<"$CLC_BUILD"

CLC_RUN="$("$TMP_ROOT/QSYS/HELLOCL")"
printf '%s\n' "$CLC_RUN"
grep -q "\[clc\] Ejecutando programa CL compilado desde tests/prueba.clp" <<<"$CLC_RUN"
grep -q "Hola desde Control Language" <<<"$CLC_RUN"

# Check the actual output of both compilers. Git does not preserve xattrs.
python3 -IB - "$TMP_ROOT/QSYS/HELLOC" "$TMP_ROOT/QSYS/HELLOCL" <<'PY'
import os
import sys

for path in sys.argv[1:]:
    if os.getxattr(path, "user.l400.objtype") != b"*PGM":
        raise SystemExit(f"Missing *PGM object type on {path}")
PY
