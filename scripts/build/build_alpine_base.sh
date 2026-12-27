#!/bin/bash
# build_alpine_base.sh - Assemble the Linux/400 Alpine root file system

set -euo pipefail

ALPINE_RELEASE="${ALPINE_RELEASE:-3.25.1}"
ALPINE_VERSION="${ALPINE_VERSION:-${ALPINE_RELEASE%.*}}"
if [[ ! "${ALPINE_RELEASE}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || \
    [[ "${ALPINE_VERSION}" != "${ALPINE_RELEASE%.*}" ]]; then
    echo "ERROR: ALPINE_VERSION must match the major.minor of ALPINE_RELEASE." >&2
    exit 2
fi
ARCH="${ARCH:-x86_64}"
L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
OUTPUT_DIR="${OUTPUT_DIR:-${L400_SRC_DIR}/output}"
ROOTFS_DIR="${ROOTFS_DIR:-${OUTPUT_DIR}/rootfs-build}"
USERSPACE_DIR="${OUTPUT_DIR}/userspace"
RECOVERY_TOOLS="${L400_RECOVERY_TOOLS:-$OUTPUT_DIR/recovery-tools}"
RUNTIME_DIR="${L400_SRC_DIR}/scripts/runtime"
MINIROOT="alpine-minirootfs-${ALPINE_RELEASE}-${ARCH}.tar.gz"
MINIROOT_URL="https://dl-cdn.alpinelinux.org/alpine/v${ALPINE_VERSION}/releases/${ARCH}/${MINIROOT}"
# SHA-256 from the corresponding Alpine v3.25 releases/<arch>/latest-releases.yaml.
case "${ALPINE_RELEASE}/${ARCH}" in
    3.25.1/x86_64) MINIROOT_SHA256=b1382140c8e6c1b83d2aa7a1e2f1ea96d049110e9e75f79ea64af63ec0fa5a53 ;;
    3.25.1/aarch64) MINIROOT_SHA256=ec3045bc27d4fdb0a6f4405f7f8a71058477832225c03f853f062e949d442964 ;;
    *) MINIROOT_SHA256="${ALPINE_MINIROOT_SHA256:-}" ;;
esac
ROOTFS_USERSPACE_BINARIES=(
    os400-tui l400-loader c400c cob400c l400-dds clc l400cmd
    l400-runtime l400-session sbmjob l400-bootstrap l400-pg-backup l400-spool-backup l400-dtaq-backup l400-dtaara-backup l400-message-backup
    l400-order-entry-demo l400-order-close-demo l400-ptf-create
)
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

DIST_NOTICES=(LICENSE NOTICE)
DIST_LOGO=branding/waimanu-linux.png

require_distribution_logo() {
    local path="$L400_SRC_DIR/$DIST_LOGO"
    if [[ ! -f $path || -L $path || ! -s $path || -L $L400_SRC_DIR/branding ]]; then
        echo "ERROR: expected a regular, nonempty distribution logo: $DIST_LOGO" >&2
        return 1
    fi
}

require_distribution_notices() {
    local name path
    for name in "${DIST_NOTICES[@]}"; do
        path="$L400_SRC_DIR/$name"
        if [[ ! -f $path || -L $path || ! -s $path ]]; then
            echo "ERROR: expected a regular, nonempty distribution notice: $name" >&2
            return 1
        fi
    done
}

require_rootfs_builder() {
    local tool
    for tool in apk chroot; do
        if ! command -v "${tool}" >/dev/null 2>&1; then
            echo "ERROR: ${tool} is required; an incomplete rootfs will not be published." >&2
            return 1
        fi
    done
}

verify_minrootfs() {
    local digest
    [ -f "$1" ] && [ ! -L "$1" ] || return 1
    digest="$(sha256sum < "$1")" || return 1
    [[ "${digest%% *}" == "${MINIROOT_SHA256}" ]] && tar -tzf "$1" >/dev/null 2>&1
}

