#!/usr/bin/env python3
"""Run workspace Rust tests with freshly built host C, COBOL and RPG report inputs."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def artifacts(command, *args, env=None):
    raw = subprocess.check_output(["cargo", command, "--locked", "--message-format=json-render-diagnostics",
                                   *args], cwd=ROOT, env=env)
    return [entry for entry in map(json.loads, raw.splitlines()) if entry["reason"] == "compiler-artifact"]


def build(*args):
    return artifacts("build", *args)


def artifact(entries, name, extension=None):
    found = set()
    for entry in entries:
        if entry["target"]["name"] != name or entry["profile"]["test"]:
            continue
        if extension is None:
            if entry.get("executable"):
                found.add(Path(entry["executable"]))
        else:
            found.update(Path(f) for f in entry["filenames"] if f.endswith(extension))
    if len(found) != 1:
        raise ValueError(f"Expected one {name} artifact, got {found}")
    return found.pop().resolve(strict=True)


def libtest(entries, name):
    paths = {Path(row["executable"]) for row in entries if row["target"]["name"] == name
             and row["profile"]["test"] and row.get("executable")}
    if len(paths) != 1:
        raise ValueError(f"Expected one current libtest for {name}")
    return paths.pop().resolve(strict=True)


def configure_cobol(env):
    prefix = Path(env.get("L400_COBOL_ROOT", "/")).resolve() / "usr"
    multiarch = subprocess.check_output(["cc", "-print-multiarch"], text=True).strip()
    compiler = env.get("L400_COBOL_COMPILER") or env.get("COBC") or prefix / "bin/cobc"
    lib = Path(env.get("L400_COBOL_LIBDIR", prefix / "lib" / multiarch))
    include = Path(env.get("L400_COBOL_INCLUDEDIR", prefix / "include"))
    if not (shutil.which(compiler) and (lib / "libcob.so").is_file() and (include / "libcob.h").is_file()):
        raise ValueError("Native reports require GnuCOBOL and libcob development files. Set L400_COBOL_ROOT.")
    env.update(COBC=str(compiler), L400_COBOL_COMPILER=str(compiler),
               L400_COBOL_LIBDIR=str(lib), L400_COBOL_INCLUDEDIR=str(include))
    if "L400_COBOL_ROOT" in env:
        env.update(COB_CONFIG_DIR=str(prefix / "share/gnucobol/config"),
                   COB_COPY_DIR=str(prefix / "share/gnucobol/copy"),
                   COB_CFLAGS=f'-std=gnu17 -I{include}',
                   COB_LIBS=f'-L{lib} -Wl,-rpath,{lib} -lcob')
    env["LD_LIBRARY_PATH"] = os.pathsep.join(filter(None, [str(lib), env.get("LD_LIBRARY_PATH")]))


def matching_frontend(deps, runtime, rustc):
    # The build script can depend on a different instance of the RPG crate
    # with identical profile and features. Require Rust type identity.
    source = b"""pub fn same(p: l400::embedded_sql::CobolSqlProgram)
        -> l400_rpg_frontend::cobol_sql::CobolSqlProgram { p }"""
    matches = []
    for frontend in deps.glob("libl400_rpg_frontend-*.rlib"):
        test = subprocess.run([rustc, "--edition=2024", "--crate-type=lib", "--emit=metadata",
                               "--extern", f"l400={runtime}", "--extern", f"l400_rpg_frontend={frontend}",
                               "-L", f"dependency={deps}", "-o", deps.parent / "type-check.rmeta", "-"],
                              input=source, capture_output=True)
        if test.returncode == 0:
            matches.append(frontend)
        elif b"E0308" not in test.stderr:
            raise ValueError(test.stderr.decode(errors="replace"))
    if len(matches) != 1:
        raise ValueError(f"Expected one RPG crate matching the runtime, got {matches}")
    return matches[0]


def copy_input(directory, source, *, tool=False):
    # Hardlinks cannot protect an SDK against an in-place overwrite. Cargo
    # also replaces top-level names when a later build selects other features.
    def digest(path):
        with path.open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").digest()

    path = directory / source.name
    before = digest(source)
    with source.open("rb") as original, path.open("xb") as duplicate:
        shutil.copyfileobj(original, duplicate)
    path.chmod(0o500 if tool else 0o400)
    if before != digest(path) or before != digest(source):
        kind = "Compiler" if tool else "Dependency"
        raise ValueError(f"{kind} changed during staging: {source.name}")
    return path


def copy_tool(directory, source):
    return copy_input(directory, source, tool=True)


def expose(directory, sdk):
    deps = directory / "dependencies"
    deps.mkdir()
    # Accept duplicate reports of the same artifact, never a stale namesake.
    origins = {}
    for entry in sdk:
        for name in entry["filenames"]:
            path = Path(name)
            if path.suffix not in (".rlib", ".so"):
                continue
            if path.name not in origins:
                origins[path.name] = path.stat()
                copy_input(deps, path)
            elif not os.path.samestat(origins[path.name], path.stat()):
                raise ValueError(f"Ambiguous Cargo dependency {path.name}")
    return deps


def prepare(directory):
    env = os.environ.copy()
    configure_cobol(env)
    tools = build("--manifest-path", "source_tools/Cargo.toml", "--bin", "rpg400c")
    sdk = build("-p", "l400", "-p", "c400c", "-p", "cob400c", "--lib", "--bin", "c400c", "--bin", "cob400c")
    deps = expose(directory, sdk)
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    rustc = str(Path(sysroot) / "bin/rustc")
    runtime = deps / artifact(sdk, "l400", ".rlib").name
    compilers = directory / "compilers"
    compilers.mkdir()
    archive = copy_input(directory, artifact(sdk, "l400", ".a"))
    env.update(RUSTC=rustc,
               L400_NATIVE_BUILD_DIR=str(directory),
               L400_PRTF_RUNTIME_LIB=str(archive),
               L400_PRTF_C400C=str(copy_tool(compilers, artifact(sdk, "c400c"))),
               L400_PRTF_COB400C=str(copy_tool(compilers, artifact(sdk, "cob400c"))),
               L400_PRTF_RPG400C=str(copy_tool(compilers, artifact(tools, "rpg400c"))),
               L400_PRTF_RPG_RLIB=str(matching_frontend(deps, runtime, rustc)),
               L400_PRTF_RUNTIME_RLIB=str(runtime))
    return env


def main():
    os.chdir(ROOT)
    os.umask(0o077)
    os.environ.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
    with tempfile.TemporaryDirectory(prefix="l400-reports-") as tmp:
        env = prepare(Path(tmp))
        args = ["cargo", "test", "--locked", "--workspace", "--exclude", "l400-ebpf",
                "--lib", "--bins", "--tests", "--no-fail-fast", "--", "--test-threads=1"]
        return subprocess.call([*args, *sys.argv[1:]], env=env)


if __name__ == "__main__":
    sys.exit(main())
