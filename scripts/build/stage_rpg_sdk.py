"""Stage only the native compiler, its target libraries and licensing notices."""
import argparse
import hashlib
from pathlib import Path
import shutil
import stat
import tempfile
import tomllib

from package_rpg_toolchain import canonical, new_file, rustc_identity, verify


def files(sdk, target):
    if target not in ("x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"):
        raise ValueError("Expected the official Rust native-musl SDK")
    drivers = list((sdk / "lib").glob("librustc_driver-*.so"))
    if len(drivers) != 1:
        raise ValueError("Expected one rustc driver")
    yield sdk / "bin/rustc"
    yield drivers[0]
    for directory in [sdk / "lib/rustlib" / target, sdk / "share/doc/rust"]:
        if directory.is_symlink() or not directory.is_dir() or directory.resolve() != directory:
            raise ValueError("Unsafe Rust SDK directory")
        for path in sorted(directory.rglob("*")):
            if path.is_symlink():
                raise ValueError("Unexpected symlink in Rust SDK")
            if not path.is_dir():
                yield path


def digest(source):
    with source.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def stage(sdk, package, destination, target, channel):
    manifest = verify(package, target)
    with tempfile.TemporaryDirectory() as work:
        identity = rustc_identity(sdk / "bin/rustc", Path(work), [])
    if identity != manifest["rustc"] or "release: " + channel not in identity["verbose"].splitlines():
        raise ValueError("Native SDK differs from the RPG producer or the project's Rust pin")
    destination.mkdir(mode=0o755)
    hashes = {}
    for path in files(sdk, target):
        relative = path.relative_to(sdk)
        mode = path.lstat().st_mode
        if (not stat.S_ISREG(mode) or mode & 0o6022 or path.resolve() != path
                or path.stat().st_size > 512 * 1024**2):
            raise ValueError(f"Unexpected SDK file: {relative}")
        output = destination / relative
        output.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, output)
        output.chmod(0o755 if mode & 0o111 else 0o644)
        hashes[str(relative)] = digest(output)
        if hashes[str(relative)] != digest(path):
            raise ValueError("SDK changed during staging")
    if not any(name.startswith(f"lib/rustlib/{target}/lib/libstd-") and name.endswith(".rlib") for name in hashes):
        raise ValueError("Missing native standard library")
    new_file(destination / "sdk.json", canonical({"rustc": identity, "files": hashes}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("sdk", "package", "destination", "pin"):
        parser.add_argument("--" + field, type=Path, required=True)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    stage(args.sdk.resolve(strict=True), args.package, args.destination, args.target,
          tomllib.loads(args.pin.read_text())["toolchain"]["channel"])
