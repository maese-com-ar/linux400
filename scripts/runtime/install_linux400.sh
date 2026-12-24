#!/bin/sh
# install_linux400.sh - Instala Linux/400 desde el entorno live a disco

set -eu

TARGET_MNT="${TARGET_MNT:-/mnt/linux400-target}"
EFI_SIZE_MIB="${EFI_SIZE_MIB:-512}"
ROOT_LABEL="${ROOT_LABEL:-linux400-root}"
EFI_LABEL="${EFI_LABEL:-L400EFI}"
INSTALL_MODE="${INSTALL_MODE:-uefi}"
AUTO_PARTITION="${AUTO_PARTITION:-1}"
EFI_ACCESS_MODE="mount"
FULL_STORAGE=0
POOL_MOUNTED=0
SETUP_MEGA_IO="${SETUP_MEGA_IO:-0}"  # Optional external account setup requires explicit opt-in.

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

info() {
    echo -e "${GREEN}[INFO]${NC} $1"
}

warn() {
    echo -e "${YELLOW}[WARN]${NC} $1" >&2
}

error() {
    echo -e "${RED}[ERROR]${NC} $1" >&2
}

usage() {
    cat <<'EOF'
Uso:
  install_linux400.sh /dev/sdX
  install_linux400.sh /dev/nvme0n1

Variables opcionales:
  AUTO_PARTITION=0         Usa particiones ya creadas en ROOT_PART y EFI_PART
  ROOT_PART=/dev/sdX2
  EFI_PART=/dev/sdX1
  TARGET_MNT=/mnt/linux400-target
  EFI_SIZE_MIB=512
EOF
}

require_root() {
    if [ "$(id -u)" -ne 0 ]; then
        echo "ERROR: este instalador requiere root." >&2
        exit 1
    fi
}

have_cmd() {
    command -v "$1" >/dev/null 2>&1
}

ensure_live_media_assets() {
    local media_dir="/run/l400/media"
    local dev=""

    if [ -d "${media_dir}/boot" ] && [ -f "${media_dir}/live/BOOTX64.EFI" ]; then
        return 0
    fi

    mkdir -p "${media_dir}"

    for dev in /dev/sr0 /dev/cdrom /dev/vdb /dev/sdb; do
        [ -b "${dev}" ] || continue
        if mountpoint -q "${media_dir}" 2>/dev/null; then
            break
        fi
        if mount -t iso9660 -o ro "${dev}" "${media_dir}" 2>/dev/null || \
            mount -o ro "${dev}" "${media_dir}" 2>/dev/null; then
            break
        fi
    done
}

require_device() {
    local device="$1"
    if [ ! -b "${device}" ]; then
        error "Dispositivo no válido o no existe: ${device}"
        error "Verifica que el disco esté conectado y sea un dispositivo de bloque."
        exit 1
    fi
    # Check if device is not mounted
    if grep -q "^${device}" /proc/mounts 2>/dev/null; then
        error "El dispositivo ${device} está montado. Desmóntalo antes de continuar."
        exit 1
    fi
}

log_mount_debug() {
    local device="$1"
    local mount_dir="$2"

    echo "DEBUG: mount target=${mount_dir} device=${device}" >&2
    echo "DEBUG: PATH=${PATH}" >&2
    echo "DEBUG: kernel filesystems:" >&2
    cat /proc/filesystems 2>/dev/null >&2 || true
    echo "DEBUG: lsblk del dispositivo:" >&2
    lsblk -f "${device}" 2>/dev/null >&2 || true
    echo "DEBUG: blkid del dispositivo:" >&2
    blkid "${device}" 2>/dev/null >&2 || true
    echo "DEBUG: binarios relevantes:" >&2
    command -v mount >&2 2>/dev/null || true
    command -v mount.vfat >&2 2>/dev/null || true
    command -v blkid >&2 2>/dev/null || true
    command -v findfs >&2 2>/dev/null || true
}

