#!/usr/bin/env bash
# Build an x86_64 UEFI medium from a staged userspace and signed Alpine cache.
# The container has no host devices, no network and no writable host mounts.
set -euo pipefail
umask 022
L400_SRC_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
: "${OUTPUT_DIR:?Stage build_userspace.sh into a new OUTPUT_DIR first}"
: "${L400_APK_CACHE:?Expected main/x86_64 and community/x86_64 signed Alpine repositories}"
OUTPUT_DIR="$(realpath -e "$OUTPUT_DIR")"
L400_APK_CACHE="$(realpath -e "$L400_APK_CACHE")"
export OUTPUT_DIR L400_SRC_DIR
source "$L400_SRC_DIR/scripts/build/build_alpine_base.sh"
require_distribution_notices
require_distribution_logo
notices=()
for name in "${DIST_NOTICES[@]}"; do
    notices+=(-v "$L400_SRC_DIR/$name:/src/$name:ro")
done
if [[ "$ARCH" != x86_64 || "$ALPINE_RELEASE" != 3.25.1 || "$(uname -m)" != x86_64 ]]; then
    echo 'The offline media builder requires x86_64 and Alpine 3.25.1.' >&2
    exit 2
fi
[[ "$ROOTFS_DIR" == "$OUTPUT_DIR/rootfs-build" ]] || exit 2
for input in rootfs-build kernel alpine-builder.packages alpine-builder.txt alpine-indexes.sha256; do
    if [[ -e "$OUTPUT_DIR/$input" || -L "$OUTPUT_DIR/$input" ]]; then
        echo 'Use a fresh staging area without a root filesystem, kernel or previous Alpine records.' >&2
        exit 2
    fi
done
userspace_inputs_available
python3 -IB "$L400_SRC_DIR/scripts/build/recovery_tools.py" verify "$RECOVERY_TOOLS"
verify_minrootfs "$OUTPUT_DIR/$MINIROOT"
image=alpine:3.25.1@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e
for repo in main community; do test -s "$L400_APK_CACHE/$repo/$ARCH/APKINDEX.tar.gz"; done
(
    cd "$L400_APK_CACHE"
    sha256sum {main,community}/x86_64/APKINDEX.tar.gz
) > "$OUTPUT_DIR/alpine-indexes.sha256"
echo "$image" > "$OUTPUT_DIR/alpine-builder.txt"
sdk=()
if [[ -n "${L400_RPG_RUST_HOME:-}" ]]; then
    home=$(realpath -e "$L400_RPG_RUST_HOME")
    [[ "$home" != *:* && -x "$home/bin/rustc" && -d "$USERSPACE_DIR/rpg" ]]
    sdk=(-v "$home:/opt/l400/rust:ro" -v "$L400_SRC_DIR/rust-toolchain.toml:/src/rust-toolchain.toml:ro"
         -e L400_RPG_RUST_HOME=/opt/l400/rust)
    : "${RPG_RUSTC_PATH:=/opt/l400/rust/bin/rustc}"
    : "${RPG_TARGET_TRIPLE:=x86_64-unknown-linux-musl}"
fi

# Keep /build temporary in the disposable container. The two trees are exported
# through stdout. Do not send that binary tar stream to the Docker log
# driver. Attached stderr still goes to the build log and pipefail covers
# both the exporter and the receiving tar process.
# The kernel packages never run initramfs or bootloader triggers.
# The chroot intentionally has no /proc. Bound subprocess descriptor scans
# even on hosts whose default per-process limit is in the billions.
docker run --pull=never --rm -i --network none --log-driver=none --pids-limit 256 --ulimit nofile=4096:4096 \
    -v "$L400_SRC_DIR/scripts:/src/scripts:ro" -v "$L400_SRC_DIR/examples:/src/examples:ro" \
    -v "$L400_SRC_DIR/libl400/Cargo.toml:/src/libl400/Cargo.toml:ro" \
    -v "$L400_SRC_DIR/$DIST_LOGO:/src/$DIST_LOGO:ro" \
    "${notices[@]}" \
    -v "$L400_APK_CACHE:/cache:ro" \
    -v "$(realpath -e "$RECOVERY_TOOLS"):/build/recovery-tools:ro" \
    -v "$OUTPUT_DIR/$MINIROOT:/build/$MINIROOT:ro" -v "$USERSPACE_DIR:/build/userspace:ro" \
    -e WAIMANU_RELEASE_TAG -e OUTPUT_DIR=/build -e L400_SRC_DIR=/src -e L400_APK_CACHE=/cache \
    -e RPG_TARGET_TRIPLE="${RPG_TARGET_TRIPLE:-x86_64-alpine-linux-musl}" \
    "${sdk[@]}" -e RPG_RUSTC_PATH="${RPG_RUSTC_PATH:-/usr/bin/rustc}" "$image" sh -eu <<'INSIDE' | tar --no-same-owner -xpf - -C "$OUTPUT_DIR"
