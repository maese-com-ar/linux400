#!/bin/bash
# Start the interactive Linux/400 development environment
# - Check for host kernel >= 6.11
# - Create and configure a local virtual ZFS pool
# - Start the multi-architecture image with the current kernel and pool

set -e

echo "=== Checking system requirements ==="
# Extract kernel major and minor versions (e.g. 6.11)
KVER=$(uname -r | grep -o '^[0-9]\+\.[0-9]\+')

if awk "BEGIN {exit !($KVER < 6.11)}"; then
    echo "=========================================================="
    echo " CRITICAL ERROR: BPF check failed"
    echo " Current kernel version: $KVER."
    echo " The project requires kernel >= 6.11"
    echo " to compile and load asynchronous Aya kfuncs (bindgen)."
    echo "=========================================================="
    exit 1
else
    echo "✅ Kernel $KVER detected (supported)."
fi

echo "=== Configuring local ZFS dataset ==="
mkdir -p .docker
ABS_IMG_PATH="$(pwd)/.docker/linux400zfs.img"

if [ ! -f "$ABS_IMG_PATH" ]; then
    echo "--> Creating a 2 GB sparse disk for the ZFS pool..."
    truncate -s 2G "$ABS_IMG_PATH"
fi

if ! zpool list linux400pool > /dev/null 2>&1; then
    echo "--> Creating zpool 'linux400pool' (requires root privileges)..."
    sudo zpool create linux400pool "$ABS_IMG_PATH"
    
    echo "--> Configuring extended attributes for eBPF..."
    sudo zfs set xattr=sa linux400pool
    sudo zfs set dnodesize=auto linux400pool
    sudo zfs set compression=lz4 linux400pool
else
    echo "✅ Pool 'linux400pool' already exists."
fi

# Get the actual pool mount point for Docker
ZFS_MOUNT=$(zfs get -H -o value mountpoint linux400pool || sudo zfs get -H -o value mountpoint linux400pool)

echo "=== Starting Linux/400 development container ==="
echo "Mounting local ZFS pool ($ZFS_MOUNT) at /data in the container"

# Run with privileges for BPF hooks and mount ZFS
docker run --rm -it --privileged \
  -v /sys/kernel/debug:/sys/kernel/debug \
  -v "$(pwd)":/linux400 \
  -v "$ZFS_MOUNT":/data \
  acastiglia/linux400-build-env:latest
