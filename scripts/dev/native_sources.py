"""Match native SDK archives and test images to the publishers' stable releases."""

from http.client import HTTPException
import json
from pathlib import Path
import re
import tomllib

SDK = Path("scripts/build/fetch_native_tool.sh")
DOCKER = Path("Dockerfile")
FIXTURES = Path("scripts/test/fixture_images.py")
LIFETIME = Path("scripts/test/test_private_pg_lifetime.sh")
INPUTS = (Path("scripts/dev/native_sources.py"), SDK, DOCKER, FIXTURES, LIFETIME)
ARCHES = {"x86_64": "X64", "aarch64": "ARM64"}
RELEASES = {"llvm": ("llvm/llvm-project", "llvmorg-"), "bpf-linker": ("aya-rs/bpf-linker", "v")}
UBUNTU = "https://changelogs.ubuntu.com/meta-release"
POSTGRES = "https://www.postgresql.org/versions.json"
BPF_CRATE = "https://crates.io/api/v1/crates/bpf-linker"
HASH = r"[0-9a-f]{64}"
VERSION = r"[0-9]+\.[0-9]+\.[0-9]+"


def one(values, label):
    if len(values) != 1:
        raise ValueError(f"Expected one {label}")
    return values[0]


def extract(text, pattern):
    return one(re.findall(pattern, text, re.M), f"native input for {pattern}")


def pins():
    """Read the files consumed by the build, without executing or sourcing them."""
    sdk, docker, fixtures = (path.read_text() for path in (SDK, DOCKER, FIXTURES))
    result = {}
    for name, (repository, _) in RELEASES.items():
        version = extract(sdk, rf"^    version=({VERSION})\n    url=\"https://github.com/{repository}/releases/")
        archives = {}
        for arch, target in ARCHES.items():
            marker = f"target={target}; " if name == "llvm" else ""
            archives[arch] = extract(sdk, rf"^    {name}/{arch}\) {marker}sha=({HASH}) ;;$")
        result[name] = dict(version=version, archives=archives)
    build_rust = extract(docker, rf"^    --default-toolchain ({VERSION}) && \\$")
    if build_rust != tomllib.loads(Path("rust-toolchain.toml").read_text())["toolchain"]["channel"]:
        raise ValueError("Docker and userspace Rust versions differ")
    release, digest = extract(docker, rf"^FROM ubuntu:(\d+\.\d+)@sha256:({HASH})$")
    if digest != extract(fixtures, rf'^UBUNTU = "ubuntu@sha256:({HASH})"$'):
        raise ValueError("Docker and Ubuntu test image digests differ")
    result["ubuntu"] = dict(version=release, sha256=digest)
    result["postgres-alpine"] = dict(sha256=extract(fixtures, rf'^POSTGRES = "postgres@sha256:({HASH})"$'))
    result["postgres"] = dict(sha256=extract(LIFETIME.read_text(), rf"^image=postgres@sha256:({HASH})$"))
    return result


def release(name, entry, fetch):
    repository, prefix = RELEASES[name]
    source = f"https://api.github.com/repos/{repository}/releases/latest"
    entry["source"] = source
    data = json.loads(fetch(source))
    tag = data["tag_name"]
    if data["draft"] is not False or data["prerelease"] is not False or not re.fullmatch(prefix + VERSION, tag):
        raise ValueError("Expected a published stable release")
    version = entry["latest_stable"] = tag[len(prefix):]
    if name == "bpf-linker":
        entry["registry"] = BPF_CRATE
        if json.loads(fetch(BPF_CRATE))["crate"]["max_stable_version"] != version:
            raise ValueError("GitHub and crates.io disagree on bpf-linker")
    archives = {}
    for arch, target in ARCHES.items():
        filename = (f"LLVM-{version}-Linux-{target}.tar.zst" if name == "llvm" else
                    f"bpf-linker-{arch}-unknown-linux-musl.tar.zst")
        asset = one([a for a in data["assets"] if a["name"] == filename], filename)
        url = f"https://github.com/{repository}/releases/download/{tag}/{filename}"
        if (asset["state"] != "uploaded" or asset["browser_download_url"] != url
                or not re.fullmatch("sha256:" + HASH, asset["digest"])):
            raise ValueError(f"Unexpected asset metadata for {filename}")
        archives[arch] = asset["digest"].removeprefix("sha256:")
    entry["latest"] = dict(version=version, archives=archives)


