#!/usr/bin/env python3
"""Offline file-level increments for quiescent developer artifact snapshots.

The SHA-pinned full tar is always required. This does not back up live Linux/400
objects, xattrs, databases, or service state. It never deletes an older backup.
"""

import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import tarfile
import tempfile
import zipfile

BLOCK = 1024 * 1024
MAX_TOTAL = 1024 * BLOCK
MAX_MANIFEST = BLOCK
MAX_FILES = 4096
MODES = {0o600, 0o644, 0o700, 0o755}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(stream):
    h = hashlib.sha256()
    for block in iter(lambda: stream.read(BLOCK), b""):
        h.update(block)
    return h.hexdigest()


def free_bytes(path):
    fs = os.statvfs(path)
    return fs.f_bavail * fs.f_frsize


def safe_name(name):
    require(isinstance(name, str) and name and "\\" not in name and "\0" not in name,
            "invalid artifact path")
    p = PurePosixPath(name)
    require(not p.is_absolute() and str(p) == name and all(x not in (".", "..") for x in p.parts),
            "noncanonical artifact path")
    return name


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON key")
        result[key] = value
    return result


def parse_manifest(data):
    require(len(data) <= MAX_MANIFEST, "manifest too large")
    return json.loads(data, object_pairs_hook=unique_object)


def entries(value):
    require(isinstance(value, list) and 0 < len(value) <= MAX_FILES, "invalid entry count")
    result = {}
    total = 0
    for row in value:
        name = safe_name(row["path"])
        require(name not in result, "duplicate artifact path")
        require(type(row["bytes"]) is int and row["bytes"] >= 0, "invalid artifact size")
        require(type(row["mode"]) is int and row["mode"] in MODES, "unsupported artifact mode")
        require(isinstance(row["sha256"], str) and re.fullmatch(r"[0-9a-f]{64}", row["sha256"]),
                "invalid artifact SHA256")
        total += row["bytes"]
        require(total <= MAX_TOTAL, "artifact set too large")
        result[name] = row
    for name in result:
        require(all(str(p) not in result for p in PurePosixPath(name).parents if str(p) != "."),
                "artifact path conflicts with a directory")
    return result


def stamp(fd):
    s = os.fstat(fd)
    return (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns, s.st_mode)


@contextlib.contextmanager
def pinned(path, expected_sha):
    require(re.fullmatch(r"[0-9a-f]{64}", expected_sha) is not None, "invalid pinned SHA256")
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as stream:
        before = stamp(fd)
        require(stat.S_ISREG(before[-1]), "archive must be a regular file")
        require(digest(stream) == expected_sha, "archive SHA256 mismatch")
        stream.seek(0)
        yield stream
        require(stamp(fd) == before, "archive changed during use")


@contextlib.contextmanager
def base_archive(path, expected_sha):
    with pinned(path, expected_sha) as stream, tarfile.open(fileobj=stream, mode="r:gz") as tar:
        members = tar.getmembers()
        require(len(members) <= MAX_FILES + 1, "too many base members")
        names = [m.name for m in members]
        require(len(names) == len(set(names)) and "MANIFEST.json" in names, "duplicate/missing base manifest")
        m = tar.getmember("MANIFEST.json")
        require(m.isfile() and m.size <= MAX_MANIFEST, "invalid base manifest")
        rows = entries(parse_manifest(tar.extractfile(m).read())["entries"])
        require(set(names) == {"MANIFEST.json"} | {"artifacts/" + n for n in rows}, "unexpected base members")
        for name, row in rows.items():
            member = tar.getmember("artifacts/" + name)
            require(member.isfile() and not member.issparse() and member.size == row["bytes"]
                    and member.mode == row["mode"], "base metadata mismatch")
            with tar.extractfile(member) as data:
                require(digest(data) == row["sha256"], "base artifact SHA256 mismatch")
        yield tar, rows


