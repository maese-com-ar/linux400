#!/bin/bash
# build_userspace.sh - Compila y empaqueta el userspace Linux/400 para live/install

set -euo pipefail

L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
OUTPUT_DIR="${OUTPUT_DIR:-${L400_SRC_DIR}/output}"
TARGET_TRIPLE="${TARGET_TRIPLE:-x86_64-unknown-linux-musl}"
PROFILE="${PROFILE:-release}"
USERSPACE_DIR="${OUTPUT_DIR}/userspace"
BIN_DIR="${USERSPACE_DIR}/bin"
LIB_DIR="${USERSPACE_DIR}/lib"
INCLUDE_DIR="${USERSPACE_DIR}/include"
HOOKS_DIR="${USERSPACE_DIR}/hooks"
LOG_DIR="${USERSPACE_DIR}/logs"
ENABLE_CLC_LLVM="${ENABLE_CLC_LLVM:-0}"
ARTIFACT_PROFILE="${ARTIFACT_PROFILE:-degraded}"

case "${PROFILE}" in
    debug|release) ;;
    *) echo "ERROR: PROFILE debe ser debug o release." >&2; exit 2 ;;
esac
case "${ARTIFACT_PROFILE}" in
    dev|degraded|full) ;;
    *) echo "ERROR: ARTIFACT_PROFILE debe ser dev, degraded o full." >&2; exit 2 ;;
esac

mkdir -p "${BIN_DIR}" "${LIB_DIR}" "${INCLUDE_DIR}" "${HOOKS_DIR}" "${LOG_DIR}"
# A profile marker is published only after all required artifacts exist.
rm -f "${USERSPACE_DIR}/profile"

COMMAND_BINARIES=(
    WRKSYSSTS
    WRKACTJOB
    WRKUSRJOB
    HLDJOBQ
    RLSJOBQ
    CHGJOBQ
    CHGJOB
    STRSBS
    ENDSBS
    CHGSBSD
    RCVJOB
    DSPJOBLOG
    WRKJOB
    WRKJOBQ
    WRKSBS
    DSPSBS
    HLDJOB
    RLSJOB
    ENDJOB
    WRKSYSVAL
    DSPLOG
    DSPCMD
    WRKCMD
    CRTCMD
    WRKUSRPRF
    DSPUSRPRF
    CRTUSRPRF
    CHGUSRPRF
    DLTUSRPRF
    CHGSYSVAL
    L400OPS
    CRTAUTL
    DSPAUTL
    ADDAUTLE
    CHGAUTLE
    RMVAUTLE
    DLTAUTL
    WRKSAVF
    SAVOBJ
    DSPSAVF
    RSTOBJ
    SAVLIB
    RSTLIB
    WRKSPLF
    WRKOUTQ
    DSPOUTQ
    HLDOUTQ
    RLSOUTQ
    CRTOUTQ
    DLTOUTQ
    DSPSPLF
    CHGSPLFA
    DLTSPLF
    PWRDWNSYS
    SBMJOB
    L400DSPCUR
    L400CTLCUR
    WRKOBJ
    DLTOBJ
    CPYOBJ
    DSPOBJD
    CHGOBJD
    DSPOBJAUT
    CHKOBJAUT
    CHKOBJINT
    GRTOBJAUT
    RVKOBJAUT
    DSPPGM
    DSPPOLICY
    DSPAUD
    CRTLIB
    WRKLIB
    DSPLIB
    DLTLIB
    ADDLIBLE
    RMVLIBLE
    CHGLIBL
    DSPLIBL
    CHGCURLIB
    RNMOBJ
    CRTPGM
    CRTCMOD
    CRTCLMOD
    CRTCBLMOD
    CRTCLPGM
    CRTCBLPGM
    CRTRPGPGM
    CALL
    CRTMNU
    DSPMNU
    GO
    SIGNOFF
    STRPDM
    STRSEU
    STRSQL
    RUNSQL
    STRCMTCTL
    COMMIT
    ROLLBACK
    WRKMBRPDM
    DLTMBR
    CPYMBR
    CHGMBRD
    CRTPF
    CRTLF
    DSPPFM
    DSPFFD
    DSPFD
    DSPDBR
    CRTSRCPF
    CPYSRCF
    CHGPFM
    RMVM
    OVRDBF
    DLTOVR
    DSPOVR
    CLRPFM
    ADDPFM
    WRTPFM
    CRTDTAQ
    SNDDTAQ
    RCVDTAQ
    DSPDTAQ
)

