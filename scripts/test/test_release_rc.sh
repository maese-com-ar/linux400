#!/bin/bash
set -euo pipefail

L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
# Component-only path: no common runtime preparation, support-host scan or F09.
run_rpg_artifacts() {
    : "${RPG_TOOLCHAIN_PACKAGE:?RPG_TOOLCHAIN_PACKAGE is required for native-musl RPG qualification}"
    : "${RPG_RUSTC_PATH:?RPG_RUSTC_PATH must name the actual native-musl Rustc}"
    : "${L400_RPG_BUILD_RECEIPT:?L400_RPG_BUILD_RECEIPT must name Cargo release evidence}"
    local report_args=()
    if [[ -n "${L400_RC_EVIDENCE_DIR:-}" ]]; then
        report_args=(--report "${L400_RC_EVIDENCE_DIR}/rpg-artifact-gate.json")
    fi
    python3 -B "${L400_SRC_DIR}/scripts/build/rpg_release.py" "${report_args[@]}" gate \
        --source "${L400_SRC_DIR}" --package "${RPG_TOOLCHAIN_PACKAGE}" --build-receipt "${L400_RPG_BUILD_RECEIPT}" \
        --rustc "${RPG_RUSTC_PATH}" --readelf "${L400_RPG_READELF:-/usr/bin/readelf}" \
        --target "${TARGET_TRIPLE:-x86_64-unknown-linux-musl}"
}
if [[ "${L400_RELEASE_GATE:-all}" == "rpg-package" ]]; then
    run_rpg_artifacts
    echo "=== RPG artifact component passed; full RC NOT QUALIFIED ==="
    exit 0
fi

source "${L400_SRC_DIR}/scripts/test/common.sh"
cd "${L400_SRC_DIR}"
RUN_E2E_INSTALL="${RUN_E2E_INSTALL:-0}"
RUN_BUILD_USERSPACE="${RUN_BUILD_USERSPACE:-1}"
L400_RELEASE_GATE="${L400_RELEASE_GATE:-all}"
L400_RC_VERSION="${L400_RC_VERSION:-${VERSION:-dev}}"
L400_RC_EVIDENCE_DIR="${L400_RC_EVIDENCE_DIR:-}"

if [[ -n "${L400_RC_EVIDENCE_DIR}" ]]; then
    mkdir -p "${L400_RC_EVIDENCE_DIR}"
    exec > >(tee "${L400_RC_EVIDENCE_DIR}/release-gate.log") 2>&1
fi

write_evidence_summary() {
    [[ -n "${L400_RC_EVIDENCE_DIR}" ]] || return 0

    {
        echo "version=${L400_RC_VERSION}"
        echo "gate=${L400_RELEASE_GATE}"
        echo "run_e2e_install=${RUN_E2E_INSTALL}"
        echo "run_build_userspace=${RUN_BUILD_USERSPACE}"
        echo "source_dir=${L400_SRC_DIR}"
        echo "host_uname=$(uname -a)"
        echo "kernel_release=$(uname -r)"
        echo "arch=$(uname -m)"
        echo "rustc=$(rustc --version 2>/dev/null || echo unavailable)"
        echo "cargo=$(cargo --version 2>/dev/null || echo unavailable)"
        echo "tested_at_utc=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
        echo "reproduce=RUN_E2E_INSTALL=${RUN_E2E_INSTALL} L400_RELEASE_GATE=${L400_RELEASE_GATE} ./scripts/test/test_release_rc.sh"
    } > "${L400_RC_EVIDENCE_DIR}/release-gate.env"

    if [[ -f "${L400_SRC_DIR}/scripts/runtime/l400-support-report.sh" ]]; then
        L400_RUN_DIR="${L400_RC_EVIDENCE_DIR}/run" \
            bash "${L400_SRC_DIR}/scripts/runtime/l400-support-report.sh" \
                --write \
                --output "${L400_RC_EVIDENCE_DIR}/support-profile" \
                > "${L400_RC_EVIDENCE_DIR}/support-profile.txt" || true
    fi
}
trap write_evidence_summary EXIT

