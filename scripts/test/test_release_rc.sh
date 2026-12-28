#!/bin/bash
set -euo pipefail

L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
# Component-only path: no common runtime preparation, support-host scan or F09.
run_rpg_artifacts() {
    : "${RPG_TOOLCHAIN_PACKAGE:?RPG_TOOLCHAIN_PACKAGE is required for native-musl RPG qualification}"
    : "${RPG_RUSTC_PATH:?RPG_RUSTC_PATH must name the actual native-musl Rustc}"
    : "${L400_RPG_BUILD_RECEIPT:?L400_RPG_BUILD_RECEIPT must name Cargo release evidence}"
    if [[ -n "${L400_RPG_RUST_HOME:-}" ]]; then
        [[ "${RPG_RUSTC_PATH}" == /opt/l400/rust/bin/rustc && "${RPG_TARGET_TRIPLE:-x86_64-unknown-linux-musl}" == x86_64-unknown-linux-musl ]]
        local work="${L400_RC_EVIDENCE_DIR:-${L400_RPG_WORK:-}}"
        : "${work:?Provide a private evidence directory for native-musl qualification}"
        mkdir -p "$work"
        L400_RPG_WORK="$work" "${L400_SRC_DIR}/scripts/build/rpg_native.sh" gate
        return
    fi
    local report_args=()
    if [[ -n "${L400_RC_EVIDENCE_DIR:-}" ]]; then
        report_args=(--report "${L400_RC_EVIDENCE_DIR}/rpg-artifact-gate.json")
    fi
    python3 -B "${L400_SRC_DIR}/scripts/build/rpg_release.py" "${report_args[@]}" gate \
        --source "${L400_SRC_DIR}" --package "${RPG_TOOLCHAIN_PACKAGE}" --build-receipt "${L400_RPG_BUILD_RECEIPT}" \
        --rustc "${RPG_RUSTC_PATH}" --readelf "${L400_RPG_READELF:-/usr/bin/readelf}" \
        --target "${RPG_TARGET_TRIPLE:-${TARGET_TRIPLE:-x86_64-unknown-linux-musl}}"
}
if [[ "${L400_RELEASE_GATE:-all}" == "rpg-package" ]]; then
    run_rpg_artifacts
    echo "=== RPG artifact component passed; full RC NOT QUALIFIED ==="
    exit 0
fi

if [[ "${L400_RELEASE_GATE:-all}" == "install-qemu" && "${RUN_E2E_INSTALL:-0}" != "1" ]]; then
    echo "ERROR: install-qemu requires RUN_E2E_INSTALL=1." >&2
    exit 2
fi
if [[ "${RUN_E2E_INSTALL:-0}" == "1" && ( "${L400_RELEASE_GATE:-all}" == "all" || "${L400_RELEASE_GATE:-all}" == "install-qemu" ) ]]; then
    : "${L400_RC_ISO_PATH:?L400_RC_ISO_PATH must point to the already built ISO}"
    : "${L400_RC_ISO_SHA256:?L400_RC_ISO_SHA256 must identify that ISO}"
    L400_RC_ISO_PATH="$(realpath -e -- "${L400_RC_ISO_PATH}")"
    L400_RC_SOURCE_COMMIT="${L400_RC_SOURCE_COMMIT:-$(git -C "${L400_SRC_DIR}" rev-parse --verify HEAD)}"
    if [[ ! -f "${L400_RC_ISO_PATH}" || ! "${L400_RC_ISO_SHA256}" =~ ^[a-f0-9]{64}$ || ! "${L400_RC_SOURCE_COMMIT}" =~ ^[a-f0-9]{40}$ ]]; then
        echo "ERROR: expected ISO file, SHA-256 and exact source commit." >&2
        exit 2
    fi
    L400_RC_EVIDENCE_DIR="${L400_RC_EVIDENCE_DIR:-$(mktemp -d)}"
    L400_RC_EVIDENCE_DIR="$(realpath -m -- "${L400_RC_EVIDENCE_DIR}")"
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
        echo "iso_path=${L400_RC_ISO_PATH:-}"
        echo "iso_sha256=${L400_RC_ISO_SHA256:-}"
        echo "source_commit=${L400_RC_SOURCE_COMMIT:-}"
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