download_minrootfs() {
    if [[ ! "${MINIROOT_SHA256}" =~ ^[0-9a-f]{64}$ ]]; then
        echo "ERROR: set ALPINE_MINIROOT_SHA256 for a custom Alpine release or architecture." >&2
        return 1
    fi
    mkdir -p "${OUTPUT_DIR}"

    if [ -e "${OUTPUT_DIR}/${MINIROOT}" ] || [ -L "${OUTPUT_DIR}/${MINIROOT}" ]; then
        if ! verify_minrootfs "${OUTPUT_DIR}/${MINIROOT}"; then
            echo "ERROR: cached Alpine minirootfs is invalid; preserved ${OUTPUT_DIR}/${MINIROOT}." >&2
            return 1
        fi
        return 0
    fi

    local temporary
    temporary="$(mktemp "${OUTPUT_DIR}/.${MINIROOT}.XXXXXX")"
    echo ">> Downloading Alpine minirootfs..."
    if command -v curl >/dev/null 2>&1; then
        if ! curl --fail --location --proto '=https' --tlsv1.2 -o "${temporary}" "${MINIROOT_URL}"; then
            rm -f "${temporary}"
            return 1
        fi
    elif command -v wget >/dev/null 2>&1; then
        if ! wget -O "${temporary}" "${MINIROOT_URL}"; then
            rm -f "${temporary}"
            return 1
        fi
    else
        rm -f "${temporary}"
        echo "ERROR: curl or wget is required to download Alpine." >&2
        return 1
    fi
    if ! verify_minrootfs "${temporary}"; then
        rm -f "${temporary}"
        echo "ERROR: Alpine minirootfs digest or archive verification failed." >&2
        return 1
    fi
    mv "${temporary}" "${OUTPUT_DIR}/${MINIROOT}"
}

userspace_inputs_available() {
    local binary
    for binary in "${ROOTFS_USERSPACE_BINARIES[@]}"; do
        [ -x "${USERSPACE_DIR}/bin/${binary}" ] || return 1
    done
    [ -s "${USERSPACE_DIR}/profile" ] && \
        [ -f "${USERSPACE_DIR}/lib/libl400.a" ] && \
        [ -f "${USERSPACE_DIR}/include/l400_runtime.h" ] && \
        [ -f "${USERSPACE_DIR}/include/l400_service_v1.h" ] && \
        [ -f "${USERSPACE_DIR}/include/l400-runtime.cpy" ]
}

ensure_userspace() {
    if ! userspace_inputs_available; then
        "${L400_SRC_DIR}/scripts/build/build_userspace.sh" || return $?
    fi
    if ! userspace_inputs_available; then
        echo "ERROR: required userspace artifacts are missing; previous rootfs is preserved." >&2
        return 1
    fi
}

maybe_install_extra_packages() {
    if ! command -v apk >/dev/null 2>&1; then
        echo "ERROR: apk is required to install the distribution runtime and toolchain." >&2
        return 1
    fi

    local packages=(
        alpine-base
        busybox
        bash
        openssh
        openssl
        attr
        tzdata
        util-linux
        sfdisk
        mount
        umount
        kmod
        e2fsprogs
        dosfstools
        mtools
        postgresql19
        postgresql19-client
        python3
        python3-zstd
        gcc
        musl-dev
        gnucobol
    )
    if [[ -d "${USERSPACE_DIR}/rpg" && -z "${L400_RPG_RUST_HOME:-}" ]]; then
        packages+=(rust)
    fi
    if [[ -f "${USERSPACE_DIR}/profile" ]] && grep -qx 'artifact_profile=full' "${USERSPACE_DIR}/profile"; then
        packages+=(zfs)
    fi

    local repositories="${ROOTFS_DIR}/etc/apk/repositories"
    local upstream="https://dl-cdn.alpinelinux.org/alpine/v${ALPINE_VERSION}"
    local apk_args=(--root "${ROOTFS_DIR}" --arch "${ARCH}")
    if [[ -n "${L400_APK_CACHE:-}" ]]; then
        # Signed indexes and packages are still verified by apk, using the
        # keys from the verified minirootfs. Never fall back to the network.
        local cache="${L400_APK_CACHE%/}" repo
        for repo in main community; do
            if [[ ! "$cache" =~ ^/[a-zA-Z0-9_./-]+$ || ! -s "$cache/$repo/$ARCH/APKINDEX.tar.gz" ]]; then
                echo "ERROR: missing local Alpine index for $repo/$ARCH." >&2
                return 1
            fi
        done
        printf '%s/main\n%s/community\n' "$cache" "$cache" > "$repositories"
        apk_args+=(--no-network)
    else
        printf '%s/main\n%s/community\n' "$upstream" "$upstream" > "$repositories"
        apk "${apk_args[@]}" update || return $?
    fi
    # A pinned minirootfs may predate package fixes in this same stable
    # branch. Upgrade the target, including its own apk-tools, never the host.
    apk "${apk_args[@]}" upgrade --no-self-upgrade || return $?
    apk "${apk_args[@]}" add "${packages[@]}" || return $?
    local older
    older=$(apk "${apk_args[@]}" -q version -l '<') || return $?
    if [[ -n "$older" ]]; then
        printf 'ERROR: target packages behind the Alpine index\n%s\n' "$older" >&2
        return 1
    fi
    printf '%s/main\n%s/community\n' "$upstream" "$upstream" > "$repositories"
}