def ubuntu_version(payload):
    versions = []
    for block in payload.decode().strip().split("\n\n"):
        if re.search("^Supported: 1$", block, re.M):
            value = extract(block, r"^Version: ([0-9]{2}\.[0-9]{2})(?:\.[0-9]+)?(?: LTS)?$")
            versions.append(value)
    return max(versions, key=lambda s: tuple(map(int, s.split("."))))


def postgres_version(payload):
    current = one([item for item in json.loads(payload)
                   if item["current"] is True and item["supported"] is True], "current PostgreSQL release")
    version = f"{current['major']}.{current['latestMinor']}"
    if not re.fullmatch(r"[0-9]+\.[0-9]+", version):
        raise ValueError("Unexpected PostgreSQL version")
    return version


def image_source(name, version):
    repository = name.split("-")[0]
    tag = version + ("-alpine" if name == "postgres-alpine" else "")
    return f"https://hub.docker.com/v2/repositories/library/{repository}/tags/{tag}"


def image(name, entry, version, fetch):
    source = image_source(name, version)
    tag = source.rsplit("/", 1)[-1]
    entry.update(source=source, latest_stable=version, versions=UBUNTU if name == "ubuntu" else POSTGRES)
    data = json.loads(fetch(source))
    arches = {item["architecture"] for item in data["images"] if item["os"] == "linux"}
    if (data["name"] != tag or data["tag_status"] != "active" or not {"amd64", "arm64"} <= arches
            or not re.fullmatch("sha256:" + HASH, data["digest"])):
        raise ValueError(f"Invalid image metadata for {name}:{tag}")
    entry["latest"] = dict(sha256=data["digest"].removeprefix("sha256:"))
    if name == "ubuntu":
        entry["latest"]["version"] = version


def audit(fetch):
    report = {}
    versions = {}
    for name, pin in pins().items():
        item = report[name] = dict(pin=pin, current=False)
        try:
            if name in RELEASES:
                release(name, item, fetch)
            else:
                source, parse = (UBUNTU, ubuntu_version) if name == "ubuntu" else (POSTGRES, postgres_version)
                if source not in versions:
                    versions[source] = parse(fetch(source))
                image(name, item, versions[source], fetch)
            item["current"] = item["pin"] == item["latest"]
        except (KeyError, TypeError, ValueError, OSError, HTTPException) as error:
            item["error"] = str(error) or "Upstream metadata unavailable"
    return report


def verified(report):
    """Recheck a pinned report against the local SDK and image inputs offline."""
    expected = pins()
    if not isinstance(report, dict) or report.keys() != expected.keys():
        return False
    for name, pin in expected.items():
        row = report[name]
        if (row["current"] is not True or "error" in row or row["pin"] != pin or row["latest"] != pin
                or ("version" in pin and row["latest_stable"] != pin["version"])):
            return False
        if name in RELEASES:
            if row["source"] != f"https://api.github.com/repos/{RELEASES[name][0]}/releases/latest":
                return False
        else:
            version = row["latest_stable"]
            if not re.fullmatch(r"[0-9]+\.[0-9]+", version):
                return False
            if (row["versions"] != (UBUNTU if name == "ubuntu" else POSTGRES)
                    or row["source"] != image_source(name, version)):
                return False
    return (report["bpf-linker"]["registry"] == BPF_CRATE
            and report["postgres"]["latest_stable"] == report["postgres-alpine"]["latest_stable"])
