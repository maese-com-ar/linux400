#!/bin/bash
# build_iso.sh - Genera una ISO live/install de Linux/400 usando GRUB + squashfs

set -euo pipefail

L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
OUTPUT_DIR="${OUTPUT_DIR:-${L400_SRC_DIR}/output}"
VERSION="${VERSION:-$(python3 -IB "${L400_SRC_DIR}/scripts/build/release_version.py")}"
KERNEL_VERSION="${KERNEL_VERSION:-$(uname -r)}"
ISO_NAME="${ISO_NAME:-linux400-${VERSION}}"
ISO_NAME="${ISO_NAME%.iso}"
WORK_DIR="${OUTPUT_DIR}/iso_work"
ISO_ROOT="${WORK_DIR}/iso_root"
LIVE_DIR="${ISO_ROOT}/live"
BOOT_DIR="${ISO_ROOT}/boot"
GRUB_DIR="${BOOT_DIR}/grub"
ROOTFS_DIR="${ROOTFS_DIR:-${OUTPUT_DIR}/rootfs-build}"
INITRAMFS_IMG="${OUTPUT_DIR}/initramfs-${KERNEL_VERSION}-l400.img"
SQUASHFS_IMG="${LIVE_DIR}/rootfs.squashfs"
INSTALL_EFI="${OUTPUT_DIR}/BOOTX64.EFI"
HOST_TOOLS_DIR="${OUTPUT_DIR}/host-tools"

find_first_existing() {
    local candidate
    for candidate in "$@"; do
        if [ -f "${candidate}" ]; then
            echo "${candidate}"
            return 0
        fi
    done
    return 1
}

acquire_kernel() {
    local kernel_src=""
    local kernel_pkg_dir="${OUTPUT_DIR}/kernel_pkg"
    local kernel_pkg="linux-image-${KERNEL_VERSION}"

    kernel_src="$(find_first_existing \
        "${OUTPUT_DIR}/vmlinuz" \
        "/boot/vmlinuz-${KERNEL_VERSION}" \
        "/boot/vmlinuz" \
        "/boot/vmlinuz-linux" 2>/dev/null || true)"

    if [ -n "${kernel_src}" ] && [ -r "${kernel_src}" ]; then
        echo "${kernel_src}"
        return 0
    fi

    if command -v apt-get >/dev/null 2>&1 && command -v dpkg-deb >/dev/null 2>&1; then
        mkdir -p "${kernel_pkg_dir}"
        (
            cd "${kernel_pkg_dir}"
            if ! ls "${kernel_pkg}"_*.deb >/dev/null 2>&1; then
                apt-get download "${kernel_pkg}" >/dev/null
            fi
            rm -rf extracted
            dpkg-deb -x "${kernel_pkg}"_*.deb extracted
        )

        kernel_src="$(find_first_existing "${kernel_pkg_dir}/extracted/boot/vmlinuz-${KERNEL_VERSION}")"
        if [ -n "${kernel_src}" ] && [ -r "${kernel_src}" ]; then
            echo "${kernel_src}"
            return 0
        fi
    fi

    return 1
}

ensure_command_from_apt() {
    local command_name="$1"
    local package_name="$2"
    local package_dir="${HOST_TOOLS_DIR}/${package_name}"
    local extracted_dir="${package_dir}/extracted"

    if command -v "${command_name}" >/dev/null 2>&1; then
        return 0
    fi

    if ! command -v apt-get >/dev/null 2>&1 || ! command -v dpkg-deb >/dev/null 2>&1; then
        echo "ERROR: falta ${command_name} y no se puede descargar ${package_name}." >&2
        exit 1
    fi

    mkdir -p "${package_dir}"
    (
        cd "${package_dir}"
        if ! ls "${package_name}"_*.deb >/dev/null 2>&1; then
            apt-get download "${package_name}" >/dev/null
        fi
        rm -rf extracted
        dpkg-deb -x "${package_name}"_*.deb extracted
    )

    PATH="${extracted_dir}/usr/bin:${extracted_dir}/bin:${PATH}"
    export PATH

    command -v "${command_name}" >/dev/null 2>&1 || {
        echo "ERROR: no se pudo preparar ${command_name} desde ${package_name}." >&2
        exit 1
    }
}