ensure_default_user() {
    local passwd_file="${ROOTFS_DIR}/etc/passwd"
    local shadow_file="${ROOTFS_DIR}/etc/shadow"
    local group_file="${ROOTFS_DIR}/etc/group"
    local session_shell="/usr/local/bin/l400-session"
    local default_user="qsecofr"

    mkdir -p "${ROOTFS_DIR}/home/${default_user}"
    # Only enrolled terminal accounts receive access to the service socket.
    chroot "${ROOTFS_DIR}" /bin/busybox addgroup -S l400users

    # Ensure qsecofr is root (uid=0, gid=0)
    sed -i '/^l400:/d' "${group_file}" 2>/dev/null || true
    if grep -q "^${default_user}:" "${group_file}" 2>/dev/null; then
        sed -i "s#^${default_user}:[^:]*:[^:]*#${default_user}:x:0#" "${group_file}"
    else
        echo "${default_user}:x:0:" >> "${group_file}"
    fi

    sed -i '/^l400:/d;/^root:/d' "${passwd_file}" 2>/dev/null || true
    if grep -q "^${default_user}:" "${passwd_file}" 2>/dev/null; then
        sed -i "s#^${default_user}:[^:]*:[^:]*:[^:]*:[^:]*:[^:]*:.*#${default_user}:x:0:0:Linux/400 Security Officer:/home/${default_user}:${session_shell}#" \
            "${passwd_file}"
    else
        echo "${default_user}:x:0:0:Linux/400 Security Officer:/home/${default_user}:${session_shell}" >> "${passwd_file}"
    fi

    sed -i '/^l400:/d;/^root:/d' "${shadow_file}" 2>/dev/null || true
    if ! grep -q "^${default_user}:" "${shadow_file}" 2>/dev/null; then
        # Default password: l400
        echo "${default_user}:\$5\$0PUnB4kNAIWwK67r\$v3YFQYo9crkPTFaBSm69uMWk6RaAIaSsNrc2rvpwAd1:20000:0:99999:7:::" >> "${shadow_file}"
    fi
}