prepare_mtools_efi_access() {
    if ! have_cmd mcopy || ! have_cmd mmd; then
        return 1
    fi

    if mmd -D o -i "${EFI_PART}" ::/EFI >>/tmp/l400-mount-efi.log 2>&1 || \
        mdir -i "${EFI_PART}" ::/EFI >>/tmp/l400-mount-efi.log 2>&1; then
        EFI_ACCESS_MODE="mtools"
        return 0
    fi

    return 1
}

mount_efi_partition() {
    if mount -t vfat "${EFI_PART}" "${TARGET_MNT}/boot/efi" 2>/tmp/l400-mount-efi.log; then
        EFI_ACCESS_MODE="mount"
        return 0
    fi

    if mount -t vfat -o codepage=850 "${EFI_PART}" "${TARGET_MNT}/boot/efi" >>/tmp/l400-mount-efi.log 2>&1; then
        EFI_ACCESS_MODE="mount"
        return 0
    fi

    if mount "${EFI_PART}" "${TARGET_MNT}/boot/efi" >>/tmp/l400-mount-efi.log 2>&1; then
        EFI_ACCESS_MODE="mount"
        return 0
    fi

    if mount -t vfat -o utf8=1,iocharset=utf8,codepage=437 "${EFI_PART}" "${TARGET_MNT}/boot/efi" \
        >>/tmp/l400-mount-efi.log 2>&1; then
        EFI_ACCESS_MODE="mount"
        return 0
    fi

    if mount -t vfat -o utf8=0,iocharset=ascii,codepage=437 "${EFI_PART}" "${TARGET_MNT}/boot/efi" \
        >>/tmp/l400-mount-efi.log 2>&1; then
        EFI_ACCESS_MODE="mount"
        return 0
    fi

    prepare_mtools_efi_access
}

# PostgreSQL, its journal and the toolchain live on ROOT. Keep the old
# footprint through 16 GiB, then split additional whole GiB between both
# partitions. The remainder is available to the ZFS catalog.
full_root_mib() {
    local gib
    gib=$(($1 / 1073741824))
    [ "$gib" -gt 16 ] || gib=16
    printf '%s\n' "$((6144 + (gib - 16) / 2 * 1024))"
}

partition_disk() {
    local disk="$1"

    if [ ! -b "${disk}" ]; then
        error "Dispositivo no válido para particionar: ${disk}"
        exit 1
    fi

    # Reserve space for the SDK and database before writing a partition table.
    local disk_size_bytes
    disk_size_bytes=$(blockdev --getsize64 "${disk}" 2>/dev/null || echo "0")
    local min_size_bytes=3221225472 layout='type=L, name="LINUX400-ROOT"'
    if [ "$FULL_STORAGE" = 1 ]; then
        min_size_bytes=8589934592
        layout="size=$(full_root_mib "${disk_size_bytes}")MiB, "'type=L, name="LINUX400-ROOT"
type=6A898CC3-1DD2-11B2-99A6-080020736631, name="LINUX400-CATALOG"'
    fi
    if [ "${disk_size_bytes}" -lt "${min_size_bytes}" ]; then
        error "Disco insuficiente. Se requieren al menos $((min_size_bytes / 1073741824)) GiB."
        exit 1
    fi

    if have_cmd sfdisk; then
        info "Particionando ${disk}..."
        if ! cat <<EOF | sfdisk --wipe always "${disk}" 2>/tmp/l400-sfdisk.log; then
label: gpt
size=${EFI_SIZE_MIB}MiB, type=U, name="LINUX400-EFI"
${layout}
EOF
            error "sfdisk falló al particionar ${disk}"
            cat /tmp/l400-sfdisk.log >&2
            exit 1
        fi
        info "Particionado completado exitosamente."
        return 0
    fi

    error "No se encontró sfdisk para particionar automáticamente."
    error "Configura AUTO_PARTITION=0 y pasa ROOT_PART / EFI_PART ya creadas."
    exit 1
}