printf '/cache/main\n/cache/community\n' > /etc/apk/repositories
apk --no-network upgrade >&2
apk --no-network add bash python3 tar coreutils >&2
older=$(apk --no-network -q version -l '<')
if [ -n "$older" ]; then echo "Outdated Alpine builder packages $older" >&2; exit 1; fi
cd /build
cp /lib/apk/db/installed alpine-builder.packages
bash /src/scripts/build/build_alpine_base.sh >&2
mkdir kernel
tar xf alpine-minirootfs-*.tar.gz -C kernel
cp /etc/apk/repositories kernel/etc/apk/repositories
# This tree starts from the original minirootfs, even after the outer
# builder was upgraded. Update it independently without running triggers.
apk --root /build/kernel --no-network --no-scripts upgrade >&2
if grep -qx 'artifact_profile=full' /build/userspace/profile; then
    # virt lacks the dynamic ftrace call sites required by the LSM trampoline.
    # Only the VM storage/network drivers in the initramfs are qualified here.
    apk --root /build/kernel --no-network --no-scripts add linux-firmware-none linux-lts zfs-lts busybox-static >&2
else
    apk --root /build/kernel --no-network --no-scripts add linux-virt busybox-static >&2
fi
older=$(apk --root /build/kernel --no-network -q version -l '<')
if [ -n "$older" ]; then echo "Outdated kernel package inputs $older" >&2; exit 1; fi
tar --exclude='rootfs-build/dev/*' -cf - rootfs-build kernel/boot kernel/lib/modules kernel/bin/busybox.static \
    kernel/lib/apk/db/installed alpine-builder.packages
INSIDE

# The offline builder resolves the public label inside its own container.
expected_release=$(python3 -IB "$L400_SRC_DIR/scripts/build/release_version.py")
printf '%s\n' "$expected_release" | cmp - "$ROOTFS_DIR/opt/l400/release-version"
export KERNEL_MODULE_ROOT="$OUTPUT_DIR/kernel"
export L400_BUSYBOX="$KERNEL_MODULE_ROOT/bin/busybox.static"
modules=("$KERNEL_MODULE_ROOT"/lib/modules/*)
[[ ${#modules[@]} == 1 && -d "${modules[0]}" ]]
KERNEL_VERSION="${modules[0]##*/}"
export KERNEL_VERSION
if [[ -L "${modules[0]}/vmlinuz" ]]; then unlink "${modules[0]}/vmlinuz"; fi
# Some kmod builds do not support gzip. Expand the private tree before depmod.
find "${modules[0]}" -type f -name '*.ko.gz' -exec gzip -d {} +
depmod -b "$KERNEL_MODULE_ROOT" "$KERNEL_VERSION"
cp "$KERNEL_MODULE_ROOT/boot/vmlinuz-${KERNEL_VERSION##*-}" "$OUTPUT_DIR/vmlinuz"
printf '%s\n' "$KERNEL_VERSION" > "$OUTPUT_DIR/kernel-version"
if grep -qx 'artifact_profile=full' "$USERSPACE_DIR/profile"; then
    config="$KERNEL_MODULE_ROOT/boot/config-$KERNEL_VERSION"
    for feature in BPF_LSM DEBUG_INFO_BTF DYNAMIC_FTRACE_WITH_DIRECT_CALLS CGROUPS MEMCG CGROUP_PIDS CFS_BANDWIDTH; do
        grep -qx "CONFIG_$feature=y" "$config" || { echo "Kernel lacks CONFIG_$feature" >&2; exit 1; }
    done
    lsm=$(sed -n 's/^CONFIG_LSM="\([a-z0-9_,]*\)"$/\1/p' "$config")
    [[ $lsm =~ ^[a-z0-9_]+(,[a-z0-9_]+)*$ ]]
    [[ ,$lsm, == *,bpf,* ]] || lsm+=,bpf
    printf 'lsm=%s\n' "$lsm" > "$ROOTFS_DIR/opt/l400/kernel-lsm"
    test -s "$USERSPACE_DIR/hooks/l400-ebpf"
fi
export EMBED_LIVE_ROOTFS=0 SQUASHFS_COMPRESSION=zstd
bash "$L400_SRC_DIR/scripts/build/build_initramfs.sh"
bash "$L400_SRC_DIR/scripts/build/build_iso.sh"
