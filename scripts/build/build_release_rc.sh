#!/bin/bash
set -euo pipefail

L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
VERSION="${VERSION:-$(python3 -IB "${L400_SRC_DIR}/scripts/build/release_version.py")}"
ISO_NAME="${ISO_NAME:-linux400-${VERSION}}"
ISO_NAME="${ISO_NAME%.iso}"
OUTPUT_DIR="${OUTPUT_DIR:-${L400_SRC_DIR}/output}"
OUTPUT_DIR="$(realpath -m -- "${OUTPUT_DIR}")"
ISO_PATH="${OUTPUT_DIR}/${ISO_NAME}.iso"
RUN_RC_GATE="${RUN_RC_GATE:-1}"
ARTIFACT_PROFILE="${ARTIFACT_PROFILE:-degraded}"
export ARTIFACT_PROFILE
if [[ -n "${L400_MEDIA_TOOLS:-}" ]]; then
    tools_dir=$(realpath -e "$L400_MEDIA_TOOLS")
    [[ "$tools_dir" != *:* && -d "$tools_dir/bin" && -d "$tools_dir/OVMF" ]] || exit 2
    python3 -B "$L400_SRC_DIR/scripts/build/media_tools.py" --verify "$tools_dir"
    export PATH="$tools_dir/bin:$PATH" L400_OVMF_DIR="$tools_dir/OVMF"
fi
EVIDENCE_DIR="${L400_RC_EVIDENCE_DIR:-${OUTPUT_DIR}/rc-evidence/${VERSION}}"
EVIDENCE_DIR="$(realpath -m -- "${EVIDENCE_DIR}")"

verify_rc_source() {
    local changes
    # HEAD alone does not identify modified scripts, compiler or runtime inputs.
    changes="$(git -C "${L400_SRC_DIR}" status --porcelain --untracked-files=normal)" || return 1
    if [[ -n "$changes" ]]; then
        echo "ERROR: RC requires a clean source checkout. Use RUN_RC_GATE=0 for local builds." >&2
        return 1
    fi
}

# Qualify inputs before an expensive distribution build or evidence overwrite.
if [[ "${RUN_RC_GATE}" != "0" && "${RUN_RC_GATE}" != "1" ]]; then
    echo "ERROR: RUN_RC_GATE must be0 or1." >&2
    exit 2
