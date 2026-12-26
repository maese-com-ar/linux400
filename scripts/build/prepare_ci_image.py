#!/usr/bin/env python3
"""Scoped CI image reuse. Cold pulls require explicit elapsed cooldown, never retries.

No login, credential/config reads, alternate registry, or registry token requests.
Cache provenance trusts the scoped Actions cache and original successful Docker
pull; archive/config hashes verify integrity, not a new registry attestation.
"""
import argparse
import datetime as dt
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import sys
import tarfile
import tempfile

MAX_ARCHIVE = 256 * 1024 * 1024
MAX_METADATA = 64 * 1024
SHA = re.compile(r"sha256:[0-9a-f]{64}\Z")


def digest(path):
    value = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            value.update(chunk)
    return value.hexdigest()


def regular(path, maximum):
    m = path.lstat()
    if not stat.S_ISREG(m.st_mode) or m.st_nlink != 1 or m.st_size > maximum:
        raise ValueError(f"Unsafe or oversized cache member: {path.name}")


def command(args):
    result = subprocess.run(args, capture_output=True, text=True, timeout=180)
    if result.returncode:
        raise RuntimeError(f"{args[0]} operation failed ({result.returncode}): "
                           f"{result.stderr[-16384:]}")
    return result.stdout


def inspect(image):
    values = json.loads(command(["docker", "image", "inspect", image]))
    if not isinstance(values, list) or len(values) != 1:
        raise ValueError("One exact image required")
    value = values[0]
    if not SHA.fullmatch(value.get("Id", "")):
        raise ValueError("Invalid image config identity")
    if value.get("Os") != "linux" or value.get("Architecture") != "amd64":
        raise ValueError("Expected linux/amd64 CI image")
    return value


def registry_digest(value, reference):
    repository = reference.split("@", 1)[0].split(":", 1)[0]
    candidates = value.get("RepoDigests", [])
    candidates = [d for d in candidates if isinstance(d, str)
                  and d.split("@", 1)[0] in (repository, "docker.io/library/" + repository)
                  and "@" in d and SHA.fullmatch(d.split("@", 1)[1])]
    if "@" in reference:
        candidates = [d for d in candidates if d.split("@", 1)[1] == reference.split("@", 1)[1]]
    if not candidates:
        raise ValueError("Original official Hub repository digest required")
    return sorted(candidates)[0]


def archive_config(path, expected):
    # Inspect selected members only. Never extract archive paths to the host.
    with tarfile.open(path, "r:*") as archive:
        member = archive.getmember("manifest.json")
        if not member.isfile() or member.size > MAX_METADATA:
            raise ValueError("Invalid saved-image manifest")
        manifests = json.load(archive.extractfile(member))
        if len(manifests) != 1:
            raise ValueError("Cache must contain exactly one saved image")
        name = manifests[0]["Config"]
        parts = PurePosixPath(name)
        if parts.is_absolute() or ".." in parts.parts:
            raise ValueError("Unsafe config archive path")
        member = archive.getmember(name)
        if not member.isfile() or member.size > MAX_METADATA:
            raise ValueError("Invalid saved-image config")
        raw = archive.extractfile(member).read()
        if "sha256:" + hashlib.sha256(raw).hexdigest() != expected:
            raise ValueError("Saved config identity mismatch")
        config = json.loads(raw)
        if config.get("os") != "linux" or config.get("architecture") != "amd64":
            raise ValueError("Saved config platform mismatch")


def restore(directory, reference):
    record_path, archive_path = directory / "provenance.json", directory / "image.tar"
    if record_path.is_symlink() or archive_path.is_symlink():
        raise ValueError("Cache aliases are not accepted")
    if not record_path.exists() and not archive_path.exists():
        return None
    regular(record_path, MAX_METADATA)
    regular(archive_path, MAX_ARCHIVE)
    record = json.loads(record_path.read_text())
    if set(record) != {"version", "reference", "platform", "image_id", "repo_digest", "archive_sha256", "acquired_at"}:
        raise ValueError("Unexpected cache provenance fields")
    if type(record["version"]) is not int or any(not isinstance(record[k], str) for k in record if k != "version"):
        raise ValueError("Invalid cache provenance types")
    if record["version"] != 2 or record["reference"] != reference or record["platform"] != "linux/amd64":
        raise ValueError("Cache provenance target mismatch")
    if not SHA.fullmatch(record["image_id"]):
        raise ValueError("Invalid cached image identity")
    utc(record["acquired_at"])
    registry_digest({"RepoDigests": [record["repo_digest"]]}, reference)
    if digest(archive_path) != record["archive_sha256"]:
        raise ValueError("Cached archive integrity mismatch")
    archive_config(archive_path, record["image_id"])
    command(["docker", "image", "load", "--input", str(archive_path)])
    actual = inspect(record["image_id"])
    if actual["Id"] != record["image_id"]:
        raise ValueError("Loaded image identity mismatch")
    # Docker save/load need not retain RepoDigests; original digest is provenance,
    # not a claim of fresh remote verification. Use the exact config ID offline.
    return record["image_id"]