echo "=== Compilando userspace Linux/400 ==="
echo "Target : ${TARGET_TRIPLE}"
echo "Perfil : ${PROFILE}"
echo "Modo   : ${ARTIFACT_PROFILE}"

if ! rustc -vV | grep -Fxq "host: ${TARGET_TRIPLE}" &&
   ! rustup target list --installed | grep -Fxq "${TARGET_TRIPLE}"; then
    echo ">> Instalando target Rust ${TARGET_TRIPLE}..."
    rustup target add "${TARGET_TRIPLE}"
fi

cd "${L400_SRC_DIR}"

COMMON_CARGO_ARGS=(--locked --target "${TARGET_TRIPLE}")
if [ "${PROFILE}" = "release" ]; then
    COMMON_CARGO_ARGS+=(--release)
fi


# One Cargo invocation resolves and builds the complete userspace graph.
if [ "${ENABLE_CLC_LLVM}" = "1" ]; then
    COMMON_CARGO_ARGS+=(--features clc/llvm-backend)
fi
cargo build --workspace --exclude l400-ebpf --lib --bins "${COMMON_CARGO_ARGS[@]}"

TARGET_BASE="${CARGO_TARGET_DIR:-${L400_SRC_DIR}/target}"
if [[ "${TARGET_BASE}" != /* ]]; then
    TARGET_BASE="${L400_SRC_DIR}/${TARGET_BASE}"
fi
TARGET_DIR="${TARGET_BASE}/${TARGET_TRIPLE}/${PROFILE}"

copy_required() {
    local src="$1"
    local dst="$2"

    if [ ! -f "${src}" ]; then
        echo "ERROR: artefacto requerido no encontrado: ${src}" >&2
        exit 1
    fi

    cp "${src}" "${dst}"
}

copy_optional() {
    local src="$1"
    local dst="$2"

    if [ -f "${src}" ]; then
        cp "${src}" "${dst}"
    else
        echo "WARNING: artefacto opcional no encontrado: ${src}"
    fi
}

find_artifact() {
    local name="$1"
    local candidate

    for candidate in \
        "${TARGET_DIR}/${name}" \
        "${TARGET_DIR}/deps/${name}"; do
        if [ -f "${candidate}" ]; then
            echo "${candidate}"
            return 0
        fi
    done

    return 1
}

run_ebpf_build() {
    local log_file="$1"
    shift

    if "$@" >"${log_file}" 2>&1; then
        return 0
    fi

    return 1
}

copy_required "${TARGET_DIR}/os400-tui" "${BIN_DIR}/os400-tui"
copy_required "${TARGET_DIR}/l400-loader" "${BIN_DIR}/l400-loader"
copy_required "${TARGET_DIR}/c400c" "${BIN_DIR}/c400c"
copy_required "${TARGET_DIR}/cob400c" "${BIN_DIR}/cob400c"
copy_required "${TARGET_DIR}/clc" "${BIN_DIR}/clc"
copy_required "${TARGET_DIR}/l400cmd" "${BIN_DIR}/l400cmd"
copy_required "${TARGET_DIR}/l400-runtime" "${BIN_DIR}/l400-runtime"
copy_required "${TARGET_DIR}/l400-session" "${BIN_DIR}/l400-session"
copy_required "${TARGET_DIR}/l400-dds" "${BIN_DIR}/l400-dds"
copy_required "${TARGET_DIR}/sbmjob" "${BIN_DIR}/sbmjob"
copy_required "${TARGET_DIR}/l400-bootstrap" "${BIN_DIR}/l400-bootstrap"
copy_required "${TARGET_DIR}/l400-pg-backup" "${BIN_DIR}/l400-pg-backup"
copy_required "${TARGET_DIR}/l400-spool-backup" "${BIN_DIR}/l400-spool-backup"
copy_required "${TARGET_DIR}/l400-dtaq-backup" "${BIN_DIR}/l400-dtaq-backup"
copy_required "${TARGET_DIR}/l400-dtaara-backup" "${BIN_DIR}/l400-dtaara-backup"
copy_required "${TARGET_DIR}/l400-message-backup" "${BIN_DIR}/l400-message-backup"
copy_required "${TARGET_DIR}/l400-order-entry-demo" "${BIN_DIR}/l400-order-entry-demo"
copy_required "${TARGET_DIR}/l400-order-close-demo" "${BIN_DIR}/l400-order-close-demo"
copy_required "${TARGET_DIR}/l400-ptf-create" "${BIN_DIR}/l400-ptf-create"
python3 -I -B "${L400_SRC_DIR}/scripts/build/build_ptf_server.py" "${BIN_DIR}/l400-ptf-server"
python3 -I -B "${L400_SRC_DIR}/scripts/build/build_ptf_server.py" --tool savsys "${BIN_DIR}/l400-savsys-transfer"
copy_required "$(find_artifact libl400.a)" "${LIB_DIR}/libl400.a"
copy_required "${L400_SRC_DIR}/libl400/include/l400_runtime.h" "${INCLUDE_DIR}/l400_runtime.h"
copy_required "${L400_SRC_DIR}/libl400/include/l400_service_v1.h" "${INCLUDE_DIR}/l400_service_v1.h"
copy_required "${L400_SRC_DIR}/libl400/include/l400-runtime.cpy" "${INCLUDE_DIR}/l400-runtime.cpy"
if libl400_so="$(find_artifact libl400.so 2>/dev/null)"; then
    copy_optional "${libl400_so}" "${LIB_DIR}/libl400.so"
fi

for command_name in "${COMMAND_BINARIES[@]}"; do
    ln -sf l400cmd "${BIN_DIR}/${command_name}"
done

# The installer consumes the verified RPG fragment when provisioning a new
# system. Staging alone must not change an active runtime or bootstrap QSYS.
if [ -n "${RPG_TOOLCHAIN_PACKAGE:-}" ]; then
    : "${RPG_RUSTC_PATH:?RPG_RUSTC_PATH must name the intended installed Rustc explicitly}"
    python3 "${L400_SRC_DIR}/scripts/build/package_rpg_toolchain.py" stage \
        --package "${RPG_TOOLCHAIN_PACKAGE}" --destination "${USERSPACE_DIR}/rpg" \
        --target "${RPG_TARGET_TRIPLE:-${TARGET_TRIPLE}}"
    python3 "${L400_SRC_DIR}/scripts/build/package_rpg_toolchain.py" candidate \
        --package "${USERSPACE_DIR}/rpg" --prefix /opt/l400/rpg \
        --rustc-path "${RPG_RUSTC_PATH}" --output "${USERSPACE_DIR}/rpg-toolchain.candidate.json"
fi

# Only full images require kernel bytecode. Other profiles can opt in explicitly.
BUILD_EBPF="${BUILD_EBPF:-0}"
if [ "${ARTIFACT_PROFILE}" = "full" ]; then
    BUILD_EBPF=1
fi
rm -f "${HOOKS_DIR}/l400-ebpf"
if [ "${BUILD_EBPF}" = "1" ]; then
    echo ">> Compilando bytecode eBPF..."
    BPF_TOOLCHAIN="${BPF_TOOLCHAIN:-nightly}"
    EBPF_LOG="${LOG_DIR}/l400-ebpf.log"
    if run_ebpf_build "${EBPF_LOG}" \
        cargo "+${BPF_TOOLCHAIN}" build --locked -Z build-std=core \
            --manifest-path "${L400_SRC_DIR}/l400-ebpf/Cargo.toml" \
            --target bpfel-unknown-none --release; then
        copy_required \
            "${TARGET_BASE}/bpfel-unknown-none/release/l400-ebpf" \
            "${HOOKS_DIR}/l400-ebpf"
    else
        echo "ERROR: no se pudo compilar eBPF. Ver ${EBPF_LOG}." >&2
        exit 1
    fi
fi

printf 'artifact_profile=%s\n' "${ARTIFACT_PROFILE}" > "${USERSPACE_DIR}/profile"
echo "=== Userspace listo ==="
find "${USERSPACE_DIR}" -maxdepth 2 -type f | sort