fi
if [[ -z "${ISO_NAME}" || "${ISO_NAME}" == */* ]]; then
    echo "ERROR: ISO_NAME must be a nonempty filename." >&2
    exit 2
fi
if [[ "${RUN_RC_GATE}" == "1" ]]; then
    case "$ARTIFACT_PROFILE" in
        full|degraded) ;;
        *) echo "ERROR: RC requires an installable profile." >&2; exit 2 ;;
    esac
    if [[ "${RUN_E2E_INSTALL:-0}" != "1" || "${L400_RELEASE_GATE:-all}" != "all" ]]; then
        echo "ERROR: RC requires RUN_E2E_INSTALL=1 and L400_RELEASE_GATE=all; component gates do not qualify a release." >&2
        exit 2
    fi
    : "${RPG_TOOLCHAIN_PACKAGE:?RPG_TOOLCHAIN_PACKAGE is required for RC}"
    : "${RPG_RUSTC_PATH:?RPG_RUSTC_PATH is required for RC}"
    : "${L400_RPG_BUILD_RECEIPT:?L400_RPG_BUILD_RECEIPT is required for RC}"
    if [[ -e "${ISO_PATH}" || -L "${ISO_PATH}" ]]; then
        echo "ERROR: RC ISO already exists, use a fresh OUTPUT_DIR or ISO_NAME." >&2
        exit 2
    fi
    verify_rc_source
    source_commit="$(git -C "${L400_SRC_DIR}" rev-parse --verify HEAD)"
fi
if [[ -e "${EVIDENCE_DIR}" ]]; then
    echo "ERROR: evidence directory already exists; use a new path. Previous evidence preserved." >&2
    exit 2
fi

echo "=== Linux/400 Release Candidate Build ==="
echo "Version   : ${VERSION}"
echo "ISO name  : ${ISO_NAME}"
echo "Output dir: ${OUTPUT_DIR}"
echo "Evidence : ${EVIDENCE_DIR}"

mkdir -p "$(dirname "${EVIDENCE_DIR}")"
mkdir "${EVIDENCE_DIR}"

if [[ "${RUN_RC_GATE}" == "1" ]]; then
    L400_RELEASE_GATE=rpg-package L400_RC_EVIDENCE_DIR="${EVIDENCE_DIR}/prebuild" \
        "${L400_SRC_DIR}/scripts/test/test_release_rc.sh"
fi

VERSION="${VERSION}" ISO_NAME="${ISO_NAME}" OUTPUT_DIR="${OUTPUT_DIR}" \
    "${L400_SRC_DIR}/scripts/build/build_distribution.sh" 2>&1 | tee "${EVIDENCE_DIR}/build.log"

if [[ ! -f "${ISO_PATH}" || ! -s "${ISO_PATH}" || -L "${ISO_PATH}" ]]; then
    echo "ERROR: expected nonempty distribution ISO at ${ISO_PATH}." >&2
    exit 1
fi
iso_hash="$(sha256sum < "${ISO_PATH}")"
iso_hash="${iso_hash%% *}"
inventory=""
if [[ "${RUN_RC_GATE}" == "1" ]]; then
    if [[ -n "${L400_APK_CACHE:-}" ]]; then
        inventory="$EVIDENCE_DIR/components.json"
        python3 -B "$L400_SRC_DIR/scripts/build/media_inventory.py" \
            --build "$OUTPUT_DIR" --output "$inventory" --profile "$ARTIFACT_PROFILE" \
            --version "$VERSION" --source-commit "$source_commit" --iso-sha256 "$iso_hash"
        inventory_hash=$(sha256sum < "$inventory")
    fi
    L400_RC_VERSION="${VERSION}" L400_RC_EVIDENCE_DIR="${EVIDENCE_DIR}" \
        L400_RC_ISO_PATH="${ISO_PATH}" L400_RC_ISO_SHA256="${iso_hash}" \
        L400_RC_SOURCE_COMMIT="${source_commit}" \
        RUN_BUILD_USERSPACE=0 RUN_E2E_INSTALL=1 \
        "${L400_SRC_DIR}/scripts/test/test_release_rc.sh"
    python3 -B "${L400_SRC_DIR}/scripts/test/test_ci_iso_install.py" --verify-only --terminal-pair --system-recovery --maintenance --order-console \
        --iso "${ISO_PATH}" --iso-sha256 "${iso_hash}" --source-commit "${source_commit}" \
        --work-dir "${EVIDENCE_DIR}/install-qemu"
    if [[ "$ARTIFACT_PROFILE" == full ]]; then
        python3 -B "$L400_SRC_DIR/scripts/test/test_installed_kernel.py" --verify-only \
            --iso "$ISO_PATH" --install "$EVIDENCE_DIR/install-qemu" \
            --evidence-dir "$EVIDENCE_DIR/installed-kernel"
    else
        python3 -B "$L400_SRC_DIR/scripts/test/test_installed_orders.py" --verify-only \
            --iso "$ISO_PATH" --iso-sha256 "$iso_hash" \
            --evidence-dir "$EVIDENCE_DIR/installed-orders"
    fi
    verify_rc_source
    [[ "$(git -C "${L400_SRC_DIR}" rev-parse --verify HEAD)" == "${source_commit}" ]] || {
        echo "ERROR: source commit changed during RC build." >&2
        exit 1
    }
else
    echo "WARNING: RC gate skipped because RUN_RC_GATE=0"
fi

artifact_dir="${EVIDENCE_DIR}/artifacts"
mkdir -p "${artifact_dir}"
cp -- "${ISO_PATH}" "${artifact_dir}/"
if [[ -n "$inventory" ]]; then
    cp -- "$inventory" "$artifact_dir/"
    [[ "$(sha256sum < "$artifact_dir/components.json")" == "$inventory_hash" ]] || exit 1
fi
for artifact in \
    "${OUTPUT_DIR}/vmlinuz" \
    "${OUTPUT_DIR}/BOOTX64.EFI" \
    "${OUTPUT_DIR}"/initramfs-*.img
do
    if [[ -f "${artifact}" ]]; then
        cp -f "${artifact}" "${artifact_dir}/"
    fi
done

if [[ "$(sha256sum < "${artifact_dir}/${ISO_NAME}.iso")" != "${iso_hash}  -" ]]; then
    echo "ERROR: archived ISO differs from the build." >&2
    exit 1
fi
(cd "${artifact_dir}" && sha256sum -- * > "${EVIDENCE_DIR}/SHA256SUMS")

{
    echo "version=${VERSION}"
    echo "artifact_profile=${ARTIFACT_PROFILE}"
    echo "iso_name=${ISO_NAME}"
    echo "iso_sha256=${iso_hash}"
    echo "source_commit=${source_commit:-unverified}"
    echo "output_dir=${OUTPUT_DIR}"
    echo "evidence_dir=${EVIDENCE_DIR}"
    echo "run_rc_gate=${RUN_RC_GATE}"
    echo "qualification=$([[ "${RUN_RC_GATE}" == "1" ]] && echo full-rc-gates-passed || echo internal-not-qualified)"
    echo "run_e2e_install=${RUN_E2E_INSTALL:-0}"
    echo "host_uname=$(uname -a)"
    echo "built_at_utc=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "reproduce=VERSION=${VERSION} RUN_E2E_INSTALL=1 ./scripts/build/build_release_rc.sh"
} > "${EVIDENCE_DIR}/rc-manifest.env"

if [[ "${RUN_RC_GATE}" == "1" ]]; then
    echo "=== Linux/400 RC ready ==="
else
    echo "=== Linux/400 internal build complete; RC NOT QUALIFIED ==="
fi
echo "ISO: ${OUTPUT_DIR}/${ISO_NAME}.iso"
echo "Evidence: ${EVIDENCE_DIR}"
