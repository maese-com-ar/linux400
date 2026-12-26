#!/bin/bash
# Build l400-ebpf when a BPF Rust toolchain is available.

set -euo pipefail

L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
LOG_DIR="${LOG_DIR:-${L400_SRC_DIR}/output/test-logs}"

if ! command -v bpf-linker >/dev/null 2>&1; then
    echo "Skipping eBPF build: bpf-linker is not available."
    exit 0
fi

inspect_artifact() {
    python3 -B - "$1" "${L400_SRC_DIR}/l400-ebpf-common/src/lib.rs" <<'PY'
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

receipt, contract = map(Path, sys.argv[1:])
with receipt.open() as stream:
    programs = [Path(event["executable"]) for event in map(json.loads, stream)
                if event["reason"] == "compiler-artifact" and event.get("executable")
                and event["target"]["name"] == "l400-ebpf"]
if len(programs) != 1:
    raise SystemExit("Missing or ambiguous eBPF executable from this Cargo invocation")
program = programs[0]
data = program.read_bytes()
if data[:7] != b"\x7fELF\x02\x01\x01" or data[16:20] != b"\x01\x00\xf7\x00":
    raise SystemExit("Expected a little-endian ELF64 EM_BPF relocatable")
sections = subprocess.check_output(["readelf", "-SW", program], text=True)
names = re.findall(r"^\s*\[\s*\d+\]\s+(\S+)\s+PROGBITS\s", sections, re.MULTILINE)
hooks = sorted(n.split("/", 1)[1] for n in names if n.startswith(("lsm/", "lsm.s/")))
expected = re.findall(r'pub const L400_POLICY_HOOKS:\s*&str\s*=\s*"([^"]+)";', contract.read_text())
if len(expected) != 1 or hooks != sorted(expected[0].split(",")) or len(set(hooks)) != len(hooks):
    raise SystemExit(f"ELF hooks disagree with the shared contract: {hooks}")
if any(names.count(name) != 1 for name in (".BTF", ".BTF.ext")):
    raise SystemExit("Missing or duplicate BTF sections")
print(f"eBPF artifact: {len(hooks)} hooks, BTF, BTF.ext, SHA256={hashlib.sha256(data).hexdigest()}")
PY
}

run_build() {
    local log_file="$1"
    shift
    mkdir -p "${LOG_DIR}"

    echo "=== eBPF build: $* ==="
    if "$@" --message-format=json-render-diagnostics >"${log_file}.jsonl" 2>"${log_file}"; then
        inspect_artifact "${log_file}.jsonl" || return 1
        echo "eBPF build OK (${log_file})"
        return 0
    fi

    echo "eBPF build failed (${log_file})" >&2
    sed -n '1,160p' "${log_file}" >&2 || true
    return 1
}

if command -v cargo >/dev/null 2>&1 && \
    command -v rustup >/dev/null 2>&1 && \
    rustup target list --installed | grep -qx bpfel-unknown-none; then
    if run_build "${LOG_DIR}/l400-ebpf-stable.log" \
        cargo build --locked --manifest-path "${L400_SRC_DIR}/l400-ebpf/Cargo.toml" \
            --target bpfel-unknown-none --release; then
        exit 0
    fi
    exit 1
fi

if command -v rustup >/dev/null 2>&1 && rustup toolchain list | grep -Eq '^nightly'; then
    # Validation consumes installed tools; it must not install host components.
    if rustup component list --toolchain nightly --installed | grep -qx rust-src; then
        run_build "${LOG_DIR}/l400-ebpf-nightly.log" \
            cargo +nightly build --locked -Z build-std=core \
                --manifest-path "${L400_SRC_DIR}/l400-ebpf/Cargo.toml" \
                --target bpfel-unknown-none --release
        exit 0
    fi
fi

echo "Skipping eBPF build: bpfel-unknown-none/nightly build-std toolchain is not available."