resolve_parts() {
    local disk="$1"

    if [ "${AUTO_PARTITION}" = "1" ]; then
        partition_disk "${disk}"
        sleep 2
    fi

    if [ -z "${EFI_PART:-}" ] || [ -z "${ROOT_PART:-}" ]; then
        case "${disk}" in
            *nvme*|*mmcblk*)
                EFI_PART="${EFI_PART:-${disk}p1}"
                ROOT_PART="${ROOT_PART:-${disk}p2}"
                ;;
            *)
                EFI_PART="${EFI_PART:-${disk}1}"
                ROOT_PART="${ROOT_PART:-${disk}2}"
                ;;
        esac
    fi

    require_device "${EFI_PART}"
    require_device "${ROOT_PART}"
    if [ "$FULL_STORAGE" = 1 ]; then
        require_device "${ROOT_PART%2}3"
    fi
}

format_parts() {
    local mkfs_fat_log="/tmp/l400-mkfs-fat.log"

    info "Formateando partición EFI ${EFI_PART}..."
    if [ ! -b "${EFI_PART}" ]; then
        error "La partición EFI ${EFI_PART} no existe o no es un dispositivo de bloque."
        exit 1
    fi

    if have_cmd mkfs.fat; then
        if ! mkfs.fat -F 32 -n "${EFI_LABEL}" "${EFI_PART}" >"${mkfs_fat_log}" 2>&1; then
            cat "${mkfs_fat_log}" >&2 || true
            error "mkfs.fat falló sobre ${EFI_PART}"
            exit 1
        fi
    else
        if ! mkdosfs -F 32 -n "${EFI_LABEL}" "${EFI_PART}" >"${mkfs_fat_log}" 2>&1; then
            cat "${mkfs_fat_log}" >&2 || true
            error "mkdosfs falló sobre ${EFI_PART}"
            exit 1
        fi
    fi

    if [ -s "${mkfs_fat_log}" ]; then
        grep -v 'cannot initialize conversion from codepage .* invalid argument' \
            "${mkfs_fat_log}" >&2 || true
    fi

    info "Formateando partición root ${ROOT_PART}..."
    if [ ! -b "${ROOT_PART}" ]; then
        error "La partición root ${ROOT_PART} no existe o no es un dispositivo de bloque."
        exit 1
    fi

    if have_cmd mkfs.ext4; then
        if ! mkfs.ext4 -F -L "${ROOT_LABEL}" "${ROOT_PART}" 2>/tmp/l400-mkfs-ext4.log; then
            error "mkfs.ext4 falló sobre ${ROOT_PART}"
            cat /tmp/l400-mkfs-ext4.log >&2
            exit 1
        fi
    else
        if ! mke2fs -t ext4 -F -L "${ROOT_LABEL}" "${ROOT_PART}" 2>/tmp/l400-mkfs-ext4.log; then
            error "mke2fs falló sobre ${ROOT_PART}"
            cat /tmp/l400-mkfs-ext4.log >&2
            exit 1
        fi
    fi
    info "Formateo completado exitosamente."
}

mount_target() {
    info "Montando particiones..."

    # Load necessary kernel modules
    modprobe vfat 2>/dev/null || true
    modprobe fat 2>/dev/null || true
    modprobe nls_cp437 2>/dev/null || true
    modprobe nls_cp850 2>/dev/null || true
    modprobe nls_ascii 2>/dev/null || true
    modprobe nls_utf8 2>/dev/null || true

    mkdir -p "${TARGET_MNT}"

    # Mount root partition
    info "Montando partición root ${ROOT_PART} en ${TARGET_MNT}..."
    if ! mount "${ROOT_PART}" "${TARGET_MNT}" 2>/tmp/l400-mount-root.log; then
        error "No se pudo montar la partición root ${ROOT_PART}"
        cat /tmp/l400-mount-root.log >&2 || true
        log_mount_debug "${ROOT_PART}" "${TARGET_MNT}"
        exit 1
    fi

    mkdir -p "${TARGET_MNT}/boot/efi"

    # Mount EFI partition
    info "Montando partición EFI ${EFI_PART} en ${TARGET_MNT}/boot/efi..."
    if mount_efi_partition; then
        info "Particiones montadas exitosamente."
        return 0
    fi

    error "No se pudo montar la partición EFI ${EFI_PART} en ${TARGET_MNT}/boot/efi"
    cat /tmp/l400-mount-efi.log >&2 || true
    log_mount_debug "${EFI_PART}" "${TARGET_MNT}/boot/efi"
    error "Verifica que el sistema de archivos EFI sea válido y no esté corrupto."
    exit 1
}