stage_optional_rpg_toolchain() {
    [ -e "${USERSPACE_DIR}/rpg" ] || return 0
    local expected_target
    expected_target="${RPG_TARGET_TRIPLE:-${TARGET_TRIPLE:-${ARCH}-unknown-linux-musl}}"
    case "${ARCH}/${expected_target}" in
        x86_64/x86_64-unknown-linux-musl|x86_64/x86_64-alpine-linux-musl|\
        aarch64/aarch64-unknown-linux-musl|aarch64/aarch64-alpine-linux-musl) ;;
        *) echo "ERROR: unsupported native RPG architecture ${ARCH}/${expected_target}." >&2; return 1 ;;
    esac
    : "${RPG_RUSTC_PATH:?RPG_RUSTC_PATH must name the intended installed Rustc explicitly}"
    # Verify the native ABI before copying; a GNU Cloud package is not Alpine.
    python3 "${L400_SRC_DIR}/scripts/build/package_rpg_toolchain.py" verify \
        --package "${USERSPACE_DIR}/rpg" --target "${expected_target}" || return
    mkdir -p "${ROOTFS_DIR}/opt/l400"
    python3 "${L400_SRC_DIR}/scripts/build/package_rpg_toolchain.py" stage \
        --package "${USERSPACE_DIR}/rpg" --destination "${ROOTFS_DIR}/opt/l400/rpg" \
        --target "${expected_target}" || return
    if [[ -n "${L400_RPG_RUST_HOME:-}" ]]; then
        [[ "$RPG_RUSTC_PATH" == /opt/l400/rust/bin/rustc ]] || return 1
        python3 -B "${L400_SRC_DIR}/scripts/build/stage_rpg_sdk.py" \
            --sdk "$L400_RPG_RUST_HOME" --target "$expected_target" \
            --package "$USERSPACE_DIR/rpg" --pin "$L400_SRC_DIR/rust-toolchain.toml" \
            --destination "$ROOTFS_DIR/opt/l400/rust" || return
    elif [[ "$RPG_RUSTC_PATH" != /usr/bin/rustc ]]; then
        echo 'Expected the Alpine package or an explicit native SDK' >&2
        return 1
    fi
    python3 -B - "$ROOTFS_DIR$RPG_RUSTC_PATH" "$USERSPACE_DIR/rpg/manifest.json" <<'VERIFY' || return
import hashlib, json, sys
from pathlib import Path
rustc, manifest = map(Path, sys.argv[1:])
if rustc.is_symlink() or hashlib.sha256(rustc.read_bytes()).hexdigest() != json.loads(manifest.read_text())["rustc"]["sha256"]:
    raise SystemExit("Installed Rustc differs from the release package")
VERIFY
    python3 "${L400_SRC_DIR}/scripts/build/package_rpg_toolchain.py" candidate \
        --package "${ROOTFS_DIR}/opt/l400/rpg" --prefix /opt/l400/rpg \
        --rustc-path "${RPG_RUSTC_PATH}" --output "${ROOTFS_DIR}/opt/l400/rpg-toolchain.candidate.json"
}

