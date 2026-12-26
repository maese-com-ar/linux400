#!/usr/bin/env bash
# Verify the packaged live console without changing a previous build.
set -euo pipefail
source_dir="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
check="$source_dir/scripts/test/console_login.py"
if [[ "$#" -gt 0 ]]; then
    exec python3 -B "$check" "$@"
fi

output="${OUTPUT_DIR:-$source_dir/output}"
root="${ROOTFS_DIR:-$output/rootfs-build}"
if [[ -n "${ROOTFS_DIR:-}" || -e "$root" || -L "$root" ]]; then
    exec python3 -B "$check" --rootfs "$root"
fi

# Preserve the standalone builder path when no unpacked medium exists.
for name in bin/{os400-tui,l400-loader,c400c,clc,l400cmd} lib/libl400.a; do
    if [[ ! -s "$output/userspace/$name" ]]; then
        echo "Missing $output/userspace/$name. Build userspace first or specify --iso and --iso-sha256." >&2
        exit 1
    fi
done
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
ROOTFS_DIR="$work/root" OUTPUT_DIR="$output" "$source_dir/scripts/build/build_alpine_base.sh"
python3 -B "$check" --rootfs "$work/root"
