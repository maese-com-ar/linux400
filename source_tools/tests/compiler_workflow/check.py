#!/usr/bin/env python3
"""Real local edit/diagnose/correct/build/C-call loop, without installed runtime."""
import argparse
import hashlib
import json
from pathlib import Path
import shlex
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ["compiler", "preview", "runtime-rlib", "dependency-dir", "rustc", "out-dir"]:
        parser.add_argument("--" + option, required=True)
    parser.add_argument("--cc", default="cc")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3]
    output = Path(args.out_dir).absolute()
    output.mkdir()  # Caller chooses a new directory; nothing is overwritten.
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

    def compile_command(source, destination):
        return [args.compiler, "--profile", "free", "--prefix", "invoice",
                "--source", str(source), "--runtime-rlib", args.runtime_rlib,
                "--dependency-dir", args.dependency_dir, "--rustc", args.rustc,
                "--out-dir", str(destination)]

    correct = (root / "rpg_frontend/examples/compiler_invoice.rpgle").read_bytes()
    assert correct.count(b"Total=Amount(Price:Qty);") == 1
    broken = correct.replace(b"Total=Amount(Price:Qty);", b"Total=;")
    source = output / "bad source.rpgle"
    source.write_bytes(broken)
    failure = run("source-error", compile_command(source, output / "bad-build"), 2)
    assert not failure.stdout and not (output / "bad-build").exists()
    preview = run("locate-error", [args.preview, str(source), str(output / "source-error.stderr"), "free"])
    location = [line.split(b"\t") for line in preview.stdout.splitlines() if line.startswith(b"LOCATE\t")]
    assert len(location) == 1
    _, line, column, offset = location[0]
    line, column, offset = int(line), int(column), int(offset)
    assert broken[offset:offset + 1] == b";"
    assert sum(len(s) + 1 for s in broken.split(b"\n")[:line - 1]) + column - 1 == offset
    edited = broken[:offset] + b"Amount(Price:Qty)" + broken[offset:]
    assert edited == correct
    fixed = output / "corrected source.rpgle"
    fixed.write_bytes(edited)
    built = output / "good-build"
    run("corrected-build", compile_command(fixed, built))
    assert (built / "BUILD_OK").is_file()
    flags = [line.split("native-static-libs:", 1)[1] for line in (built / "rustc.stderr").read_text().splitlines() if "native-static-libs:" in line]
    assert len(flags) == 1
    executable = built / "caller"
    run("C-link", [args.cc, "-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic",
                   "-I", str(built), str(root / "rpg_frontend/tests/native_compiler/invoice.c"),
                   str(built / "libinvoice.a"), *shlex.split(flags[0]), "-o", str(executable)])
    invoked = run("C-call", [str(executable)])
    assert b"18014398509481984.06" in invoked.stdout and b"PASS" in invoked.stdout
    artifacts = [built / name for name in ["libinvoice.a", "invoice.h", "invoice.rs", "BUILD_OK", "caller"]]

    def digests():
        result = {}
        for path in artifacts:
            with path.open("rb") as file:
                result[path.name] = hashlib.file_digest(file, "sha256").hexdigest()
        return result

    before = digests()
    failed_rebuild = run("failed-rebuild", compile_command(source, built), 2)
    assert not failed_rebuild.stdout and failed_rebuild.stderr == failure.stderr
    assert digests() == before
    assert run("C-call-after-error", [str(executable)]).stdout == invoked.stdout
    # Captured stderr alone is no grant of a valid source location.
    rejected = run("changed-source-preview", [args.preview, str(fixed), str(output / "source-error.stderr"), "free"], 1)
    assert not rejected.stdout
    summary = {"steps": len(checks), "diagnostic": {"line": line, "column": column, "byte_offset": offset},
               "golden": "18014398509481984.06", "artifacts": before,
               "stale_buffer_rejected_in_real_widget": True, "prior_artifact_unchanged_and_callable_after_error": True,
               "scope": "local source/compiler/F21 component/C caller; no catalog, installed PDM/SEU/CALL or runtime"}
    (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(f"PASS: real error -> F21 location {line}:{column} -> edit -> native build -> C; failed rebuild preserves callable artifact; {len(checks)} steps")


if __name__ == "__main__":
    main()