ensure_inputs() {
    if [ ! -d "${ROOTFS_DIR}" ]; then
        "${L400_SRC_DIR}/scripts/build/build_alpine_base.sh"
    fi

    if [ ! -f "${INITRAMFS_IMG}" ]; then
        "${L400_SRC_DIR}/scripts/build/build_initramfs.sh"
    fi

    command -v mksquashfs >/dev/null 2>&1 || {
        echo "ERROR: se requiere mksquashfs (squashfs-tools)." >&2
        exit 1
    }

    command -v grub-mkrescue >/dev/null 2>&1 || {
        echo "ERROR: se requiere grub-mkrescue." >&2
        exit 1
    }

    command -v grub-mkstandalone >/dev/null 2>&1 || {
        echo "ERROR: se requiere grub-mkstandalone." >&2
        exit 1
    }

    ensure_command_from_apt mformat mtools
    ensure_command_from_apt mcopy mtools
}

stage_tree() {
    rm -rf "${WORK_DIR}"
    mkdir -p "${GRUB_DIR}" "${LIVE_DIR}"

    install -m 0644 "${L400_SRC_DIR}/branding/waimanu-linux.png" "${BOOT_DIR}/waimanu-linux.png"

    local kernel_src
    kernel_src="$(acquire_kernel)" || {
        echo "ERROR: no se encontró kernel para la ISO." >&2
        exit 1
    }

    echo ">> Copiando kernel desde ${kernel_src}..."
    cp "${kernel_src}" "${BOOT_DIR}/vmlinuz"
    if [ "${kernel_src}" != "${OUTPUT_DIR}/vmlinuz" ]; then
        cp "${kernel_src}" "${OUTPUT_DIR}/vmlinuz"
    fi

    echo ">> Copiando initramfs..."
    cp "${INITRAMFS_IMG}" "${BOOT_DIR}/initramfs.img"

    echo ">> Generando squashfs live..."
    local compression="${SQUASHFS_COMPRESSION:-xz}" options=()
    if [[ $compression == zstd ]]; then options+=(-Xcompression-level 6); fi
    (
        local helper="$ROOTFS_DIR/bin/bbsuid"
        # Alpine ships an execute-only BusyBox helper. Permit reading this
        # staged file for packing, preserving mode 4111 in both trees.
        if [[ -e "$helper" && ! -r "$helper" ]]; then
            [[ ! -L $helper && -f $helper && $(stat -c %a "$helper") == 4111 ]] || exit 1
            trap 'chmod 4111 "$helper"' EXIT
            chmod 0500 "$helper"
            options+=(-p 'bin/bbsuid m 4111 0 0')
        fi
        mksquashfs "$ROOTFS_DIR" "$SQUASHFS_IMG" -exit-on-error -noappend -comp "$compression" \
            -processors "${SQUASHFS_PROCESSORS:-2}" -all-root "${options[@]}" >/dev/null
    )
}