def save(directory, reference, value):
    original = registry_digest(value, reference)
    with tempfile.TemporaryDirectory(prefix="prepare-", dir=directory) as scratch:
        archive = Path(scratch) / "image.tar"
        command(["docker", "image", "save", "--output", str(archive), reference])
        regular(archive, MAX_ARCHIVE)
        archive_config(archive, value["Id"])
        record = {"version": 2, "reference": reference, "platform": "linux/amd64",
                  "image_id": value["Id"], "repo_digest": original,
                  "archive_sha256": digest(archive),
                  "acquired_at": dt.datetime.now(dt.timezone.utc).isoformat()}
        provenance = Path(scratch) / "provenance.json"
        provenance.write_text(json.dumps(record, indent=2) + "\n")
        os.chmod(archive, 0o600)
        os.chmod(provenance, 0o600)
        os.replace(archive, directory / "image.tar")
        os.replace(provenance, directory / "provenance.json")
    return value["Id"]


def prepare(directory, reference, pull_after=None, now=None, no_pull=False):
    if not re.fullmatch(r"[a-z][a-z0-9-]*(?::[a-zA-Z0-9_.-]+|@sha256:[0-9a-f]{64})", reference):
        raise ValueError("Explicit Docker Hub official-library reference required")
    directory.mkdir(parents=True, exist_ok=True, mode=0o700)
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError("Private cache directory required")
    cached = restore(directory, reference)
    if cached:
        return cached, "cache"
    # Only absence permits the cold path; corrupt cache never triggers fallback.
    result = subprocess.run(["docker", "image", "inspect", reference],
                            capture_output=True, text=True, timeout=30)
    if result.returncode == 0:
        return save(directory, reference, inspect(reference)), "local"
    if "No such image" not in result.stderr:
        raise RuntimeError("Image lookup failed; no pull fallback: " + result.stderr[-16384:])
    now = now or dt.datetime.now(dt.timezone.utc)
    if no_pull or pull_after is None or now < pull_after:
        raise RuntimeError("No verified cached/local image. Cold pull blocked until explicit "
                           "cooldown elapses; no login, alternate source or network pull attempted.")
    command(["docker", "image", "pull", "--platform", "linux/amd64", reference])
    return save(directory, reference, inspect(reference)), "single-approved-pull"


def utc(value):
    parsed = dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
    if parsed.utcoffset() != dt.timedelta(0):
        raise ValueError("Cooldown requires explicit UTC")
    return parsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image", required=True)
    parser.add_argument("--cache-dir", type=Path, required=True)
    parser.add_argument("--pull-after", type=utc)
    parser.add_argument("--no-pull", action="store_true")
    args = parser.parse_args()
    try:
        image, source = prepare(args.cache_dir, args.image, args.pull_after, no_pull=args.no_pull)
        print(f"Verified image {image}; source={source}; subsequent execution must use --pull=never")
        record = json.loads((args.cache_dir / "provenance.json").read_text())
        print(f"Original repository digest={record['repo_digest']}; acquired_at={record['acquired_at']}; tag={args.image} (mutable)")
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print(f"::notice title=Alpine provenance::{record['repo_digest']}; image_id={record['image_id']}; acquired_at={utc(record['acquired_at']).isoformat()}")
        output = os.environ.get("GITHUB_OUTPUT")
        if output:
            with open(output, "a") as target:
                target.write(f"image_id={image}\ncache_ready=true\nsource={source}\n")
    except (ValueError, RuntimeError, OSError, KeyError, tarfile.TarError) as error:
        message = str(error)[:2048].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print(f"::error title=Alpine image preparation failed::{message}")
        print(f"Image preparation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
