#!/usr/bin/env python3
"""Check installed native C/COBOL tools; no service, ISO or kernel acceptance."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


C_SOURCE = r'''
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "l400_runtime.h"
#include "l400_service_v1.h"
int l400_toolchain_probe(void) {
    unsigned char value[8] = "KEEPKEEP";
    uint32_t length = 99;
    if (l400_runtime_configured()) return 10;
    uint32_t status = l400_result_field(0, 0, 0, value, sizeof value, &length);
    return status == 2 && length == 0 && !memcmp(value, "KEEPKEEP", 8) ? 0 : 11;
}
#ifndef L400_PROBE_OBJECT
int main(void) {
    int status = l400_toolchain_probe();
    if (!status) puts("L400_C_ABI_OK");
    return status;
}
#endif
'''

COBOL_SOURCE = '''identification division.
program-id. l400-toolchain-check.
environment division.
input-output section.
file-control.
    select probe-file assign to "probe-index"
        organization is indexed access mode is dynamic
        record key is probe-key file status is probe-status.
data division.
file section.
fd probe-file.
01 probe-record.
   02 probe-key pic x(4).
   02 probe-amount pic 9(16)v99 comp-3.
working-storage section.
copy "l400-runtime.cpy".
01 probe-status pic xx.
01 exact-total pic 9(16)v99 comp-3.
procedure division.
    call static "l400_toolchain_probe" returning L400-CPF
    if L400-CPF not = 0 move 12 to return-code goback end-if
    move "KEEPKEEP" to L400-RESULT
    move 99 to L400-RESULT-LENGTH
    call static "l400_result_field" using
        by value size 4 0 by value size 4 0 by value size 4 0
        by reference L400-RESULT by value L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if L400-RESULT-STATUS not = 2 or L400-RESULT-LENGTH not = 0
        or L400-RESULT(1:8) not = "KEEPKEEP"
        move 13 to return-code goback
    end-if
    open output probe-file
    if probe-status not = "00" move 14 to return-code goback end-if
    move "A001" to probe-key
    move 9007199254740992.01 to probe-amount
    write probe-record
    if probe-status not = "00" move 15 to return-code goback end-if
    move "B001" to probe-key
    move 0.02 to probe-amount
    write probe-record
    if probe-status not = "00" move 16 to return-code goback end-if
    close probe-file
    open i-o probe-file
    if probe-status not = "00" move 17 to return-code goback end-if
    move "B001" to probe-key
    read probe-file
    if probe-status not = "00" or probe-amount not = 0.02
        move 18 to return-code goback
    end-if
    move probe-amount to exact-total
    move "A001" to probe-key
    read probe-file
    if probe-status not = "00"
        move 19 to return-code goback
    end-if
    add probe-amount to exact-total
    if exact-total not = 9007199254740992.03
        move 20 to return-code goback
    end-if
    move exact-total to probe-amount
    rewrite probe-record
    if probe-status not = "00" move 21 to return-code goback end-if
    close probe-file
    open input probe-file
    if probe-status not = "00" move 22 to return-code goback end-if
    move "A001" to probe-key
    read probe-file
    if probe-status not = "00" or probe-amount not = 9007199254740992.03
        move 23 to return-code goback
    end-if
    close probe-file
    display "L400_COBOL_INDEXED_DECIMAL_ABI_OK"
    move 0 to return-code
    goback.
'''


def validate(args):
    report = {"scope": "Native installed C/COBOL artifact compilation, ABI and indexed decimal I/O; no authenticated service/ISO/full claim",
              "result": "failed", "uid": os.getuid(), "checks": [], "commands": [], "artifacts": {}}
    binary_dir = args.bin_dir.resolve()
    library_dir = args.library_dir.resolve()
    include_dir = args.include_dir.resolve()
    try:
        required = [library_dir / "libl400.a", include_dir / "l400_runtime.h",
                    include_dir / "l400_service_v1.h", include_dir / "l400-runtime.cpy"]
        tools = {name: binary_dir / name for name in ["c400c", "cob400c", "clc", "l400-pg-backup", "l400-spool-backup", "l400-dtaq-backup", "l400-dtaara-backup", "l400-message-backup"]}
        for name, value in [("cc", args.cc), ("cobc", args.cobc)]:
            resolved = shutil.which(value)
            if not resolved:
                raise RuntimeError(f"Required compiler is unavailable: {value}")
            tools[name] = Path(resolved).resolve()
        for path in required + list(tools.values()):
            if not path.is_file() or (path in tools.values() and not os.access(path, os.X_OK)):
                raise RuntimeError(f"Required installed toolchain artifact is unavailable: {path}")
            report["artifacts"][str(path)] = hashlib.sha256(path.read_bytes()).hexdigest()
        report["checks"].append("installed compilers, wrappers, runtime archive, header and copybook exist")
        environment = os.environ.copy()
        for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
            environment.pop(key, None)
        environment.update({"L400_LIB_PATH": str(library_dir), "L400_TOOLCHAIN_ARTIFACT_ONLY": "1", "COBC": str(tools["cobc"])})
        for key, prefix in [("CPATH", include_dir), ("LD_LIBRARY_PATH", library_dir)]:
            environment[key] = str(prefix) + (os.pathsep + environment[key] if environment.get(key) else "")

        def run(argv, directory, marker=None):
            result = subprocess.run([str(a) for a in argv], cwd=directory, env=environment,
                                    capture_output=True, text=True, timeout=args.timeout)
            report["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode,
                                       "stdout": result.stdout[-16384:], "stderr": result.stderr[-16384:]})
            if result.returncode or (marker and marker not in result.stdout):
                reason = f"exit {result.returncode}" if result.returncode else "missing expected native output"
                raise RuntimeError(f"Toolchain check failed: {argv[0]} ({reason})")
            return result

        with tempfile.TemporaryDirectory(prefix="l400-toolchain-check-") as temporary:
            directory = Path(temporary)
            for name, tool in tools.items():
                run([tool, "--help" if name in ["l400-pg-backup", "l400-spool-backup", "l400-dtaq-backup", "l400-dtaara-backup", "l400-message-backup"] else "--version"], directory)
            report["checks"].append("installed native tools execute")
            c_source = directory / "probe.c"
            c_source.write_text(C_SOURCE)
            c_binary = directory / "probe-c"
            run([tools["c400c"], "--input", c_source, "--output", c_binary], directory)
            run([c_binary], directory, "L400_C_ABI_OK")
            report["checks"].append("c400c compiles and runs C against the installed result ABI without runtime transport")
            c_object = directory / "probe.o"
            run([tools["cc"], "-DL400_PROBE_OBJECT", "-c", c_source, "-o", c_object], directory)
            cobol_source = directory / "probe.cbl"
            cobol_source.write_text(COBOL_SOURCE)
            cobol_binary = directory / "probe-cobol"
            run([tools["cob400c"], "--input", cobol_source, "--output", cobol_binary,
                 "--include", include_dir, "--link", c_object], directory)
            run([cobol_binary], directory, "L400_COBOL_INDEXED_DECIMAL_ABI_OK")
            report["checks"].append("cob400c compiles real COBOL using the installed copybook and calls linked C/runtime ABI")
            report["checks"].append("libcob creates, reopens, reads and rewrites indexed records with exact decimal values above 2^53")
        report["result"] = "passed"
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        report["error"] = str(error)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("/opt/l400/bin"))
    parser.add_argument("--library-dir", type=Path, default=Path("/lib/l400"))
    parser.add_argument("--include-dir", type=Path, default=Path("/usr/include"))
    parser.add_argument("--cc", default="cc")
    parser.add_argument("--cobc", default=os.environ.get("COBC", "cobc"))
    parser.add_argument("--timeout", type=int, choices=range(1, 121), default=30)
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    report = validate(args)
    if args.evidence:
        # A successful older report must never survive a failed recheck.
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        descriptor, temporary = tempfile.mkstemp(prefix=".toolchain-evidence-", dir=args.evidence.parent)
        try:
            with os.fdopen(descriptor, "w") as stream:
                json.dump(report, stream, indent=2)
                stream.write("\n")
            os.replace(temporary, args.evidence)
        finally:
            if os.path.exists(temporary):
                os.unlink(temporary)
    print(json.dumps(report, indent=2))
    return 0 if report["result"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