append_kernel_policy() {
    local file="$1" profile="$ROOTFS_DIR/opt/l400/profile" policy
    if [[ -f "$profile" ]] && grep -qx 'artifact_profile=full' "$profile"; then
        policy=$(cat "$ROOTFS_DIR/opt/l400/kernel-lsm")
        [[ $policy =~ ^lsm=[a-z0-9_]+(,[a-z0-9_]+)*$ && ,${policy#lsm=}, == *,bpf,* ]] || return 1
        sed -i "/^    linux /s/\$/ $policy/" "$file"
    fi
}

write_grub_cfg() {
    cat > "${GRUB_DIR}/grub.cfg" <<'EOF'
set default=0
set timeout=5
serial --unit=0 --speed=115200
terminal_input console serial
terminal_output console serial

menuentry "Waimanu Linux Live" {
    linux /boot/vmlinuz quiet console=tty0 console=ttyS0,115200 l400.live=1
    initrd /boot/initramfs.img
}

EOF
    # The ephemeral service accepts only explicit dev and degraded live boots.
    # Read the packaged profile, even if the caller's environment says otherwise.
    local profile
    profile=$(cat "$ROOTFS_DIR/opt/l400/profile")
    if [[ $profile == artifact_profile=dev || $profile == artifact_profile=degraded ]]; then
        cat >> "${GRUB_DIR}/grub.cfg" <<'EOF'
menuentry "Waimanu Linux Live PostgreSQL demo (ephemeral)" --hotkey=d {
    linux /boot/vmlinuz quiet console=tty0 console=ttyS0,115200 l400.live=1 l400.demo=postgres
    initrd /boot/initramfs.img
}

EOF
    fi
    cat >> "${GRUB_DIR}/grub.cfg" <<'EOF'
menuentry "Waimanu Linux Install" {
    linux /boot/vmlinuz quiet console=tty0 console=ttyS0,115200 l400.install=1
    initrd /boot/initramfs.img
}

menuentry "Waimanu Linux Rescue" {
    linux /boot/vmlinuz console=tty0 console=ttyS0,115200 l400.rescue=1
    initrd /boot/initramfs.img
}
EOF
    append_kernel_policy "${GRUB_DIR}/grub.cfg"
}

build_installer_efi() {
    local tmp_cfg="${WORK_DIR}/grub-installed.cfg"

    cat > "${tmp_cfg}" <<'EOF'
set default=0
set timeout=3
search --no-floppy --file /EFI/BOOT/BOOTX64.EFI --set=root

menuentry "Waimanu Linux" {
    linux /EFI/LINUX400/VMLINUZ root=LABEL=linux400-root rw quiet console=tty0 console=ttyS0,115200 l400.installed=1 l400.efi=LABEL=L400EFI
    initrd /EFI/LINUX400/INITRD.IMG
}
EOF

    append_kernel_policy "$tmp_cfg"
    echo ">> Generando BOOTX64.EFI para instalación UEFI..."
    grub-mkstandalone \
        -O x86_64-efi \
        -o "${INSTALL_EFI}" \
        --modules="fat part_gpt normal linux search search_label search_fs_file configfile" \
        "boot/grub/grub.cfg=${tmp_cfg}" >/dev/null

    cp "${INSTALL_EFI}" "${LIVE_DIR}/BOOTX64.EFI"
}

build_iso() {
    echo ">> Generando ISO híbrida con grub-mkrescue..."
    local profile volume
    profile=$(cat "$ROOTFS_DIR/opt/l400/profile")
    case "$profile" in
        artifact_profile=dev|artifact_profile=degraded|artifact_profile=full)
            profile=${profile#artifact_profile=}
            volume="WAIMANU_LINUX_${profile^^}"
            ;;
        *) echo "ERROR: perfil desconocido para la etiqueta ISO." >&2; return 1 ;;
    esac
    grub-mkrescue --xorriso="$(command -v xorriso)" -o "${OUTPUT_DIR}/${ISO_NAME}.iso" -volid "$volume" "${ISO_ROOT}" >/dev/null
}

main() {
    echo "=== Generando ISO Waimanu Linux v${VERSION} ==="
    ensure_inputs
    stage_tree
    write_grub_cfg
    build_installer_efi
    build_iso

    echo "=== ISO lista ==="
    echo "ISO      : ${OUTPUT_DIR}/${ISO_NAME}.iso"
    echo "EFI UEFI : ${INSTALL_EFI}"
    ls -lh "${OUTPUT_DIR}/${ISO_NAME}.iso" "${INSTALL_EFI}"
}

main "$@"
