#!/usr/bin/env bash
# Install an official upstream binary under a new, explicit private prefix.
# Digests from the corresponding GitHub release asset metadata, 2026-12-24.
set -euo pipefail
if [[ $# != 2 || $2 != /* || -e $2 || -L $2 ]]; then
    echo "Usage: $0 {llvm|bpf-linker} NEW_ABSOLUTE_DIRECTORY" >&2
    exit 2
fi
arch=$(uname -m)
case "$1/$arch" in
    llvm/x86_64) target=X64; sha=d14d3b1a4aa77813d489e79ea27c9dd8f9d560f6be416ece307dffaf8e3a4c0b ;;
    llvm/aarch64) target=ARM64; sha=788ba56506544d98bb5a29e59ac1c80055d879faeb5b1c6c74c199a39ad68f38 ;;
    bpf-linker/x86_64) sha=0e9b2b30f68898177f1cb6f0ecbfa909a82479473a49a0ef66529fd088e3e410 ;;
    bpf-linker/aarch64) sha=248e25f5c6a7242b054bd8f705470abb7a5a79b2b7c07df347c5d7049b783452 ;;
    *) echo "Unsupported tool or architecture" >&2; exit 2 ;;
esac
if [[ $1 == llvm ]]; then
    version=23.1.8
    url="https://github.com/llvm/llvm-project/releases/download/llvmorg-$version/LLVM-$version-Linux-$target.tar.zst"
else
    version=0.13.0
    url="https://github.com/aya-rs/bpf-linker/releases/download/v$version/bpf-linker-$arch-unknown-linux-musl.tar.zst"
fi
dir=$(mktemp -d -- "$(dirname "$2")/.l400-sdk.XXXXXXXX")
trap 'rm -rf -- "$dir"' EXIT
curl --fail --silent --show-error --location --proto '=https' --retry 2 "$url" -o "$dir/release.tar.zst"
echo "$sha  $dir/release.tar.zst" | sha256sum -c -
mkdir -p "$dir/sdk/bin"
if [[ $1 == llvm ]]; then
    zstd -dc --long=30 "$dir/release.tar.zst" | tar -xf - --no-same-owner -C "$dir/sdk" --strip-components=1
    [[ $("$dir/sdk/bin/llvm-config" --version) == "$version" ]]
else
    tar --zstd -xf "$dir/release.tar.zst" --no-same-owner -C "$dir/sdk/bin" bpf-linker
    [[ $("$dir/sdk/bin/bpf-linker" --version) == "bpf-linker $version" ]]
fi
mv -T --no-clobber "$dir/sdk" "$2"
[[ ! -d "$dir/sdk" ]]
