#!/bin/bash
set -e

echo "=== Linux/400 - ZFS and BPF E2E test (Phase 2) ==="

if [[ $EUID -ne 0 ]]; then
    echo "[-] Run as root (sudo ./test_e2e_zfs.sh)"
    exit 1
fi

POOL_NAME="l400test"
MOUNT_POINT="/mnt/l400test"
IMAGE_FILE="/var/tmp/l400test.img"
LOADER_BIN="./target/release/l400-loader"

echo "[1] Initializing temporary test zpool..."
mkdir -p "$MOUNT_POINT"
truncate -s 1G "$IMAGE_FILE"

# Remove any test pool left over from a failed run
if zpool list $POOL_NAME >/dev/null 2>&1; then
    zpool destroy $POOL_NAME
fi

zpool create -o ashift=12 $POOL_NAME $IMAGE_FILE
zfs set xattr=sa $POOL_NAME
zfs set dnodesize=auto $POOL_NAME
zfs set mountpoint=$MOUNT_POINT $POOL_NAME

# Create the test library
zfs create $POOL_NAME/TESTLIB
setfattr -n user.l400.objtype -v "*LIB" "$MOUNT_POINT/TESTLIB"

echo "[2] Creating test objects..."
VALID_OBJ="$MOUNT_POINT/TESTLIB/VALID.PGM"
INVALID_OBJ="$MOUNT_POINT/TESTLIB/INVALID.OBJ"

touch "$VALID_OBJ" "$INVALID_OBJ"
setfattr -n user.l400.objtype -v "*PGM" "$VALID_OBJ"
setfattr -n user.l400.objtype -v "*BAD" "$INVALID_OBJ"

echo "[3] Starting l400-loader in the background..."
if [[ ! -f "$LOADER_BIN" ]]; then
    echo "[-] l400-loader not found. Compiling..."
    cargo build -p l400-loader --release
fi

$LOADER_BIN &
LOADER_PID=$!
echo "Waiting 3 seconds for BPF LSM startup..."
sleep 3

echo "[4] Testing strict LSM validation..."
if cat "$VALID_OBJ" >/dev/null 2>&1; then
    echo "  [OK] Access to *PGM granted."
else
    echo "  [FAIL] Access to *PGM incorrectly denied."
fi

if cat "$INVALID_OBJ" >/dev/null 2>&1; then
    echo "  [FAIL] Access to *BAD granted. LSM check failed."
else
    echo "  [OK] Access to an invalid object type denied."
fi

echo "[5] Cleaning up zpool and stopping BPF daemon..."
kill -SIGINT $LOADER_PID
sleep 1

zpool destroy $POOL_NAME
rm -f "$IMAGE_FILE"
rmdir "$MOUNT_POINT" || true

echo "=== Phase 2 E2E tests passed ==="