copy_rootfs() {
    info "Copiando rootfs a ${TARGET_MNT}..."

    if [ ! -d "${TARGET_MNT}" ] || ! mountpoint -q "${TARGET_MNT}" 2>/dev/null; then
        error "El punto de montaje ${TARGET_MNT} no está disponible o no está montado."
        exit 1
    fi

    # Check available space
    local available_kb
    local required_kb=2000000 # ~2GB minimum
    available_kb=$(df -k "${TARGET_MNT}" 2>/dev/null | awk 'NR==2 {print $4}' || echo "0")
    if [ "${available_kb}" -lt "${required_kb}" ]; then
        error "Espacio insuficiente en ${TARGET_MNT}. Disponible: ${available_kb}KB, Requerido: ${required_kb}KB"
        exit 1
    fi

    (
        cd /
        tar \
            --exclude=./proc \
            --exclude=./sys \
            --exclude=./dev \
            --exclude=./run \
            --exclude=./tmp \
            --exclude=./mnt \
            --exclude=./media \
            --exclude=./l400 \
            --exclude=./var/cache/apk \
            -cpf - .
    ) | tar -xpf - -C "${TARGET_MNT}" 2>/tmp/l400-copy-rootfs.log

    if [ $? -ne 0 ]; then
        error "Error al copiar rootfs a ${TARGET_MNT}"
        cat /tmp/l400-copy-rootfs.log >&2 || true
        exit 1
    fi

    # The live /tmp and mounted filesystems are deliberately not copied.
    mkdir -p "${TARGET_MNT}/tmp" "${TARGET_MNT}/mnt" "${TARGET_MNT}/media"
    chmod 1777 "${TARGET_MNT}/tmp"
    info "Rootfs copiado exitosamente."
}

bootstrap_l400_root() {
    local root="${TARGET_MNT}/l400"
    local bootstrap_bin="${TARGET_MNT}/opt/l400/bin/l400-bootstrap"
    # The copy excludes /l400. Never adopt or change access to an existing catalog.
    mkdir -m 700 "${root}" || return 1
    if [ "$FULL_STORAGE" = 1 ]; then
        info "Preparando catálogo ZFS privado..."
        python3 -I /opt/l400/scripts/runtime/l400_installed_storage.py create "$TARGET_MNT"
        POOL_MOUNTED=1
    fi
    # One explicitly mounted dataset contains the whole catalog. Per-library
    # datasets would inherit mountpoint=legacy and require independent imports.
    if [ ! -x "${bootstrap_bin}" ] ||
       ! L400_ROOT="${root}" L400_ZFS_CREATE_DATASETS=0 "${bootstrap_bin}" --root "${root}" --quiet ||
       [ ! -d "${root}/QSYS" ] || [ ! -d "${root}/QGPL" ] || [ ! -d "${root}/QUSRSYS" ]; then
        error "No se pudo inicializar el catálogo instalado."
        return 1
    fi

    register_install_metadata
}

register_install_metadata() {
    local root="${TARGET_MNT}/l400"
    mkdir -p "${root}"

    # Register installed version
    if [ -f "/VERSION" ]; then
        cp "/VERSION" "${root}/VERSION" 2>/dev/null || true
    else
        echo "0.2.0" > "${root}/VERSION"
    fi

    # Register build ID if available
    if [ -f "/BUILD_ID" ]; then
        cp "/BUILD_ID" "${root}/BUILD_ID" 2>/dev/null || true
    else
        echo "build-$(date +%Y%m%d%H%M%S)" > "${root}/BUILD_ID"
    fi

    # Register metadata version via xattr if xattr tools available
    if have_cmd setfattr; then
        setfattr -n "user.l400.version" -v "1.0" "${root}" 2>/dev/null || true
        # This installer provisions ext4. Only a running system can attest enforcement.
        setfattr -n "user.l400.profile" -v degraded "${root}"
    fi

    info "Metadata de instalación registrada en ${root}"
}