run_dev_fast() (
    # Tests start a real service. Its private directories must stay private
    # even when the calling shell uses a collaborative umask such as 0002.
    umask 077
    echo "=== Command matrix / silent-stub gate ==="
    bash "${L400_SRC_DIR}/scripts/test/test_no_v1_silent_stubs.sh"

    echo "=== Command schema, installation and RC contracts ==="
    (
        cd "${L400_SRC_DIR}/scripts/test"
        # Fixture manifests exercise their own release series and Compose defaults.
        # The enclosing media, installation and recovery gates retain the actual tag.
        unset WAIMANU_RELEASE_TAG
        L400_TEST_RUSTC="$(rustup which rustc 2>/dev/null || command -v rustc)" \
        L400_TEST_CARGO="$(rustup which cargo 2>/dev/null || command -v cargo)" \
        python3 -B -m unittest test_command_schema test_dependency_version_audit test_native_sources test_media_inventory test_media_tools test_release_attestation \
            test_installer_selection test_installer_credentials test_installer_offline test_ci_rescue_menu \
            test_installed_runtime test_installed_storage test_installed_access test_operations test_profiles test_system_image test_upgrade_catalog test_upgrade_system test_ssh_terminal_entry test_console_login_flow \
            test_alpine_build_inputs test_distribution_toolchain test_container_package_inputs \
            test_live_demo test_ptf_maintenance test_ptf_service test_github_http test_ptf_github test_savsys_transfer \
            test_ci_iso_boot_protocol test_ci_iso_install_protocol test_capacity_protocol test_candidate_review test_candidate_live test_candidate_dependencies test_recovery_reference \
            test_rpg_release_gate test_rpg_toolchain_package test_service_tools_driver test_workday_sheet \
            test_release_version test_distribution_brand test_container_terminal test_terminal_archive test_private_preview test_terminal5250 test_operational_score \
            test_public_alpha test_channels test_channel_jobs test_release_pipeline test_docker_release test_retire_previews test_distribution_notices test_oracle_maese \
            test_artifact_checkpoint test_buildscript_variant_gate test_ci_image_cache test_container_preflight \
            test_initramfs_runtime test_llvm_native_oracle test_llvm_native_retention test_rpg_variant_gate \
            test_runtime_cargo_selection test_runtime_evidence test_runtime_g06_phases test_runtime_g06_readiness \
            test_runtime_batch_deadlines test_ssh_tui_e2e_helpers test_terminal_size test_report_tui_coverage test_rpg_object_inputs test_order_close_observations \
            test_order_close_persistence_contract test_order_entry_contract test_order_entry_fault_observations \
            test_order_master_contract test_order_search_contract test_order_search_presentation \
            test_order_search_protocol test_order_terminal_contract test_native_languages_driver
    )
    echo "=== Cargo test gate ==="
    # Select test targets explicitly: Cargo's default selection also rebuilds
    # runnable examples, invalidating probes already used by native checks.
    # This host must exercise every sealed launch unavailable under Oracle's
    # AppArmor policy, including in both installation media builds.
    workspace_log="$(mktemp)"
    trap 'rm -f -- "$workspace_log"' EXIT
    python3 -B scripts/test/test_workspace.py | tee "$workspace_log"
    python3 -IB scripts/ci/oracle_libtest.py --verify-release "$workspace_log"
    if [[ "$L400_RELEASE_GATE" == userspace || "$L400_RELEASE_GATE" == all ]]; then
        echo "=== Service tool source generation and artifact contracts ==="
        python3 -B scripts/test/qualify_service_tools.py
    fi
    cargo test --locked --workspace --exclude l400-ebpf --doc --no-fail-fast -- --test-threads=1
    bash "${L400_SRC_DIR}/scripts/test/test_standalone.sh"
)

