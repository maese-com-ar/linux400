#!/bin/sh
# Disposable dev/degraded container, not an installed/full Linux/400 host.
set -eu
umask 077

export L400_ROOT="${L400_ROOT:-/l400}"
export L400_RUN_DIR="${L400_RUN_DIR:-/run/l400}"
export L400_RUNTIME_SOCKET="${L400_RUNTIME_SOCKET:-${L400_RUN_DIR}/runtime.sock}"
export PATH="/opt/l400/bin:/usr/local/bin:/usr/bin:/bin"
export L400_LIB_PATH=/lib/l400
export LIBRARY_PATH=/lib/l400

/usr/bin/python3 /opt/l400/container-preflight.py \
    "${L400_ROOT}" "${L400_RUN_DIR}" "${L400_RUNTIME_SOCKET}"
/opt/l400/bin/l400-bootstrap --root "${L400_ROOT}" --quiet
# exec gives Docker's SIGTERM directly to the runtime. Extra arguments may
# select existing explicit database/toolchain configs; none is fabricated.
exec /opt/l400/bin/l400-runtime --root "${L400_ROOT}" \
    --socket "${L400_RUNTIME_SOCKET}" "$@"