setup_mega_io() {
    # Setup mega.io for *SAVF backup/restore operations (Phase 4)
    # No tapes or optical support - *SAVF only
    
    info "Configurando mega.io para backup/restore (*SAVF)..."
    
    # Check if mega.io tools are available
    if ! command -v mega-login >/dev/null 2>&1; then
        warn "mega.io tools no encontrados. Instalando..."
        if command -v pip3 >/dev/null 2>&1; then
            pip3 install mega.py || true
        elif command -v pip >/dev/null 2>&1; then
            pip install mega.py || true
        else
            warn "No se pudo instalar mega.io. Omitiendo configuración."
            return 0
        fi
    fi
    
    # Prompt for mega.io credentials
    echo ""
    echo "=== Configuración de mega.io para backup/restore (*SAVF) ==="
    echo "Ingrese sus credenciales de mega.io (se guardarán en /etc/l400/mega_credentials)"
    echo ""
    
    local username=""
    local password=""
    
    # Read username
    while [ -z "${username}" ]; do
        read -p "Usuario mega.io: " username
    done
    
    # Read password (hidden)
    while [ -z "${password}" ]; do
        read -sp "Contraseña mega.io: " password
        echo ""
    done
    
    # Create credentials directory
    local cred_dir="${TARGET_MNT}/etc/l400"
    mkdir -p "${cred_dir}"
    
    # Store credentials (in production, use encryption)
    local cred_file="${cred_dir}/mega_credentials"
    echo "username=${username}" > "${cred_file}"
    echo "password=${password}" >> "${cred_file}"
    
    # Set restrictive permissions
    chmod 600 "${cred_file}"
    
    # Test login
    if mega-login "${username}" "${password}" 2>/tmp/mega-login.log; then
        info "Login a mega.io exitoso."
    else
        warn "Login a mega.io falló. Verifique credenciales."
        cat /tmp/mega-login.log >&2 || true
    fi
    
    # Create mount point for mega.io
    mkdir -p "${TARGET_MNT}/mnt/mega_io"
    
    # Add mega.io mount to fstab (using mega-fuse if available)
    if command -v mega-fuse >/dev/null 2>&1; then
        echo "mega-fuse /mnt/mega_io fuse defaults 0 0" >> "${TARGET_MNT}/etc/fstab" 2>/dev/null || true
    fi
    
    info "mega.io configurado para backup/restore (*SAVF)"
}