run_userspace() {
    if [[ "${RUN_BUILD_USERSPACE}" == "1" ]]; then
        echo "=== Building userspace ==="
        "${L400_SRC_DIR}/scripts/build/build_userspace.sh"
    else
        echo "Skipping userspace build (RUN_BUILD_USERSPACE=${RUN_BUILD_USERSPACE})"
    fi

    l400_prepare_test_artifacts
    echo "=== Native host terminal and fragmented keys ==="
    python3 -B "${L400_SRC_DIR}/scripts/test/test_native_terminal.py" \
        --binary "${L400_TEST_BIN_DIR}/os400-tui" \
        --evidence "${L400_RC_EVIDENCE_DIR:-$(mktemp -d)}/native-terminal.json"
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
        local accel="${L400_QEMU_ACCEL:-tcg}"
        local -a requirements=()
        if [[ "${ARTIFACT_PROFILE:-degraded}" == full ]]; then
            requirements+=(--require-kernel)
        fi
        if [[ "$L400_RELEASE_GATE" == all ]]; then
            requirements+=(--terminal-pair --system-recovery --maintenance --order-console)
        fi
        echo "=== Offline UEFI install and runtime persistence in ${L400_RC_EVIDENCE_DIR}/install-qemu ==="
        echo "=== Packaged live and installed console entry points ==="
        "${L400_SRC_DIR}/scripts/test/test_console_login_flow.sh" \
            --iso "$L400_RC_ISO_PATH" --iso-sha256 "$L400_RC_ISO_SHA256" \
            --profile "${ARTIFACT_PROFILE:-degraded}"
        if [[ "$L400_RELEASE_GATE" == all ]]; then
            local live=(--accel "$accel" --iso "$L400_RC_ISO_PATH"
                        --iso-sha256 "$L400_RC_ISO_SHA256" --source-commit "$L400_RC_SOURCE_COMMIT")
            echo "=== Default offline live login ==="
            python3 -B "$L400_SRC_DIR/scripts/test/test_ci_iso_boot.py" "${live[@]}" \
                --work-dir "$L400_RC_EVIDENCE_DIR/live"
            if [[ "${ARTIFACT_PROFILE:-degraded}" != full ]]; then
                echo "=== Ephemeral live PostgreSQL batch and result ==="
                python3 -B "$L400_SRC_DIR/scripts/test/test_ci_iso_boot.py" "${live[@]}" \
                    --postgres-demo --work-dir "$L400_RC_EVIDENCE_DIR/live-postgres"
            fi
        fi
        python3 -B "${L400_SRC_DIR}/scripts/test/test_ci_iso_install.py" \
            --accel "$accel" "${requirements[@]}" \
            --iso "${L400_RC_ISO_PATH}" --iso-sha256 "${L400_RC_ISO_SHA256}" \
            --source-commit "${L400_RC_SOURCE_COMMIT}" --work-dir "${L400_RC_EVIDENCE_DIR}/install-qemu"
        if [[ "${ARTIFACT_PROFILE:-degraded}" == full ]]; then
            python3 -B "${L400_SRC_DIR}/scripts/test/test_installed_kernel.py" --accel "$accel" \
                --iso "$L400_RC_ISO_PATH" --install "$L400_RC_EVIDENCE_DIR/install-qemu" \
                --evidence-dir "$L400_RC_EVIDENCE_DIR/installed-kernel"
        elif [[ "${ARTIFACT_PROFILE:-degraded}" == degraded && "$L400_RELEASE_GATE" == all ]]; then
            python3 -B "${L400_SRC_DIR}/scripts/test/test_installed_orders.py" \
                --iso "$L400_RC_ISO_PATH" --iso-sha256 "$L400_RC_ISO_SHA256" \
                --evidence-dir "$L400_RC_EVIDENCE_DIR/installed-orders"
            if [[ "$accel" == kvm ]]; then
                echo "=== Degraded application on the installed KVM snapshot ==="
                python3 -B "${L400_SRC_DIR}/scripts/test/test_installed_capacity.py" --degraded-orders \
                    --iso "$L400_RC_ISO_PATH" --install "$L400_RC_EVIDENCE_DIR/install-qemu" \
                    --evidence-dir "$L400_RC_EVIDENCE_DIR/installed-degraded"
            fi
        fi
    else
        echo "Skipping QEMU install smoke test. RC NOT QUALIFIED."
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
        echo "ERROR: unsupported L400_RELEASE_GATE: ${L400_RELEASE_GATE}" >&2
        echo "Use: rpg-package, dev-fast, userspace, kernel-optional, install-qemu, upgrade-restore, all" >&2
        exit 2
        ;;
esac

if [[ "$L400_RELEASE_GATE" == all && "$RUN_E2E_INSTALL" == 1 ]]; then
    echo "=== Linux/400 RC smoke tests passed ==="
else
    echo "=== Linux/400 component checks finished ($L400_RELEASE_GATE). RC NOT QUALIFIED. ==="
fi
