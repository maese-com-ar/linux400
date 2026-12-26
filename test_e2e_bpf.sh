#!/bin/bash
# Validate real LSM hooks in an isolated VM; never attach a test policy to the host.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
: "${L400_KERNEL_IMAGE:?Set L400_KERNEL_IMAGE to a readable x86_64 kernel with BPF LSM and BTF}"
exec python3 "${REPO_ROOT}/scripts/test/test_kernel_policy_vm.py" \
    --kernel "${L400_KERNEL_IMAGE}" \
    --loader "${L400_LOADER_BINARY:-${REPO_ROOT}/target/debug/l400-loader}" \
    --runtime "${L400_RUNTIME_BINARY:-${REPO_ROOT}/target/debug/l400-runtime}" \
    --bpf "${L400_BPF_PATH:-${REPO_ROOT}/target/bpfel-unknown-none/release/l400-ebpf}" "$@"