install_boot_assets() {
    local iso_boot_dir=""
    local efi_asset=""
    local candidate
    local efi_vendor_dir="LINUX400"

    ensure_live_media_assets

    for candidate in \
        "${L400_BOOT_ASSET_DIR:-}" \
        "/run/l400/media/boot" \
        "/opt/l400/boot"; do
        [ -n "${candidate}" ] || continue
        if [ -d "${candidate}" ]; then
            iso_boot_dir="${candidate}"
            break
        fi
    done

    for candidate in \
        "${L400_BOOT_ASSET_DIR:-}" \
        "/run/l400/media/live" \
        "/opt/l400/boot"; do
        [ -n "${candidate}" ] || continue
        if [ -f "${candidate}/BOOTX64.EFI" ]; then
            efi_asset="${candidate}/BOOTX64.EFI"
            break
        fi
    done

    if [ -z "${iso_boot_dir}" ]; then
        echo "ERROR: no se encontró /run/l400/media/boot con los artefactos del live ISO." >&2
        echo "Sugerencia: exporta L400_BOOT_ASSET_DIR=/ruta/con/vmlinuz initramfs.img y BOOTX64.EFI." >&2
        exit 1
    fi

    mkdir -p "${TARGET_MNT}/boot" "${TARGET_MNT}/boot/efi/EFI/BOOT" "${TARGET_MNT}/boot/efi/EFI/${efi_vendor_dir}"

    cp "${iso_boot_dir}/vmlinuz" "${TARGET_MNT}/boot/vmlinuz"
    cp "${iso_boot_dir}/initramfs.img" "${TARGET_MNT}/boot/initramfs.img"

    if [ -z "${efi_asset}" ]; then
        echo "ERROR: BOOTX64.EFI no encontrado dentro de los assets de instalación." >&2
        exit 1
    fi

    cat > /tmp/l400-grub.cfg <<'EOF'
set timeout=5
set default=0
search --no-floppy --file /EFI/BOOT/BOOTX64.EFI --set=root

menuentry "Linux/400" {
    linux /EFI/LINUX400/VMLINUZ root=LABEL=linux400-root rw quiet console=tty0 console=ttyS0,115200 l400.installed=1 l400.efi=LABEL=L400EFI
    initrd /EFI/LINUX400/INITRD.IMG
}
EOF

    if [ "$FULL_STORAGE" = 1 ]; then
        local policy
        policy=$(cat /opt/l400/kernel-lsm)
        printf '%s\n' "$policy" | grep -Eq '^lsm=[a-z0-9_]+(,[a-z0-9_]+)*$' || return 1
        sed -i "/^    linux /s/\$/ $policy/" /tmp/l400-grub.cfg
    fi
    case "${EFI_ACCESS_MODE}" in
        mount)
            mkdir -p "${TARGET_MNT}/boot/efi/EFI/BOOT" "${TARGET_MNT}/boot/efi/EFI/${efi_vendor_dir}"
            cp "${iso_boot_dir}/vmlinuz" "${TARGET_MNT}/boot/efi/EFI/${efi_vendor_dir}/VMLINUZ"
            cp "${iso_boot_dir}/initramfs.img" "${TARGET_MNT}/boot/efi/EFI/${efi_vendor_dir}/INITRD.IMG"
            cp "${efi_asset}" "${TARGET_MNT}/boot/efi/EFI/BOOT/BOOTX64.EFI"
            cp /tmp/l400-grub.cfg "${TARGET_MNT}/boot/efi/EFI/BOOT/grub.cfg"
            ;;
        mtools)
            mmd -D o -i "${EFI_PART}" ::/EFI ::/EFI/BOOT "::/EFI/${efi_vendor_dir}" >/dev/null 2>&1 || true
            mcopy -D o -n -i "${EFI_PART}" "${iso_boot_dir}/vmlinuz" "::/EFI/${efi_vendor_dir}/VMLINUZ"
            mcopy -D o -n -i "${EFI_PART}" "${iso_boot_dir}/initramfs.img" "::/EFI/${efi_vendor_dir}/INITRD.IMG"
            mcopy -D o -n -i "${EFI_PART}" "${efi_asset}" ::/EFI/BOOT/BOOTX64.EFI
            mcopy -D o -n -i "${EFI_PART}" /tmp/l400-grub.cfg ::/EFI/BOOT/grub.cfg
            ;;
        *)
            echo "ERROR: modo EFI desconocido: ${EFI_ACCESS_MODE}" >&2
            exit 1
            ;;
    esac
}

