#!/usr/bin/env python3
"""Build/verify/stage an offline native RPG toolchain; never activate or run its ELFs."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import struct
import subprocess
import tarfile
import tempfile

SCHEMA = "L400_RPG_PACKAGE_V1"
MAX_FILE = 512 * 1024**2
MAX_TOTAL = 2 * 1024**3
MACHINES = {"x86_64": 62, "aarch64": 183}
PROFILES = ("free", "column")


def canonical(value):
    return (json.dumps(value, sort_keys=True, indent=2) + "\n").encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def read_regular(path, maximum=MAX_FILE):
    """Bounded stable regular-file snapshot, without following a final symlink."""
    path = Path(path)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as stream:
        before = os.fstat(stream.fileno())
        if not stat.S_ISREG(before.st_mode) or before.st_mode & 0o6000 or before.st_size > maximum:
            raise ValueError(f"Not a bounded ordinary non-setid file: {path}")
        data = stream.read(maximum + 1)
        after = os.fstat(stream.fileno())
    identity = lambda s: (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns, s.st_mode)
    if identity(before) != identity(after) or len(data) != before.st_size:
        raise ValueError(f"File changed while reading: {path}")
    return data


def relative(value):
    path = PurePosixPath(value)
    if (not isinstance(value, str) or not value or path.is_absolute()
            or any(p in (".", "..") for p in value.split("/"))
            or str(path) != value or not re.fullmatch(r"[A-Za-z0-9_./+-]+", value)):
        raise ValueError("Invalid package-relative path")
    return value


def new_file(path, data, mode=0o644):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as stream:
        stream.write(data)
    # Only this newly created build artifact gets its declared archive mode.
    path.chmod(mode)


def run(argv, cwd, report):
    environment = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(cwd), "TMPDIR": str(cwd)}
    result = subprocess.run(list(map(str, argv)), cwd=cwd, env=environment, stdin=subprocess.DEVNULL,
                            capture_output=True, timeout=120)
    report.append({"argv": list(map(str, argv)), "exit": result.returncode,
                   "stdout": result.stdout.decode(errors="replace")[-16384:],
                   "stderr": result.stderr.decode(errors="replace")[-16384:]})
    if result.returncode:
        raise ValueError(f"Toolchain command failed: {argv[0]} ({result.returncode}): {report[-1]['stderr']}")
    return result.stdout


def rustc_identity(rustc, directory, report):
    rustc = Path(rustc).absolute()
    data = read_regular(rustc)
    verbose = run([rustc, "--version", "--verbose"], directory, report).decode()
    fields = dict(line.split(": ", 1) for line in verbose.splitlines() if ": " in line)
    host = fields.get("host", "")
    if host.split("-", 1)[0] not in MACHINES or not fields.get("release"):
        raise ValueError("Unsupported native Rustc host")
    return {"sha256": digest(data), "verbose": verbose, "host": host}


def elf(data, target):
    machine = MACHINES.get(target.split("-", 1)[0])
    if (len(data) < 64 or data[:7] != b"\x7fELF\x02\x01\x01"
            or struct.unpack_from("<H", data, 16)[0] not in (2, 3)
            or struct.unpack_from("<H", data, 18)[0] != machine):
        raise ValueError("Not a native final ELF for the declared host")


def scan(root):
    paths = []
    for path in sorted(Path(root).rglob("*")):
        mode = path.lstat().st_mode
        if stat.S_ISDIR(mode):
            continue
        if not stat.S_ISREG(mode):
            raise ValueError(f"Package contains a non-regular entry: {path}")
        paths.append(relative(path.relative_to(root).as_posix()))
    return paths


def verify(root, target=None):
    root = Path(root)
    if root.is_symlink() or not root.is_dir():
        raise ValueError("Package must be an ordinary directory")
    raw = read_regular(root / "manifest.json", 1024**2)
    manifest = json.loads(raw)
    if (set(manifest) != {"schema", "source_commit", "rustc", "compatibility", "files"}
            or manifest["schema"] != SCHEMA or canonical(manifest) != raw
            or not re.fullmatch(r"[0-9a-f]{40}", manifest["source_commit"])):
        raise ValueError("Invalid/canonical package manifest required")
    compiler = manifest["rustc"]
    if (set(compiler) != {"sha256", "verbose", "host"} or not re.fullmatch(r"[0-9a-f]{64}", compiler["sha256"])
            or compiler["host"].split("-", 1)[0] not in MACHINES
            or f"host: {compiler['host']}\n" not in compiler["verbose"]):
        raise ValueError("Invalid Rustc requirement")
    if target is not None and compiler["host"] != target:
        raise ValueError(f"Package native target {compiler['host']} differs from required {target}")
    if manifest["compatibility"] != {"method": "actual-capture-and-native-link", "profiles": list(PROFILES), "ELFs_executed": False}:
        raise ValueError("Missing native link qualification record")
    files = manifest["files"]
    required = {"bin/rpg400c", "lib/libl400_rpg_frontend.rlib", "lib/libl400.rlib"}
    required.update(f"probes/{p}.{ext}" for p in PROFILES for ext in ["rpgle", "bindings"])
    if not required <= set(files) or not any(p.startswith("deps/") for p in files):
        raise ValueError("Incomplete package")
    if set(scan(root)) != set(files) | {"manifest.json"}:
        raise ValueError("Missing or extra package files")
    total = 0
    for name, entry in files.items():
        relative(name)
        if set(entry) != {"sha256", "bytes", "mode"} or type(entry["bytes"]) is not int or entry["bytes"] < 0:
            raise ValueError("Invalid package file metadata")
        data = read_regular(root / name)
        mode = 0o755 if name == "bin/rpg400c" or name.endswith(".so") else 0o644
        if (entry != {"sha256": digest(data), "bytes": len(data), "mode": mode}
                or stat.S_IMODE((root / name).stat().st_mode) != mode):
            raise ValueError(f"Package hash/size/mode mismatch: {name}")
        total += len(data)
        if total > MAX_TOTAL:
            raise ValueError("Package exceeds2GiB")
    elf(read_regular(root / "bin/rpg400c"), compiler["host"])
    return manifest


def check_link(root, rustc, report, manifest=None, inspect=None):
    """Compile to disposable ELF files and inspect headers; never invoke them."""
    root = Path(root).absolute()
    manifest = verify(root) if manifest is None else manifest
    with tempfile.TemporaryDirectory(prefix="l400-rpg-package-link-") as temporary:
        work = Path(temporary)
        identity = rustc_identity(rustc, work, report)
        if identity != manifest["rustc"]:
            raise ValueError("External Rustc identity differs from package requirement")
        programs = []
        for profile in PROFILES:
            program = work / profile
            try:
                run([root / "bin/rpg400c", "--input", root / f"probes/{profile}.rpgle", "--output", program,
                     "--bindings", root / f"probes/{profile}.bindings",
                     "--frontend-rlib", root / "lib/libl400_rpg_frontend.rlib", "--frontend-dependencies", root / "deps",
                     "--frontend-sha256", manifest["files"]["lib/libl400_rpg_frontend.rlib"]["sha256"],
                     "--runtime-rlib", root / "lib/libl400.rlib", "--runtime-dependencies", root / "deps",
                     "--runtime-sha256", manifest["files"]["lib/libl400.rlib"]["sha256"], "--rustc", rustc], work, report)
            except ValueError:
                details = {}
                for path in work.glob(".rpg400c-*/rustc.stderr"):
                    details[path.name] = read_regular(path, 128 * 1024).decode(errors="replace")[-65536:]
                report[-1]["compiler_diagnostics"] = details
                raise
            data = read_regular(program, 128 * 1024**2)
            elf(data, identity["host"])
            evidence = {"profile": profile, "bytes": len(data), "sha256": digest(data), "executed": False}
            if inspect is not None:
                evidence["abi"] = inspect(program, identity["host"])
            programs.append(evidence)
        return programs


def build(args, report, inspect=None):
    root = Path(args.destination).absolute()
    if root.exists() or root.is_symlink():
        raise ValueError("Package destination already exists")
    expected = json.loads(read_regular(args.expected, 65536))
    if set(expected) != {"producer", "frontend", "runtime", "rustc"} or not all(re.fullmatch(r"[0-9a-f]{64}", h) for h in expected.values()):
        raise ValueError("Four explicit artifact SHA256 pins required")
    primary = {"bin/rpg400c": (args.producer, "producer"), "lib/libl400_rpg_frontend.rlib": (args.frontend_rlib, "frontend"),
               "lib/libl400.rlib": (args.runtime_rlib, "runtime")}
    # Check all pins before creating any package output or invoking the compiler.
    snapshots = {}
    for name, (path, pin) in primary.items():
        data = read_regular(path)
        if not data or digest(data) != expected[pin]:
            raise ValueError(f"Input SHA256 differs: {pin}")
        snapshots[name] = data
    if digest(read_regular(args.rustc)) != expected["rustc"]:
        raise ValueError("Input SHA256 differs: rustc")
    if not re.fullmatch(r"[0-9a-f]{40}", args.source_commit):
        raise ValueError("Explicit source commit required")
    root.mkdir()
    identity = rustc_identity(args.rustc, root, report)
    if identity["host"] != args.target:
        raise ValueError("Producer supports native Rustc host only; cross target is not implemented")
    elf(snapshots["bin/rpg400c"], args.target)
    for name, data in snapshots.items():
        new_file(root / name, data, 0o755 if name.startswith("bin/") else 0o644)
    primary_hashes = {digest(data) for data in snapshots.values()}
    dependencies = {}
    total = sum(len(data) for data in snapshots.values())
    for directory in [args.frontend_dependencies, args.runtime_dependencies]:
        for path in sorted(Path(directory).iterdir()):
            if path.suffix not in (".rlib", ".so"):
                continue
            relative(path.name)
            data = read_regular(path)
            h = digest(data)
            # Rustc also resolves the runtime's transitive reference to the
            # frontend in -L dependency. Keep its exact hashed artifact there
            # even though the explicit --extern path has the same bytes.
            if h in primary_hashes and not (h == expected["frontend"] and
                    re.fullmatch(r"libl400_rpg_frontend-[a-f0-9]{16}\.rlib", path.name)):
                continue
            name = "deps/" + path.name
            if name in dependencies:
                if dependencies[name] != h:
                    raise ValueError("Dependency basename collision with different bytes")
                continue
            total += len(data)
            if total > MAX_TOTAL:
                raise ValueError("Package exceeds2GiB")
            dependencies[name] = h
            new_file(root / name, data, 0o755 if name.endswith(".so") else 0o644)
    for profile in PROFILES:
        new_file(root / f"probes/{profile}.rpgle", read_regular(getattr(args, profile + "_source"), 65536))
        data = run([root / "bin/rpg400c", "--mode", "capture", "--input", root / f"probes/{profile}.rpgle",
                    "--profile", profile, "--prefix", "rpgpack", "--parameters", "-", "--results", "-"], root, report)
        new_file(root / f"probes/{profile}.bindings", data)
    files = {name: {"sha256": digest(data := read_regular(root / name)), "bytes": len(data),
                    "mode": stat.S_IMODE((root / name).stat().st_mode)} for name in scan(root)}
    manifest = {"schema": SCHEMA, "source_commit": args.source_commit, "rustc": identity, "files": files,
                "compatibility": {"method": "actual-capture-and-native-link", "profiles": list(PROFILES), "ELFs_executed": False}}
    programs = check_link(root, args.rustc, report, manifest, inspect)
    # A failed link leaves unqualified staging, never a passing manifest.
    new_file(root / "manifest.json", canonical(manifest))
    verify(root, args.target)
    return {"manifest_sha256": digest(canonical(manifest)), "files": len(files), "programs": programs}


def candidate(root, prefix, rustc):
    manifest = verify(root)
    for path in [prefix, rustc]:
        if not Path(path).is_absolute() or ".." in Path(path).parts:
            raise ValueError("Explicit absolute final package prefix and Rustc path required")
    prefix = Path(prefix)
    return {"rpg": {"compiler": str(prefix / "bin/rpg400c"), "rustc": str(rustc),
                    "frontend_rlib": str(prefix / "lib/libl400_rpg_frontend.rlib"), "frontend_dependencies": str(prefix / "deps"),
                    "frontend_sha256": manifest["files"]["lib/libl400_rpg_frontend.rlib"]["sha256"],
                    "runtime_rlib": str(prefix / "lib/libl400.rlib"), "runtime_dependencies": str(prefix / "deps"),
                    "runtime_sha256": manifest["files"]["lib/libl400.rlib"]["sha256"]}}


def stage(root, destination, target):
    manifest = verify(root, target)
    destination = Path(destination)
    if destination.resolve().is_relative_to(Path(root).resolve()):
        raise ValueError("Stage destination must be outside the package")
    destination.mkdir()  # No merge, overwrite or activation of an existing tree.
    for name in sorted([*manifest["files"], "manifest.json"]):
        data = read_regular(Path(root) / name)
        if (name == "manifest.json" and data != canonical(manifest)) or (name != "manifest.json" and digest(data) != manifest["files"][name]["sha256"]):
            raise ValueError("Package changed during staging")
        new_file(destination / name, data, 0o644 if name == "manifest.json" else manifest["files"][name]["mode"])
    if verify(destination, target) != manifest:
        raise ValueError("Staged package differs")
    return {"staged_files": len(manifest["files"]), "configuration_activated": False}


def archive(root, stream):
    manifest = verify(root)
    with tarfile.open(fileobj=stream, mode="w|") as tar:
        for name in sorted([*manifest["files"], "manifest.json"]):
            path = Path(root) / name
            data = read_regular(path)
            if (name == "manifest.json" and data != canonical(manifest)) or (name != "manifest.json" and digest(data) != manifest["files"][name]["sha256"]):
                raise ValueError("Package changed during archive")
            import io
            info = tarfile.TarInfo(name)
            info.size = len(data)
            info.mode = 0o644 if name == "manifest.json" else manifest["files"][name]["mode"]
            info.mtime = info.uid = info.gid = 0
            tar.addfile(info, io.BytesIO(data))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path)
    sub = parser.add_subparsers(dest="action", required=True)
    create = sub.add_parser("build")
    for option in ["producer", "frontend-rlib", "frontend-dependencies", "runtime-rlib", "runtime-dependencies", "rustc",
                   "expected", "source-commit", "target", "free-source", "column-source", "destination"]:
        create.add_argument("--" + option, required=True)
    for action in ["verify", "stage", "candidate", "archive"]:
        child = sub.add_parser(action)
        child.add_argument("--package", type=Path, required=True)
        if action in ("verify", "stage"):
            child.add_argument("--target", required=action == "stage")
        if action == "verify":
            child.add_argument("--check-link", action="store_true")
            child.add_argument("--rustc")
        if action in ("candidate", "archive"):
            child.add_argument("--output", type=Path, required=True)
        if action == "candidate":
            child.add_argument("--prefix", required=True)
            child.add_argument("--rustc-path", required=True)
        if action == "stage":
            child.add_argument("--destination", type=Path, required=True)
    args = parser.parse_args()
    if args.report:
        if args.report.exists() or args.report.is_symlink():
            parser.error("Report must be a new file; previous evidence is preserved")
        for name in ("package", "destination"):
            root = getattr(args, name, None)
            if root is not None and args.report.resolve().is_relative_to(Path(root).resolve()):
                parser.error("Report must be outside package/stage directories")
    report = {"action": args.action, "result": "FAIL", "commands": [], "ELFs_executed": False,
              "installed_worker_publication_CALL_F09": False, "configuration_or_catalog_activated": False}
    try:
        if args.action == "build":
            report.update(build(args, report["commands"]))
        elif args.action == "verify":
            manifest = verify(args.package, args.target)
            if args.check_link:
                if not args.rustc:
                    raise ValueError("--check-link requires explicit --rustc")
                report["programs"] = check_link(args.package, args.rustc, report["commands"])
            report["manifest_sha256"] = digest(canonical(manifest))
        elif args.action == "candidate":
            if args.output.resolve().is_relative_to(args.package.resolve()):
                raise ValueError("Candidate must be outside the immutable package")
            new_file(args.output, canonical(candidate(args.package, args.prefix, args.rustc_path)))
        elif args.action == "stage":
            report.update(stage(args.package, args.destination, args.target))
        else:
            if args.output.resolve().is_relative_to(args.package.resolve()):
                raise ValueError("Archive must be outside the immutable package")
            with args.output.open("xb") as stream:
                archive(args.package, stream)
            with args.output.open("rb") as stream:
                report["archive_sha256"] = hashlib.file_digest(stream, "sha256").hexdigest()
        report["result"] = "PASS"
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        report["error"] = str(error)
    if args.report:
        new_file(args.report, canonical(report))
    print(json.dumps(report, indent=2))
    return 0 if report["result"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
