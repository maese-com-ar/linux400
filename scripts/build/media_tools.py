#!/usr/bin/env python3
"""Pin private x86_64 ISO tools and ordinary OVMF, independent of the host installation."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
from urllib.error import HTTPError

VERSIONS = {"grub": "2.14", "mtools": "4.0.51", "xorriso": "1.5.8",
            "squashfs-tools": "4.7.5", "ovmf": "2026.11", "qemu": "11.2.0", "util-linux": "2.42.4"}
COMMANDS = {
    "mcopy": "mtools", "mformat": "mtools", "xorriso": "xorriso",
    "grub-mkrescue": "grub", "grub-mkstandalone": "grub", "mksquashfs": "squashfs-tools",
    "qemu-system-x86_64": "qemu", "qemu-img": "qemu", "findmnt": "util-linux", "lsblk": "util-linux",
}
GNU = "https://ftp.gnu.org/gnu"
GITHUB = "https://api.github.com/repos"
RELEASES = {"squashfs-tools": "plougher/squashfs-tools", "ovmf": "tianocore/edk2"}
SOURCE_HASHES = {
    "mtools": "368d0b601724513f14feed232c4deba0cf24167fdab58dd5eb3f5938e42fb817",
    "xorriso": "319e3675cd7d986bf71d36596ca7b03dac172a758462bedcbbd298a7f86f36cc",
    "ovmf": "8b00822d65102b902e0473dbe6e2902c774233f49fb860c19336a9639ee606b9",
}
FIRMWARE = {
    "OVMF_CODE_4M.fd": "fc61ed529356a0e234f08949b0e88794eac0b4406f7d0e296ade3a3c5952279e",
    "OVMF_VARS_4M.fd": "5d2ac383371b408398accee7ec27c8c09ea5b74a0de0ceea6513388b15be5d1e",
}


def upstream(name):
    if name == "qemu":
        return "https://download.qemu.org/"
    if name == "util-linux":
        return "https://www.kernel.org/pub/linux/utils/util-linux/"
    if name in RELEASES:
        return f"{GITHUB}/{RELEASES[name]}/releases/latest"
    return f"{GNU}/{name}/"


def latest(name, body):
    if name in RELEASES:
        data = json.loads(body)
        if data["prerelease"] is False and data["draft"] is False:
            return stable_tag(name, data["tag_name"])
        raise ValueError("No stable release tag")
    candidates = re.findall(fr'href="/?{re.escape(name)}-([0-9]+(?:\.[0-9]+)+)\.tar\.(?:gz|xz)"',
                            body.decode("utf-8"))
    return max(candidates, key=lambda text: tuple(int(field) for field in text.split(".")))


def stable_tag(name, tag):
    if name == "ovmf" and (match := re.fullmatch(r"edk2-stable([0-9]{4})(0[1-9]|1[0-2])", tag)):
        return f"{match[1]}.{match[2]}"
    if name == "squashfs-tools" and re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", tag):
        return tag
    raise ValueError("No stable release tag")


def github_release(name, fetch, redirect, item):
    try:
        body = fetch(item["source"])
    except HTTPError as error:
        error.close()
        if redirect is None or error.code not in (502, 503, 504):
            raise
        # GitHub designates this release as latest. Never infer it from Git tags.
        repo = RELEASES[name]
        base = f"https://github.com/{repo}/releases"
        item.update(api_status=error.code, fallback=base + "/latest")
        destination = redirect(repo)
        prefix = base + "/tag/"
        if not destination.startswith(prefix):
            raise ValueError("Unexpected latest release destination")
        version = stable_tag(name, destination[len(prefix):])
        item["release"] = destination
        return version
    return latest(name, body)


def audit(fetch, redirect=None):
    results = {}
    for name, pin in VERSIONS.items():
        source = upstream(name)
        item = results[name] = dict(source=source, pin=pin, current=False)
        try:
            if name in RELEASES:
                version = github_release(name, fetch, redirect, item)
            else:
                body = fetch(source)
                if name == "util-linux":
                    releases = re.findall(r'href="v(\d+\.\d+)/"', body.decode("utf-8"))
                    series = max(releases, key=lambda text: tuple(map(int, text.split("."))))
                    item["series"] = source + f"v{series}/"
                    body = fetch(item["series"])
                version = latest(name, body)
            item.update(latest_stable=version, current=version == pin)
        except Exception as error:
            item["error"] = str(error)
    return results


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def capture(output):
    """Observe the same executables available to the build and its offline VM."""
    commands = {}
    fallback = output / "host-tools/mtools/extracted/usr/bin"
    for binary, project in COMMANDS.items():
        path = shutil.which(binary)
        if path is None and project == "mtools":
            path = shutil.which(binary, path=str(fallback))
        if path is None:
            raise ValueError(f"Missing media tool {binary}")
        flag = "-version" if project in ("xorriso", "squashfs-tools") else "--version"
        details = subprocess.check_output([path, flag], stderr=subprocess.PIPE, text=True, timeout=15)
        commands[binary] = dict(banner=details.splitlines()[0].strip(), sha256=digest(Path(path)))
    firmware = Path(os.environ.get("L400_OVMF_DIR", "/usr/share/OVMF"))
    return dict(commands=commands, firmware_sha256={name: digest(firmware / name) for name in FIRMWARE})


def matches_release(project, banner):
    # The first version field identifies the executable. A later number
    # (e.g. build date, linked library or packaging note) is not evidence.
    field = re.search(r"(?<!\S)([0-9]+\.[0-9]+\S*)", banner)
    if field is None:
        return False
    version = VERSIONS[project]
    if project == "grub":
        return re.fullmatch(re.escape(version) + r"(?:-[0-9]+(?:ubuntu[0-9.]+)?)?", field[1]) is not None
    return field[1] == version


def review(data):
    commands = data["commands"]
    firmware = data["firmware_sha256"]
    if set(commands) != set(COMMANDS) or set(firmware) != set(FIRMWARE):
        raise ValueError("Incomplete media tool set")
    pending = set()
    for binary, project in COMMANDS.items():
        item = commands[binary]
        banner = item["banner"]
        if (not 0 < len(banner) <= 256 or not banner.isprintable()
                or not re.fullmatch("[a-f0-9]{64}", item["sha256"])):
            raise ValueError("Invalid tool identity")
        if not matches_release(project, banner):
            pending.add(project)
    if not all(re.fullmatch("[0-9a-f]{64}", value) for value in firmware.values()):
        raise ValueError("Invalid firmware record")
    if firmware != FIRMWARE:
        pending.add("ovmf")
    return sorted(pending)


def source(name):
    if name == "ovmf":
        return f"https://deb.debian.org/debian/pool/main/e/edk2/ovmf-generic_{VERSIONS[name]}+ds-1_all.deb"
    return upstream(name) + f"{name}-{VERSIONS[name]}.tar.gz"


def prepare_inputs(directory, cache):
    # Verify the whole set before extracting or building anything.
    for name, expected in SOURCE_HASHES.items():
        url = source(name)
        path = directory / url.rsplit("/", 1)[1]
        if cache is None:
            subprocess.run(["curl", "--proto", "=https", "--proto-redir", "=https", "--retry", "2",
                            "--fail", "--silent", "--show-error", "--location", "--max-time", "300",
                            url, "--output", path], check=True)
        else:
            entry = cache / path.name
            if entry.is_symlink() or not entry.is_file():
                raise ValueError(f"Expected regular cached package {path.name}")
            shutil.copyfile(entry, path)
        if digest(path) != expected:
            raise ValueError(f"Unexpected SHA-256 for {name}")


def verify_private(prefix):
    for binary, name in (("mformat", "mtools"), ("mcopy", "mtools"), ("xorriso", "xorriso")):
        version = "-version" if name == "xorriso" else "--version"
        output = subprocess.check_output([prefix / "bin" / binary, version], text=True,
                                         timeout=15, stderr=subprocess.STDOUT)
        if not matches_release(name, output.splitlines()[0]):
            raise ValueError(f"Unexpected {binary} version")
    for filename, expected in FIRMWARE.items():
        path = prefix / "OVMF" / filename
        if path.is_symlink() or digest(path) != expected:
            raise ValueError(f"Unexpected {filename}")


def install(destination, cache):
    if (not destination.is_absolute() or destination.resolve() != destination
            or not re.fullmatch(r"/[A-Za-z0-9._+/-]+", str(destination))
            or destination.exists() or destination.is_symlink() or not destination.parent.is_dir()):
        raise ValueError("Use a new canonical absolute directory without spaces and an existing parent")
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix=".l400-media-") as temporary:
        work = Path(temporary)
        prepare_inputs(work, cache)
        stage = work / "stage"
        for name in ("mtools", "xorriso"):
            archive = work / source(name).rsplit("/", 1)[1]
            subprocess.run(["tar", "-xzf", archive, "--no-same-owner"], cwd=work, check=True)
            directory = work / f"{name}-{VERSIONS[name]}"
            extra = ["--without-x"] if name == "mtools" else []
            subprocess.run(["./configure", f"--prefix={destination}", *extra], cwd=directory, check=True)
            subprocess.run(["make", "-j2"], cwd=directory, check=True)
            subprocess.run(["make", "install", f"DESTDIR={stage}"], cwd=directory, check=True)
        prefix = stage / destination.relative_to("/")
        subprocess.run(["dpkg-deb", "-x", work / source("ovmf").rsplit("/", 1)[1], work / "package"], check=True)
        (prefix / "OVMF").mkdir()
        for filename in FIRMWARE:
            shutil.copyfile(work / "package/usr/share/OVMF" / filename, prefix / "OVMF" / filename)
        verify_private(prefix)
        subprocess.run(["mv", "-T", "--no-clobber", prefix, destination], check=True)
        if prefix.exists():
            raise FileExistsError(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="New absolute private directory")
    parser.add_argument("--verify", action="store_true", help="Verify an existing private installation")
    parser.add_argument("--cache", type=Path, help="Use the three local source archives without a network")
    args = parser.parse_args()
    os.umask(0o077)
    if args.verify:
        if args.cache:
            parser.error("Use --cache only for installation")
        verify_private(args.destination)
    else:
        install(args.destination, args.cache)