# Read only from the local terminal. Hash before any partition writes. Never
# send the credential through argv, an environment variable or a disk file.
read_admin_password() {
    set +x
    unset l400_first l400_second l400_admin_hash
    local l400_first="" l400_second="" saved_tty=""
    [ -t 0 ] || { error "Se requiere una terminal para crear la clave de QSECOFR."; return 1; }
    saved_tty="$(stty -g)" || return 1
    printf 'Clave de instalación de 12 a 128 caracteres ASCII imprimibles.\n' >&2
    stty -echo || return 1
    trap 'stty "$saved_tty"; exit 1' HUP TERM
    printf 'Nueva clave QSECOFR: ' >&2
    if IFS= read -r l400_first; then
        printf '\nConfirmar clave QSECOFR: ' >&2
        IFS= read -r l400_second || l400_second=""
    fi
    stty "$saved_tty" || return 1
    trap - HUP TERM
    printf '\n' >&2
    if [ "${#l400_first}" -lt 12 ] || [ "${#l400_first}" -gt 128 ] ||
        [ "$l400_first" != "$l400_second" ]; then
        error "Claves distintas o longitud inválida. Instalación cancelada."
        return 1
    fi
    case "$l400_first" in
        *[![:graph:]]*) error "Use caracteres imprimibles sin espacios."; return 1 ;;
    esac
    l400_admin_hash="$(printf '%s\n' "$l400_first" | /bin/busybox mkpasswd -m sha512 -P 0)" || return 1
    unset l400_first l400_second
    case "$l400_admin_hash" in
        '$6$'?*'$'?*) return 0 ;;
        *) error "No se pudo generar la credencial."; return 1 ;;
    esac
}

install_admin_password() {
    local shadow="${TARGET_MNT}/etc/shadow"
    [ -n "${l400_admin_hash:-}" ] && [ -f "$shadow" ] && [ ! -L "$shadow" ] &&
        [ "$(grep -c '^qsecofr:' "$shadow")" = 1 ] || return 1
    printf 'qsecofr:%s\n' "$l400_admin_hash" | /bin/busybox chpasswd -e -R "$TARGET_MNT" || return 1
    [ "$(sed -n 's/^qsecofr:\([^:]*\):.*/\1/p' "$shadow")" = "$l400_admin_hash" ] || return 1
    unset l400_admin_hash
}

provision_terminals() {
    /usr/bin/python3 -I /opt/l400/scripts/runtime/l400_installed_access.py "$TARGET_MNT"
}

provision_database() {
    info "Inicializando la base de datos y los compiladores del sistema..."
    /usr/bin/python3 -I /opt/l400/scripts/runtime/l400_installed_database.py provision "$TARGET_MNT"
}

configure_installed_system() {
    mkdir -p "${TARGET_MNT}/etc/l400"
    if [ ! -x "${TARGET_MNT}/usr/local/sbin/l400-runtime-installed" ] ||
       [ ! -x "${TARGET_MNT}/opt/l400/bin/l400-runtime" ] ||
       [ ! -f "${TARGET_MNT}/etc/inittab" ] ||
       [ ! -s "${TARGET_MNT}/etc/l400/postgres.id" ] ||
       [ ! -s "${TARGET_MNT}/etc/l400/database.conf" ] ||
       [ ! -s "${TARGET_MNT}/etc/l400/toolchain.json" ] ||
       [ ! -s "${TARGET_MNT}/opt/l400/scripts/runtime/l400_installed_database.py" ]; then
        error "Faltan archivos del servicio instalado."
        return 1
    fi
    # Only the installed image gets a runtime supervisor. Consoles never start one.
    sed -i '\#^::respawn:/usr/local/sbin/l400-runtime-installed$#d' "${TARGET_MNT}/etc/inittab"
    sed -i '\#^::shutdown:/usr/local/sbin/l400-runtime-installed stop$#d' "${TARGET_MNT}/etc/inittab"
    sed -i '1i::shutdown:/usr/local/sbin/l400-runtime-installed stop' "${TARGET_MNT}/etc/inittab"
    printf '%s\n' '::respawn:/usr/local/sbin/l400-runtime-installed' >> "${TARGET_MNT}/etc/inittab"
    printf '%s\n' installed-pg19 > "${TARGET_MNT}/etc/l400/installed"

    cat > "${TARGET_MNT}/etc/fstab" <<EOF
LABEL=${ROOT_LABEL} / ext4 defaults 0 1
LABEL=${EFI_LABEL} /boot/efi vfat umask=0077 0 2
EOF

    if [ -f "${TARGET_MNT}/etc/inittab" ]; then
        if grep -q '^tty1::respawn:' "${TARGET_MNT}/etc/inittab"; then
            sed -i 's#^tty1::respawn:.*#tty1::respawn:/sbin/getty -n -l /usr/local/bin/l400-console-autologin 115200 tty1 linux#' \
                "${TARGET_MNT}/etc/inittab"
        else
            cat >> "${TARGET_MNT}/etc/inittab" <<'EOF'
tty1::respawn:/sbin/getty -n -l /usr/local/bin/l400-console-autologin 115200 tty1 linux
EOF
        fi

        if grep -q '^ttyS0::respawn:' "${TARGET_MNT}/etc/inittab"; then
            sed -i 's#^ttyS0::respawn:.*#ttyS0::respawn:/sbin/getty -L -n -l /usr/local/bin/l400-console-autologin 115200 ttyS0 vt100#' \
                "${TARGET_MNT}/etc/inittab"
        else
            cat >> "${TARGET_MNT}/etc/inittab" <<'EOF'
ttyS0::respawn:/sbin/getty -L -n -l /usr/local/bin/l400-console-autologin 115200 ttyS0 vt100
EOF
        fi
    fi

    rm -rf "${TARGET_MNT}/home/l400" 2>/dev/null || true
    mkdir -p "${TARGET_MNT}/home/qsecofr"
    chown -R 0:0 "${TARGET_MNT}/home/qsecofr" 2>/dev/null || true
    : > "${TARGET_MNT}/etc/motd"
}

