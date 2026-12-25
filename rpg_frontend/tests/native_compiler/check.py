#!/usr/bin/env python3
"""Exercise the real driver/Rustc/C linker, using only a new caller-owned directory."""
import argparse
import json
from pathlib import Path
import shlex
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["compiler", "runtime-rlib", "dependency-dir", "rustc", "out-dir"]:
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--cc", default="cc")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3]
    output = Path(args.out_dir).absolute()
    output.mkdir()  # Refuse existing directories, including prior check results.
    checks = []

    def run(name, argv, expected=0):
        result = subprocess.run(argv, stdin=subprocess.DEVNULL, capture_output=True)
        (output / (name + ".stdout")).write_bytes(result.stdout)
        (output / (name + ".stderr")).write_bytes(result.stderr)
        checks.append({"check": name, "argv": list(map(str, argv)),
                       "exit": result.returncode, "expected": expected})
        (output / "checks.json").write_text(json.dumps(checks, indent=2) + "\n")
        assert result.returncode == expected, (name, result.stderr.decode(errors="replace"))
        return result

    def command(destination, source=None, prefix="invoice", profile="free"):
        return [args.compiler, "--profile", profile, "--prefix", prefix,
                "--source", str(source or root / "rpg_frontend/examples/compiler_invoice.rpgle"),
                "--runtime-rlib", args.runtime_rlib, "--dependency-dir", args.dependency_dir,
                "--out-dir", str(destination), "--rustc", args.rustc]

    run("help", [args.compiler, "--help"])
    for name, argv in [
        ("missing", [args.compiler]),
        ("unknown", [args.compiler, "--unexpected", "x"]),
        ("duplicate", command(output / "duplicate") + ["--prefix", "again"]),
        ("profile", command(output / "profile", profile="guess")),
        ("prefix", command(output / "prefix", prefix="../escape")),
    ]:
        run(name, argv, 2)
        assert not (output / name).exists()
    for name, content in [
        ("parse", b"**free\ndcl-s A int(5);\nA=;\n"),
        ("oversize", b" " * 65537),
        ("utf8", b"\xff"),
        ("sql", b"**free\nexec sql commit;\n"),
        ("file-io", b"**free\ndcl-f Orders keyed usage(*input);\n"),
    ]:
        source = output / (name + ".rpgle")
        source.write_bytes(content)
        run(name, command(output / name, source=source), 2)
        assert not (output / name).exists()
    for name, key, value in [
        ("missing-runtime", "--runtime-rlib", str(output / "absent.rlib")),
        ("directory-runtime", "--runtime-rlib", str(output)),
        ("missing-dependencies", "--dependency-dir", str(output / "absent-deps")),
    ]:
        argv = command(output / name)
        argv[argv.index(key) + 1] = value
        run(name, argv, 2)
        assert not (output / name).exists()
    existing = output / "existing"
    existing.mkdir()
    (existing / "sentinel").write_bytes(b"caller-owned unchanged\n")
    run("existing", command(existing), 2)
    assert list(existing.iterdir()) == [existing / "sentinel"]
    assert (existing / "sentinel").read_bytes() == b"caller-owned unchanged\n"

    # Real Rustc failure, not a successful fake compiler: preserve diagnostics.
    broken = output / "broken.rlib"
    broken.write_bytes(b"not a Rust library\n")
    argv = command(output / "compiler-failure")
    argv[argv.index("--runtime-rlib") + 1] = str(broken)
    failed = run("compiler-failure", argv, 2)
    assert not failed.stdout and not (output / "compiler-failure/BUILD_OK").exists()
    assert (output / "compiler-failure/rustc.stderr").stat().st_size > 0
    assert (output / "compiler-failure/invoice.rs").is_file()

    # Arbitrary source paths containing spaces, outside Cargo fixtures.
    for name, prefix, profile, source, caller in [
        ("free build", "invoice", "free", root / "rpg_frontend/examples/compiler_invoice.rpgle", "invoice.c"),
        ("column build", "column", "column", root / "rpg_frontend/native_example/fixtures/column_control.rpgle", "column.c"),
    ]:
        copied = output / (name + ".rpgle")
        copied.write_bytes(source.read_bytes())
        destination = output / name
        run(prefix + "-compile", command(destination, copied, prefix, profile))
        assert (destination / "BUILD_OK").read_text().startswith("L400RPGSTATIC1\nPROFILE " + profile + "\n")
        assert (destination / ("lib" + prefix + ".a")).stat().st_size > 0
        assert (destination / "l400_rpg_v1.h").read_bytes() == (root / "rpg_frontend/include/l400_rpg_v1.h").read_bytes()
        generated = (destination / (prefix + ".rs")).read_text()
        assert "Program::compile(" not in generated and "Program::precompile(" not in generated
        lines = (destination / "rustc.stderr").read_text().splitlines()
        flags = [line.split("native-static-libs:", 1)[1] for line in lines if "native-static-libs:" in line]
        assert len(flags) == 1, lines
        native_libs = shlex.split(flags[0])  # Argv only: never passed to a shell.
        executable = destination / "caller"
        run(prefix + "-link", [args.cc, "-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic",
                              "-I", str(destination), str(Path(__file__).parent / caller),
                              str(destination / ("lib" + prefix + ".a")), *native_libs, "-o", str(executable)])
        result = run(prefix + "-caller", [str(executable)])
        assert b"PASS" in result.stdout
    print(f"PASS: {len(checks)} driver/compiler/link/caller checks; real host Rustc and C, no installation")


if __name__ == "__main__":
    main()
