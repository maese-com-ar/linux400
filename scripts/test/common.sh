#!/bin/bash
# Shared host artifacts for integration tests. Source this file from test scripts.

l400_prepare_test_artifacts() {
    local source_dir
    source_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
    if [[ "${L400_TEST_PREBUILT:-0}" != "1" ]]; then
        (cd "${source_dir}" && cargo build --locked --workspace --exclude l400-ebpf --lib --bins --examples)
    fi
    local target_dir="${CARGO_TARGET_DIR:-${source_dir}/target}"
    if [[ "${target_dir}" != /* ]]; then
        target_dir="${source_dir}/${target_dir}"
    fi
    export L400_TEST_BIN_DIR="${L400_TEST_BIN_DIR:-${target_dir}/debug}"
    local artifact
    for artifact in l400cmd l400-dds l400-runtime l400-session l400-bootstrap sbmjob clc c400c l400-loader examples/objects_v1_demo examples/workload_demo; do
        if [[ ! -x "${L400_TEST_BIN_DIR}/${artifact}" ]]; then
            echo "ERROR: missing test artifact: ${L400_TEST_BIN_DIR}/${artifact}" >&2
            return 1
        fi
    done
    if [[ ! -f "${L400_TEST_BIN_DIR}/libl400.a" ]]; then
        echo "ERROR: missing test runtime library: ${L400_TEST_BIN_DIR}/libl400.a" >&2
        return 1
    fi
    # Host compilers must use the archive we just checked, even with an
    # external Cargo target directory or a different installed runtime.
    export L400_LIB_PATH="${L400_TEST_BIN_DIR}"
    export L400_TEST_PREBUILT=1
}