install_userspace() (
    # A private Git checkout can have 0600/0700 source modes. Set the
    # distribution modes inside this stage, without changing source files.
    umask 022
    echo ">> Installing Linux/400 userspace..."
    local binary name
    require_distribution_notices || return $?
    install -d -m 0755 "$ROOTFS_DIR/usr/share/doc/linux400" || return $?
    for name in "${DIST_NOTICES[@]}"; do
        install -m 0644 "$L400_SRC_DIR/$name" "$ROOTFS_DIR/usr/share/doc/linux400/$name" || return $?
    done

    mkdir -p \
        "${ROOTFS_DIR}/opt/l400/bin" \
        "${ROOTFS_DIR}/opt/l400/hooks" \
        "${ROOTFS_DIR}/opt/l400/scripts" \
        "${ROOTFS_DIR}/lib/l400" \
        "${ROOTFS_DIR}/usr/local/bin" \
        "${ROOTFS_DIR}/usr/include" \
        "${ROOTFS_DIR}/usr/share/gnucobol/copy" \
        "${ROOTFS_DIR}/usr/local/sbin" \
        "${ROOTFS_DIR}/etc/profile.d" \
        "${ROOTFS_DIR}/etc" \
        "${ROOTFS_DIR}/var/lib/l400" \
        "${ROOTFS_DIR}/l400"

    cp "${RUNTIME_DIR}/live-demo-toolchain.json" "${ROOTFS_DIR}/opt/l400/live-demo-toolchain.json"
    chmod 600 "${ROOTFS_DIR}/opt/l400/live-demo-toolchain.json"
    stage_optional_rpg_toolchain
    cp "${USERSPACE_DIR}/profile" "${ROOTFS_DIR}/opt/l400/profile"
    python3 -IB "${L400_SRC_DIR}/scripts/build/release_version.py" \
        --source "${L400_SRC_DIR}" --stage "${ROOTFS_DIR}/opt/l400"
    chmod 644 "${ROOTFS_DIR}/opt/l400/"{profile,base-version,release-version}
    install -m 0755 "${RUNTIME_DIR}/l400_live_demo.py" "${ROOTFS_DIR}/usr/local/bin/l400-live-demo"

    for binary in "${ROOTFS_USERSPACE_BINARIES[@]}"; do
        cp "${USERSPACE_DIR}/bin/${binary}" "${ROOTFS_DIR}/opt/l400/bin/"
        chmod 755 "${ROOTFS_DIR}/opt/l400/bin/${binary}"
    done
    install -m 0644 "${USERSPACE_DIR}/include/l400_runtime.h" "${ROOTFS_DIR}/usr/include/"
    install -m 0644 "${USERSPACE_DIR}/include/l400_service_v1.h" "${ROOTFS_DIR}/usr/include/"
    install -m 0644 "${USERSPACE_DIR}/include/l400-runtime.cpy" "${ROOTFS_DIR}/usr/include/"
    install -m 0644 "${USERSPACE_DIR}/include/l400-runtime.cpy" "${ROOTFS_DIR}/usr/share/gnucobol/copy/"
    install -m 0644 "${USERSPACE_DIR}/lib/libl400.a" "${ROOTFS_DIR}/lib/l400/"
    if [ -f "${USERSPACE_DIR}/lib/libl400.so" ]; then
        install -m 0644 "${USERSPACE_DIR}/lib/libl400.so" "${ROOTFS_DIR}/lib/l400/"
    fi

    if [ -f "${USERSPACE_DIR}/hooks/l400-ebpf" ]; then
        cp "${USERSPACE_DIR}/hooks/l400-ebpf" "${ROOTFS_DIR}/opt/l400/hooks/"
        chmod 644 "${ROOTFS_DIR}/opt/l400/hooks/l400-ebpf"
    fi

    install -m 0755 "${RUNTIME_DIR}/l400-session.sh" "${ROOTFS_DIR}/usr/local/bin/l400-session"
    install -m 0755 "${RUNTIME_DIR}/l400-console-autologin.sh" "${ROOTFS_DIR}/usr/local/bin/l400-console-autologin"
    install -m 0755 "${RUNTIME_DIR}/l400-installer.sh" "${ROOTFS_DIR}/usr/local/bin/l400-installer"
    install -m 0755 "${RUNTIME_DIR}/l400-support-report.sh" "${ROOTFS_DIR}/usr/local/bin/l400-support-report"
    install -m 0755 "${RUNTIME_DIR}/l400-upgrade-check.sh" "${ROOTFS_DIR}/usr/local/bin/l400-upgrade-check"
    install -m 0755 "${RUNTIME_DIR}/l400-migrate.sh" "${ROOTFS_DIR}/usr/local/bin/l400-migrate"
    install -m 0755 "${RUNTIME_DIR}/l400-runtime-installed.sh" "${ROOTFS_DIR}/usr/local/sbin/l400-runtime-installed"
    install -m 0755 "${RUNTIME_DIR}/install_linux400.sh" "${ROOTFS_DIR}/usr/local/sbin/install-linux400"

    # Keep build tooling, test guests and their synthetic accounts off the medium.
    mkdir -p "${ROOTFS_DIR}/opt/l400/scripts/runtime"
    install -m 0644 "${RUNTIME_DIR}"/*.{py,json} "${ROOTFS_DIR}/opt/l400/scripts/runtime/"
    install -m 0755 "${RUNTIME_DIR}"/*.sh "${ROOTFS_DIR}/opt/l400/scripts/runtime/"
    local project example
    for project in order_entry order_close; do
        install -d -m 0755 "${ROOTFS_DIR}/opt/l400/examples/$project"
        for example in "${L400_SRC_DIR}/examples/$project"/*; do
            [[ -f "$example" && ! -L "$example" ]] || return 1
            case "$example" in
                */README.md|*.c|*.cpy|*.cob|*.clp|*.rpgle|*.dds)
                    install -m 0644 "$example" "${ROOTFS_DIR}/opt/l400/examples/$project/"
                    ;;
                *) echo "Unexpected application source: $example" >&2; return 1 ;;
            esac
        done
    done

    ln -sf /opt/l400/bin/os400-tui "${ROOTFS_DIR}/usr/local/bin/os400-tui"
    ln -sf /opt/l400/bin/l400-loader "${ROOTFS_DIR}/usr/local/bin/l400-loader"
    ln -sf /opt/l400/bin/c400c "${ROOTFS_DIR}/usr/local/bin/c400c"
    ln -sf /opt/l400/bin/cob400c "${ROOTFS_DIR}/usr/local/bin/cob400c"
    ln -sf /opt/l400/bin/l400-dds "${ROOTFS_DIR}/usr/local/bin/l400-dds"
    ln -sf /opt/l400/bin/clc "${ROOTFS_DIR}/usr/local/bin/clc"
    ln -sf /opt/l400/bin/l400cmd "${ROOTFS_DIR}/usr/local/bin/l400cmd"
    ln -sf /opt/l400/bin/sbmjob "${ROOTFS_DIR}/usr/local/bin/sbmjob"
    ln -sf /opt/l400/bin/l400-bootstrap "${ROOTFS_DIR}/usr/local/bin/l400-bootstrap"
    ln -sf /opt/l400/bin/l400-pg-backup "${ROOTFS_DIR}/usr/local/bin/l400-pg-backup"
    ln -sf /opt/l400/bin/l400-spool-backup "${ROOTFS_DIR}/usr/local/bin/l400-spool-backup"
    ln -sf /opt/l400/bin/l400-dtaq-backup "${ROOTFS_DIR}/usr/local/bin/l400-dtaq-backup"
    ln -sf /opt/l400/bin/l400-dtaara-backup "${ROOTFS_DIR}/usr/local/bin/l400-dtaara-backup"
    ln -sf /opt/l400/bin/l400-message-backup "${ROOTFS_DIR}/usr/local/bin/l400-message-backup"

    for command_name in "${COMMAND_BINARIES[@]}"; do
        ln -sf /opt/l400/bin/l400cmd "${ROOTFS_DIR}/opt/l400/bin/${command_name}"
        ln -sf /opt/l400/bin/${command_name} "${ROOTFS_DIR}/usr/local/bin/${command_name}"
    done
)