cleanup_mounts() {
    sync
    if [ "$POOL_MOUNTED" = 1 ]; then
        python3 -I /opt/l400/scripts/runtime/l400_installed_storage.py export "$TARGET_MNT"
        POOL_MOUNTED=0
    fi
    umount "${TARGET_MNT}/boot/efi" 2>/dev/null || true
    umount "${TARGET_MNT}" 2>/dev/null || true
}

main() {
    require_root

    if [ "${1:-}" = "--help" ] || [ "${1:-}" = "-h" ]; then
        usage
        exit 0
    fi

    if [ $# -lt 1 ]; then
        usage
        exit 1
    fi

    local disk="$1"
    require_device "${disk}"

    case "$(cat /opt/l400/profile)" in
        artifact_profile=full)
            FULL_STORAGE=1
            if [ "$AUTO_PARTITION" != 1 ] || [ -n "${ROOT_PART:-}${EFI_PART:-}" ] ||
               [ "$EFI_SIZE_MIB" != 512 ] || [ "$(lsblk -nd -o TYPE "$disk")" != disk ]; then
                error 'El perfil full necesita un disco completo y el esquema automático.'
                exit 1
            fi
            python3 -I /opt/l400/scripts/runtime/l400_installed_storage.py preflight
            ;;
        artifact_profile=dev|artifact_profile=degraded) ;;
        *) error 'Perfil del medio desconocido.'; exit 1 ;;
    esac
    read_admin_password
    resolve_parts "${disk}"
    format_parts
    mount_target
    trap cleanup_mounts EXIT
    copy_rootfs
    install_admin_password
    provision_terminals
    bootstrap_l400_root
    provision_database
    install_boot_assets
    configure_installed_system
    if [ "$POOL_MOUNTED" = 1 ]; then
        python3 -I /opt/l400/scripts/runtime/l400_installed_storage.py export "$TARGET_MNT"
        POOL_MOUNTED=0
    fi

    # Setup mega.io only if enabled (set SETUP_MEGA_IO=0 for unattended installs)
    if [ "${SETUP_MEGA_IO}" = "1" ]; then
        setup_mega_io
    else
        info "Omitiendo configuración de mega.io (SETUP_MEGA_IO=${SETUP_MEGA_IO})"
    fi

    echo "=== Linux/400 instalado ==="
    echo "Disco : ${disk}"
    echo "EFI   : ${EFI_PART}"
    echo "Root  : ${ROOT_PART}"
}

main "$@"