@contextlib.contextmanager
def source_file(root_fd, name):
    fds = [os.dup(root_fd)]
    try:
        parts = PurePosixPath(safe_name(name)).parts
        for part in parts[:-1]:
            fds.append(os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fds[-1]))
        fd = os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fds[-1])
        with os.fdopen(fd, "rb") as stream:
            before = stamp(fd)
            require(stat.S_ISREG(before[-1]) and stat.S_IMODE(before[-1]) in MODES, "unsupported source file")
            yield stream
            require(stamp(fd) == before, "source changed during read")
    finally:
        for fd in reversed(fds):
            os.close(fd)


class BudgetWriter:
    def __init__(self, stream, directory, reserve, maximum):
        self.stream, self.directory = stream, directory
        self.reserve, self.maximum = reserve, maximum

    def write(self, data):
        require(self.stream.tell() + len(data) <= self.maximum, "checkpoint output budget exceeded")
        require(free_bytes(self.directory) >= self.reserve + len(data) + 16384, "filesystem reserve reached")
        return self.stream.write(data)

    def __getattr__(self, key):
        return getattr(self.stream, key)


def create(source, base, base_sha, output, reserve, maximum, names=None):
    source, output = Path(source), Path(output)
    require(not os.path.lexists(output), "output already exists")
    require(reserve >= 0 and maximum > 0, "invalid budget")
    rows = []
    if names is not None:
        require(isinstance(names, list) and 0 < len(names) <= MAX_FILES, "invalid selected file count")
        names = [safe_name(name) for name in names]
        require(len(names) == len(set(names)), "duplicate selected file")
    root_fd = os.open(source, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        with tempfile.TemporaryDirectory(prefix=".artifact-checkpoint-", dir=output.parent) as temporary:
            staged = Path(temporary) / "delta.zip"
            with base_archive(base, base_sha) as (_, old):
                selected = names
                if selected is None:
                    selected = []
                    for directory, dirs, files in os.walk(source, followlinks=False):
                        require(all(not (Path(directory) / d).is_symlink() for d in dirs), "symlink directory in source")
                        selected.extend((Path(directory) / filename).relative_to(source).as_posix() for filename in files)
                        require(len(selected) <= MAX_FILES, "too many source files")
                for name in selected:
                    with source_file(root_fd, name) as data:
                        s = os.fstat(data.fileno())
                        row = {"path": name, "bytes": s.st_size, "mode": stat.S_IMODE(s.st_mode), "sha256": digest(data)}
                    previous = old.get(name)
                    row["source"] = "base" if previous and all(row[k] == previous[k] for k in ("bytes", "sha256")) else "delta"
                    rows.append(row)
                rows.sort(key=lambda row: row["path"])
                entries(rows)
                manifest = {"version": 1, "base_archive_sha256": base_sha, "entries": rows}
                encoded = (json.dumps(manifest, sort_keys=True, indent=2) + "\n").encode()
                require(len(encoded) <= MAX_MANIFEST, "manifest too large")
                with staged.open("w+b") as stream:
                    budget = BudgetWriter(stream, output.parent, reserve, maximum)
                    with zipfile.ZipFile(budget, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
                        archive.writestr("MANIFEST.json", encoded)
                        for row in rows:
                            if row["source"] == "base":
                                continue
                            with source_file(root_fd, row["path"]) as data, archive.open("artifacts/" + row["path"], "w") as dest:
                                h = hashlib.sha256()
                                size = 0
                                for block in iter(lambda: data.read(BLOCK), b""):
                                    dest.write(block)
                                    h.update(block)
                                    size += len(block)
                                require(size == row["bytes"] and h.hexdigest() == row["sha256"]
                                        and stat.S_IMODE(os.fstat(data.fileno()).st_mode) == row["mode"], "source changed since inventory")
                    stream.flush()
                    os.fsync(stream.fileno())
            # Publish only after the pinned base passed its final stability check.
            os.link(staged, output)
    finally:
        os.close(root_fd)
    with output.open("rb") as data:
        return {"sha256": digest(data), "bytes": output.stat().st_size,
                "files": len(rows), "reused": sum(r["source"] == "base" for r in rows), "base_required": base_sha}


def restore(base, base_sha, delta, delta_sha, output, reserve):
    output = Path(output)
    require(not os.path.lexists(output), "output already exists")
    require(reserve >= 0, "invalid reserve")
    with base_archive(base, base_sha) as (tar, old), pinned(delta, delta_sha) as stream, zipfile.ZipFile(stream) as archive:
        infos = archive.infolist()
        names = [i.filename for i in infos]
        require(len(names) <= MAX_FILES + 1 and len(names) == len(set(names)) and "MANIFEST.json" in names,
                "duplicate/missing delta manifest")
        require(all(not i.is_dir() and stat.S_IFMT(i.external_attr >> 16) in (0, stat.S_IFREG)
                    and i.compress_type in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)
                    and not i.flag_bits & 1 for i in infos), "unsupported delta member type")
        require(archive.getinfo("MANIFEST.json").file_size <= MAX_MANIFEST, "manifest too large")
        manifest = parse_manifest(archive.read("MANIFEST.json"))
        require(type(manifest["version"]) is int and manifest["version"] == 1
                and manifest["base_archive_sha256"] == base_sha, "unsupported version or wrong base")
        rows = entries(manifest["entries"])
        expected = {"MANIFEST.json"}
        for name, row in rows.items():
            require(row.get("source") in ("base", "delta"), "invalid artifact source")
            if row["source"] == "base":
                require(name in old and all(row[k] == old[name][k] for k in ("bytes", "sha256")), "invalid base reference")
            else:
                expected.add("artifacts/" + name)
                info = archive.getinfo("artifacts/" + name)
                require(not info.is_dir() and info.file_size == row["bytes"] and not info.flag_bits & 1,
                        "invalid delta entry")
        require(set(names) == expected, "unexpected delta members")
        require(free_bytes(output.parent) >= reserve + sum(r["bytes"] for r in rows.values()) + 1024 * 1024,
                "insufficient restoration budget")
        # Exclusive creation; failure leaves a clearly incomplete fresh directory.
        # Existing destinations and all base/delta archives are never modified.
        output.mkdir(mode=0o700)
        for name, row in rows.items():
            path = output / name
            path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            origin = tar.extractfile("artifacts/" + name) if row["source"] == "base" else archive.open("artifacts/" + name)
            fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, row["mode"])
            with origin, os.fdopen(fd, "wb") as dest:
                require(stat.S_IMODE(os.fstat(fd).st_mode) == row["mode"], "umask would change restored mode")
                h = hashlib.sha256()
                size = 0
                for block in iter(lambda: origin.read(BLOCK), b""):
                    require(size + len(block) <= row["bytes"], "oversized artifact")
                    require(free_bytes(output) >= reserve + len(block) + 16384, "filesystem reserve reached")
                    dest.write(block)
                    h.update(block)
                    size += len(block)
                require(size == row["bytes"] and h.hexdigest() == row["sha256"], "restored artifact SHA256 mismatch")
                dest.flush()
                os.fsync(fd)
        return {"files": len(rows), "bytes": sum(r["bytes"] for r in rows.values()), "verified": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for command in ("create", "restore"):
        p = commands.add_parser(command)
        p.add_argument("--base", type=Path, required=True)
        p.add_argument("--base-sha256", required=True)
        p.add_argument("--output", type=Path, required=True)
        p.add_argument("--reserve-bytes", type=int, default=256 * BLOCK)
        if command == "create":
            p.add_argument("--source", type=Path, required=True)
            p.add_argument("--files-from", type=Path, help="JSON array of exact relative files; avoids an intermediate copy")
            p.add_argument("--max-output-bytes", type=int, default=64 * BLOCK)
        else:
            p.add_argument("--delta", type=Path, required=True)
            p.add_argument("--delta-sha256", required=True)
    args = parser.parse_args()
    try:
        if args.command == "create":
            names = None
            if args.files_from is not None:
                with args.files_from.open("rb") as selected:
                    names = parse_manifest(selected.read(MAX_MANIFEST + 1))
            result = create(args.source, args.base, args.base_sha256, args.output, args.reserve_bytes, args.max_output_bytes, names)
        else:
            result = restore(args.base, args.base_sha256, args.delta, args.delta_sha256, args.output, args.reserve_bytes)
        print(json.dumps(result, sort_keys=True))
    except (ValueError, KeyError, OSError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(1, f"checkpoint failed: {error}\n")


if __name__ == "__main__":
    main()
