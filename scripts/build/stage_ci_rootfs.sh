#!/usr/bin/env bash
# Stage the Degraded CI filesystem and its matching boot inputs.
set -euo pipefail
umask 022

if [[ $# != 1 || ! $1 =~ ^sha256:[0-9a-f]{64}$ ]]; then
    echo "Expected the full ID of the acquired Alpine image." >&2
    exit 2
fi
L400_SRC_DIR=$(cd "$(dirname "$0")/../.." && pwd)
OUTPUT_DIR=$(realpath -e "${OUTPUT_DIR:-$L400_SRC_DIR/output}")
source "$L400_SRC_DIR/scripts/build/build_alpine_base.sh"
require_distribution_notices
require_distribution_logo
[[ -d "$RECOVERY_TOOLS" && ! -L "$RECOVERY_TOOLS" ]] || { echo 'Stage the verified recovery tools first.' >&2; exit 2; }
notices=()
for name in "${DIST_NOTICES[@]}"; do
    notices+=(-v "$L400_SRC_DIR/$name:/src/$name:ro")
done
for item in rootfs-build kernel vmlinuz kernel-version; do
    if [[ -e $OUTPUT_DIR/$item || -L $OUTPUT_DIR/$item ]]; then
        echo "Use a fresh stage without $item." >&2
        exit 2
    fi
done
if ! userspace_inputs_available || [[ $(< "$USERSPACE_DIR/profile") != artifact_profile=degraded ]]; then
    echo "Expected staged Degraded userspace." >&2
    exit 2
fi

# Local rehearsals can reuse the release's signed APK cache and minirootfs.
inputs=()
if [[ -n ${L400_APK_CACHE:-} ]]; then
    verify_minrootfs "$OUTPUT_DIR/$MINIROOT"
    cache=$(realpath -e "$L400_APK_CACHE")
    for repo in main community; do test -s "$cache/$repo/$ARCH/APKINDEX.tar.gz"; done
    inputs=(--network none -e L400_APK_CACHE=/cache
        -v "$cache:/cache:ro" -v "$OUTPUT_DIR/$MINIROOT:/build/$MINIROOT:ro")
fi

# As in build_alpine_media.sh, chroot has no /proc. Limit the descriptor scan
# and keep the archive off the Docker log driver. Extract as the runner so
# recursive ownership changes cannot clear the packaged BusyBox helper mode.
docker run --rm --pull=never -i --log-driver=none --pids-limit 256 --ulimit nofile=4096:4096 \
    -v "$L400_SRC_DIR/scripts:/src/scripts:ro" \
    -v "$L400_SRC_DIR/examples:/src/examples:ro" \
    -v "$L400_SRC_DIR/libl400/Cargo.toml:/src/libl400/Cargo.toml:ro" \
    -v "$L400_SRC_DIR/$DIST_LOGO:/src/$DIST_LOGO:ro" \
    "${notices[@]}" \
    -v "$USERSPACE_DIR:/build/userspace:ro" \
    -v "$(realpath -e "$RECOVERY_TOOLS"):/build/recovery-tools:ro" \
    -e L400_SRC_DIR=/src -e OUTPUT_DIR=/build "${inputs[@]}" "$1" sh -eu <<'INSIDE' | tar --no-same-owner -xpf - -C "$OUTPUT_DIR"
set --
if [ -n "${L400_APK_CACHE:-}" ]; then
    printf '/cache/main\n/cache/community\n' > /etc/apk/repositories
    set -- --no-network
fi
# A current image tag can still predate package updates on its stable branch.
apk --no-cache "$@" upgrade --no-self-upgrade >&2
apk add --no-cache "$@" bash curl python3 tar >&2
bash /src/scripts/build/build_alpine_base.sh >&2
cd /build
# Keep the host kernel and post-install triggers out of the guest. Reuse the
# verified minirootfs and the same signed repositories as the target.
mkdir kernel
tar xf alpine-minirootfs-*.tar.gz -C kernel
if [ -n "${L400_APK_CACHE:-}" ]; then
    cp /etc/apk/repositories kernel/etc/apk/repositories
else
    cp rootfs-build/etc/apk/repositories kernel/etc/apk/repositories
fi
apk --root /build/kernel "$@" --no-scripts upgrade --no-self-upgrade >&2
apk --root /build/kernel "$@" --no-scripts add linux-virt busybox-static >&2
tar --exclude='rootfs-build/dev/*' -cf - rootfs-build kernel/boot kernel/lib/modules kernel/bin/busybox.static
INSIDE
helper="$OUTPUT_DIR/rootfs-build/bin/bbsuid"
[[ -f $helper && ! -L $helper && $(stat -c %a:%u "$helper") == "4111:$EUID" ]]
kernel="$OUTPUT_DIR/kernel"
modules=("$kernel"/lib/modules/*)
[[ ${#modules[@]} == 1 && -d ${modules[0]} && ! -L ${modules[0]} ]]
version=${modules[0]##*/}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+-[0-9]+-virt$ ]]
[[ -x $kernel/bin/busybox.static && -s $kernel/boot/vmlinuz-virt ]]
if [[ -L ${modules[0]}/vmlinuz ]]; then unlink "${modules[0]}/vmlinuz"; fi
find "${modules[0]}" -type f -name '*.ko.gz' -exec gzip -d {} +
depmod -b "$kernel" "$version"
cp "$kernel/boot/vmlinuz-virt" "$OUTPUT_DIR/vmlinuz"
printf '%s\n' "$version" > "$OUTPUT_DIR/kernel-version"
if [[ -n ${GITHUB_OUTPUT:-} ]]; then
    printf 'kernel_version=%s\n' "$version" >> "$GITHUB_OUTPUT"
fi
