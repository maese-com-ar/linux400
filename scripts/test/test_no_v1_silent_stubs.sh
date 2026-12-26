#!/bin/bash
set -euo pipefail

ROOT_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
cd "${ROOT_DIR}"

FAILED=0

echo "=== Linux/400 V1 silent-stub scanner ==="

if perl -0ne '
    while (/(emit_status\(\s*"CPF0000"(?:(?!emit_status).){0,500}stub|stub(?:(?!emit_status).){0,500}emit_status\(\s*"CPF0000")/gis) {
        my $prefix = substr($_, 0, $-[0]);
        my $line = ($prefix =~ tr/\n//) + 1;
        print "$ARGV:$line: CPF0000 appears near stub text\n";
        $bad = 1;
    }
    END { exit($bad ? 1 : 0) }
' libl400/src/ffi_commands.rs libl400/src/bin/l400cmd.rs; then
    echo "OK: no CPF0000 silent stubs found in V1 command paths."
else
    FAILED=1
fi

# Match a complete legacy status literal, never a parameter description
# such as "stable caller key". Treat read errors as failures as well.
if grep -nE '(=>|values:|status:)[[:space:]]*"stable"' libl400/src/cmd.rs; then
    echo "ERROR: COMMAND_METADATA must use Linux/400 maturity levels, not legacy stable status." >&2
    FAILED=1
elif [[ $? != 1 ]]; then
    echo "ERROR: cannot inspect command metadata." >&2
    FAILED=1
fi

if [[ ! -s docs/COMMAND_MATRIX.md ]]; then
    echo "ERROR: docs/COMMAND_MATRIX.md is missing or empty." >&2
    FAILED=1
fi

exit "${FAILED}"