run_dev_fast() {
    echo "=== Command matrix / silent-stub gate ==="
    bash "${L400_SRC_DIR}/scripts/test/test_no_v1_silent_stubs.sh"

    echo "=== Cargo test gate ==="
    # Select test targets explicitly: Cargo's default selection also rebuilds
    # runnable examples, invalidating probes already used by native checks.
    cargo test --workspace --exclude l400-ebpf --lib --bins --tests --no-fail-fast -- --test-threads=1
    cargo test --workspace --exclude l400-ebpf --doc --no-fail-fast -- --test-threads=1
}

run_userspace() {
    if [[ "${RUN_BUILD_USERSPACE}" == "1" ]]; then
        echo "=== Building userspace ==="
        "${L400_SRC_DIR}/scripts/build/build_userspace.sh"
    else
        echo "Skipping userspace build (RUN_BUILD_USERSPACE=${RUN_BUILD_USERSPACE})"
    fi

    l400_prepare_test_artifacts
    echo "=== DDS compiler contract ==="
    python3 "${L400_SRC_DIR}/scripts/test/test_dds_compiler.py" --compiler "${L400_TEST_BIN_DIR}/l400-dds"
    echo "=== Runtime smoke scripts ==="
    "${L400_SRC_DIR}/scripts/test/test_phase1_object_core.sh"
    "${L400_SRC_DIR}/scripts/test/test_objects_v1_demo.sh"
    "${L400_SRC_DIR}/scripts/test/test_toolchain_v1_demo.sh"
    "${L400_SRC_DIR}/scripts/test/test_workload_demo.sh"
    "${L400_SRC_DIR}/scripts/test/test_admin_data_demo.sh"
    "${L400_SRC_DIR}/scripts/test/test_loader_modes.sh"
    bash "${L400_SRC_DIR}/scripts/test/test_support_profile.sh"
}

run_kernel_optional() {
    echo "=== eBPF build gate (optional toolchain) ==="
    "${L400_SRC_DIR}/scripts/test/test_ebpf_build_optional.sh"
}

run_upgrade_restore() {
    l400_prepare_test_artifacts
    echo "=== Backup/restore and upgrade gate ==="
    bash "${L400_SRC_DIR}/scripts/test/test_l400_backup_restore.sh"
    bash "${L400_SRC_DIR}/scripts/test/test_l400_upgrade_metadata.sh"
}

run_install_qemu() {
    if [[ "${RUN_E2E_INSTALL}" == "1" ]]; then
        echo "=== Running QEMU install smoke test ==="
        "${L400_SRC_DIR}/scripts/test/test_e2e_install_qemu.sh"
    else
        echo "Skipping QEMU install smoke test (set RUN_E2E_INSTALL=1 to enable)"
    fi
}

echo "=== Linux/400 RC smoke tests (${L400_RELEASE_GATE}) ==="

case "${L400_RELEASE_GATE}" in
    dev-fast)
        run_dev_fast
        ;;
    userspace)
        run_rpg_artifacts
        run_dev_fast
        run_userspace
        ;;
    kernel-optional)
        run_kernel_optional
        ;;
    install-qemu)
        run_install_qemu
        ;;
    upgrade-restore)
        run_upgrade_restore
        ;;
    all)
        run_rpg_artifacts
        run_dev_fast
        run_userspace
        run_kernel_optional
        run_upgrade_restore
        run_install_qemu
        ;;
    *)
        echo "ERROR: L400_RELEASE_GATE no soportado: ${L400_RELEASE_GATE}" >&2
        echo "Use: rpg-package, dev-fast, userspace, kernel-optional, install-qemu, upgrade-restore, all" >&2
        exit 2
        ;;
esac

echo "=== Linux/400 RC smoke tests passed ==="