validate_distribution_toolchain() {
    # Distribution binaries only. Copying tools and shared objects from
    # the build host can silently mix an incompatible ABI into the image.
    chroot "${ROOTFS_DIR}" /bin/sh -ec '
        for tool in sfdisk mount umount mountpoint blkid mkfs.ext4 mkfs.fat mmd mcopy; do
            command -v "$tool" >/dev/null || { echo "Missing installer tool: $tool" >&2; exit 1; }
        done
        for tool in initdb postgres pg_isready psql pg_dump pg_restore; do
            "/usr/libexec/postgresql19/$tool" --version
        done
    ' || return $?
    chroot "${ROOTFS_DIR}" /usr/bin/python3 -I -B -c \
        'from compression import zstd; assert zstd.decompress(zstd.compress(b"save")) == b"save"' || return $?
    # The login script must be readable by an ordinary kernel UID. Testing
    # only the execute bits as the builder misses an unusable 0711 shell.
    chroot "${ROOTFS_DIR}" /usr/bin/python3 -IB - <<'CHECK' || return $?
import os
os.setgroups([])
os.setgid(65534)
os.setuid(65534)
for path in ('/usr/local/bin/l400-session', '/opt/l400/bin/os400-tui'):
    if not os.access(path, os.R_OK | os.X_OK):
        raise SystemExit(f'Operator cannot start {path}')
for path in ('/usr/include/l400_runtime.h', '/usr/include/l400_service_v1.h',
             '/usr/share/gnucobol/copy/l400-runtime.cpy', '/lib/l400/libl400.a',
             '/opt/l400/examples/order_entry/master.c', '/opt/l400/examples/order_close/close.cob'):
    with open(path, 'rb') as data:
        if not data.read(1):
            raise SystemExit(f'Empty application input {path}')
CHECK
    # Check the exact installer applets without passing any account to chpasswd.
    printf 'fixture\n' | chroot "${ROOTFS_DIR}" /bin/busybox mkpasswd -m sha512 -S fixture -P 0 \
        | grep -q '^\$6\$fixture\$' || return $?
    chroot "${ROOTFS_DIR}" /bin/busybox chpasswd -e -R / </dev/null || return $?
    echo ">> Checking C/COBOL compilation in the root file system..."
    chroot "${ROOTFS_DIR}" /usr/bin/python3 \
        /opt/l400/scripts/runtime/l400_toolchain_check.py \
        --evidence /opt/l400/toolchain-validation.json
}

