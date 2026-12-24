#!/usr/bin/env bash
# Run the existing native release gate on a GNU host without using a GNU rustc.
# The container uses signed cached packages and never mounts the Docker socket.
set -euo pipefail
source_dir="$(cd "$(dirname "$0")/../.." && pwd)"
: "${L400_APK_CACHE:?Provide signed Alpine repositories}"
: "${L400_RPG_RUST_HOME:?Provide the official native-musl Rust SDK}"
: "${L400_RPG_WORK:?Provide a private directory for one build and its evidence}"
sdk="$(realpath -e "$L400_RPG_RUST_HOME")"
cache="$(realpath -e "$L400_APK_CACHE")"
work="$(realpath -e "$L400_RPG_WORK")"
target=x86_64-unknown-linux-musl
[[ $(id -u) != 0 && $(uname -m) == x86_64 && -x "$sdk/bin/rustc" && -x "$sdk/bin/cargo" ]]
[[ -d "$sdk/lib/rustlib/$target" && -d "$work" && "$work" != / && "$work" != "$source_dir" ]]
[[ "$cache$sdk$work$source_dir" != *:* ]]
options=(--source /source)
mounts=()
case "${1:-}" in
    build)
        registry=$(realpath -e "${L400_RPG_CARGO_HOME:?Provide an offline Cargo cache for this build}")
        [[ -d "$registry/registry" && "$registry" != *:* && ! -e "$work/build" ]]
        mounts=(-v "$registry:/cargo")
        options+=(--cargo /opt/l400/rust/bin/cargo --destination /out/build)
        ;;
    gate)
        # Keep the build tree read-only during requalification.
        package=$(realpath -e "${RPG_TOOLCHAIN_PACKAGE:-$work/build/package}")
        receipt=$(realpath -e "${L400_RPG_BUILD_RECEIPT:-$work/build/release-receipt.json}")
        [[ "$receipt" == "$(dirname "$package")/release-receipt.json" && "$package" == */package ]]
        [[ "$(dirname "$package")" != / && "$package" != *:* ]]
        mounts=(-v "$(dirname "$package"):/candidate:ro")
        options+=(--package /candidate/package --build-receipt /candidate/release-receipt.json)
        ;;
    *) echo "Usage: $0 {build|gate}" >&2; exit 2 ;;
esac
image=alpine:3.25.1@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e
docker run --pull=never --rm --network none --pids-limit 256 --memory 5g --cpus 2 \
    --ulimit nofile=4096:4096 --tmpfs /tmp:mode=1777,exec,nosuid,nodev,size=900m \
    -v "$source_dir:/source:ro" -v "$sdk:/opt/l400/rust:ro" -v "$cache:/cache:ro" \
    -v "$work:/out" "${mounts[@]}" -w /source -e CARGO_HOME=/cargo -e CARGO_NET_OFFLINE=true \
    -e CARGO_BUILD_JOBS=2 -e "OWNER=$(id -u)" -e "GROUP=$(id -g)" "$image" /bin/sh -ec '
        printf "/cache/main\n/cache/community\n" > /etc/apk/repositories
        apk --no-network upgrade >&2
        apk --no-network add git python3 binutils gcc musl-dev >&2
        older=$(apk --no-network -q version -l "<")
        if [ -n "$older" ]; then echo "Outdated RPG builder packages $older" >&2; exit 1; fi
        export PATH=/opt/l400/rust/bin:$PATH HOME=/tmp
        exec python3 -I -c "import os, sys
os.setgroups([])
os.setgid(int(os.environ[\"GROUP\"]))
os.setuid(int(os.environ[\"OWNER\"]))
os.execv(sys.executable, [sys.executable, \"-B\", *sys.argv[1:]])" "$@"
    ' run /source/scripts/build/rpg_release.py --report "/out/rpg-artifact-$1.json" "$1" \
    --target "$target" --rustc /opt/l400/rust/bin/rustc --readelf /usr/bin/readelf "${options[@]}"
