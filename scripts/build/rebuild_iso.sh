#!/bin/bash
# rebuild_iso.sh - Rebuild Linux/400 ISO with custom syslinux.cfg
# Keep the bootloader of the supplied Alpine ISO.
set -euo pipefail
L400_SRC_DIR="${L400_SRC_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"

ALPINE_ISO="${1:-/tmp/alpine.iso}"
OUTPUT="${2:-linux400-$(python3 -IB "${L400_SRC_DIR}/scripts/build/release_version.py").iso}"
SYSLINUX_CFG="${3:-${L400_SRC_DIR}/output/l400_apps/boot/syslinux/syslinux.cfg}"

if [ ! -f "$ALPINE_ISO" ]; then
    echo "Error: Alpine ISO not found"
    exit 1
fi

if [[ ! -f "$SYSLINUX_CFG" || -e "$OUTPUT" || -L "$OUTPUT" ]]; then
    echo "Specify a readable syslinux.cfg and a new output path." >&2
    exit 1
fi

echo "=== Building Linux/400 ISO ==="

xorriso \
    -indev "$ALPINE_ISO" \
    -outdev "$OUTPUT" \
    -map "$SYSLINUX_CFG" /boot/syslinux/syslinux.cfg \
    -return_with FAILURE 32 \
    -commit

echo "=== ISO ready: $OUTPUT ==="
ls -lh "$OUTPUT"