configure_shell_environment() {
    echo ">> Configuring Linux/400 environment..."

    cat > "${ROOTFS_DIR}/etc/profile.d/l400-env.sh" <<'EOF'
export PATH="/usr/local/sbin:/usr/local/bin:/opt/l400/bin:$PATH"
export L400_ROOT="/l400"
export L400_LIB_PATH="/lib/l400"
export LIBRARY_PATH="/lib/l400${LIBRARY_PATH:+:$LIBRARY_PATH}"
export LD_LIBRARY_PATH="/lib/l400${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
EOF

    cat > "${ROOTFS_DIR}/home/qsecofr/.profile" <<'EOF'
if [ -f /etc/profile ]; then
    . /etc/profile
fi

exec /usr/local/bin/l400-session
EOF

    : > "${ROOTFS_DIR}/etc/motd"

    echo "linux400" > "${ROOTFS_DIR}/etc/hostname"
}

configure_console_login() {
    echo ">> Configuring live automatic login..."

    if [ -x "${ROOTFS_DIR}/sbin/openrc" ] && [ -f "${ROOTFS_DIR}/etc/inittab" ]; then
        sed -i 's#^tty1::respawn:.*#tty1::respawn:/sbin/getty -n -l /usr/local/bin/l400-console-autologin 115200 tty1 linux#' \
            "${ROOTFS_DIR}/etc/inittab"
        if grep -q '^ttyS0::respawn:' "${ROOTFS_DIR}/etc/inittab"; then
            sed -i 's#^ttyS0::respawn:.*#ttyS0::respawn:/sbin/getty -L -n -l /usr/local/bin/l400-console-autologin 115200 ttyS0 vt100#' \
                "${ROOTFS_DIR}/etc/inittab"
        else
            cat >> "${ROOTFS_DIR}/etc/inittab" <<'EOF'
ttyS0::respawn:/sbin/getty -L -n -l /usr/local/bin/l400-console-autologin 115200 ttyS0 vt100
EOF
        fi
    else
        cat > "${ROOTFS_DIR}/etc/inittab" <<'EOF'
::respawn:/sbin/getty -n -l /usr/local/bin/l400-console-autologin 115200 tty1 linux
ttyS0::respawn:/sbin/getty -L -n -l /usr/local/bin/l400-console-autologin 115200 ttyS0 vt100
::respawn:/sbin/getty 115200 tty2
::respawn:/sbin/getty 115200 tty3
::ctrlaltdel:/sbin/reboot
EOF
    fi
}

main() {
    echo "=== Building Alpine root file system for Linux/400 ==="
    echo "Alpine version: ${ALPINE_VERSION}"
    echo "Architecture   : ${ARCH}"

    # Fail before downloads, userspace builds or replacing an earlier rootfs.
    require_rootfs_builder || return $?
    require_distribution_notices || return $?
    python3 -IB "$L400_SRC_DIR/scripts/build/recovery_tools.py" verify "$RECOVERY_TOOLS" || return $?
    ensure_userspace || return $?
    download_minrootfs || return $?

    rm -rf "${ROOTFS_DIR}"
    mkdir -p "${ROOTFS_DIR}"

    echo ">> Extracting base root file system..."
    tar -xzf "${OUTPUT_DIR}/${MINIROOT}" -C "${ROOTFS_DIR}"

    maybe_install_extra_packages || return $?
    python3 -IB "$L400_SRC_DIR/scripts/build/recovery_tools.py" install "$RECOVERY_TOOLS" --root "$ROOTFS_DIR" || return $?
    ensure_default_user
    install_userspace
    configure_shell_environment
    python3 -IB "${L400_SRC_DIR}/scripts/build/stage_distribution_brand.py" "${ROOTFS_DIR}"
    configure_console_login
    validate_distribution_toolchain || return $?

    echo "=== Linux/400 root file system ready ==="
    echo "Location: ${ROOTFS_DIR}"
}

if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
    main "$@"
fi
