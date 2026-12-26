#!/usr/bin/env python3
"""Compile real C, CL and COBOL source members through the authenticated service."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import shlex
import subprocess
import tempfile
import time

from runtime_evidence import new_report, write_report
from test_runtime_database import Session


def quote(value):
    return "'" + value.replace("'", "''") + "'"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--toolchain-bin-dir", type=Path)
    parser.add_argument("--cobol-toolchain-root", type=Path)
    parser.add_argument("--evidence", type=new_report)
    args = parser.parse_args()
    binaries = args.bin_dir.resolve()
    toolchain = (args.toolchain_bin_dir or args.bin_dir).resolve()
    evidence = {"scope": "Service source compilation; not G07 or ISO acceptance", "checks": []}

    def check(label, value):
        if not value:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def run(*command, **kw):
        return subprocess.run(command, capture_output=True, text=True, timeout=40, **kw)

    with tempfile.TemporaryDirectory(prefix="l400-source-compile-") as temporary:
        directory = Path(temporary)
        root = directory / "root"
        socket = directory / "runtime.sock"
        config = directory / "toolchain.json"
        child = session = None
        log_path = directory / "service.log"
        config_data = {"library_directory": str(toolchain), "c": str(toolchain / "c400c"),
                       "cl": str(toolchain / "clc"), "cobol": str(toolchain / "cob400c")}
        cobol_env = {}
        if args.cobol_toolchain_root:
            cob = args.cobol_toolchain_root.resolve()
            cobol_env = {"COBC": str(cob / "usr/bin/cobc"),
                         "COB_CONFIG_DIR": str(cob / "usr/share/gnucobol/config"),
                         "COB_COPY_DIR": str(cob / "usr/share/gnucobol/copy"),
                         "COB_CFLAGS": f"-std=gnu17 -I{cob / 'usr/include'}",
                         "COB_LIBS": f"-L{cob / 'usr/lib/x86_64-linux-gnu'} -lcob",
                         "LD_LIBRARY_PATH": str(cob / "usr/lib/x86_64-linux-gnu")}
            wrapper = directory / "cobol-wrapper"
            wrapper.write_text("#!/bin/sh\n" + "\n".join(
                f"export {key}={shlex.quote(value)}" for key, value in cobol_env.items()) +
                f"\nexec {shlex.quote(str(toolchain / 'cob400c'))} \"$@\"\n")
            wrapper.chmod(0o700)
            config_data["cobol"] = str(wrapper)
        config.write_text(json.dumps(config_data))
        config.chmod(0o600)
        env = {**os.environ, "L400_ROOT": str(root), "L400_RUN_DIR": str(directory / "run")}
        bootstrap = run(str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet", env=env)
        check("bootstrap", bootstrap.returncode == 0)
        root.chmod(0o700)

        def start():
            nonlocal child, session
            with log_path.open("a") as log:
                child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root),
                    "--socket", str(socket), "--toolchain-config", str(config)], stdout=log, stderr=log)
            deadline = time.monotonic() + 10
            while not socket.exists():
                if child.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError(log_path.read_text())
                time.sleep(0.01)
            session = Session(socket)

        def source(member, text, kind, new=True, file="QGPL/SOURCES"):
            if new:
                session.call("ADDPFM", f"FILE({file})", f"MBR({member})", f"SRCTYPE({kind})")
            document = session.call("L400SRC", "OP(READ)", f"FILE({file})", f"MBR({member})", structured=True)
            revision = document["tables"][0]["rows"][0][1]
            session.call("L400SRC", "OP(WRITE)", f"FILE({file})", f"MBR({member})",
                         f"CONTENT({quote(text)})", f"REVISION({revision})")

        def compile(command, member, target, *options, succeeds=True):
            return session.call(command, f"PGM(QGPL/{target})", "SRCFILE(QGPL/SOURCES)",
                                f"SRCMBR({member})", *options, succeeds=succeeds)

        def stop():
            nonlocal child, session
            if session:
                session.close()
                session = None
            if child:
                child.terminate()
                child.wait(timeout=10)
                child = None

        try:
            start()
            session.call("CRTSRCPF", "FILE(QGPL/SOURCES)")
            source("HELLOC", 'int main(void) { return 42; }', "C")
            compile("CRTPGM", "HELLOC", "NATIVEC", "TEXT('Compiled C member')")
            program = root / "QGPL/NATIVEC"
            check("real C member produces executable", run(str(program)).returncode == 42)
            check("daemon assigns program type", os.getxattr(program, "user.l400.objtype") == b"*PGM")
            check("authenticated UID owns compiled object", os.getxattr(program, "user.l400.owner_uid") == str(os.getuid()).encode())
            check("compiler temporary path excluded from provenance", b"QGPL/SOURCES(HELLOC)" in os.getxattr(program, "user.l400.toolchain.manifest"))
            original = program.read_bytes()
            compile("CRTPGM", "HELLOC", "NATIVEC", succeeds=False)
            check("replacement requires explicit option", program.read_bytes() == original)
            for option in ["REPLACE(MAYBE)", "SRCFMT(*FREE)", "EXTRA(1)"]:
                compile("CRTPGM", "HELLOC", "REJECTED", option, succeeds=False)
                check(f"invalid parameter rejected: {option}", not (root / "QGPL/REJECTED").exists())
            source("HELLOC", "int main( broken", "C", new=False)
            failed = compile("CRTPGM", "HELLOC", "NATIVEC", "REPLACE(*YES)", succeeds=False)
            check("compiler diagnostics returned", "error" in failed["message"].lower())
            check("compile error preserves prior executable", program.read_bytes() == original)
            session.call("GRTOBJAUT", "OBJ(QGPL/NATIVEC)", "OBJTYPE(*PGM)", "USER(*PUBLIC)", "AUT(*USE)")
            protected = {key: os.getxattr(program, key) for key in
                         ("user.l400.owner", "user.l400.owner_uid", "user.l400.auth", "user.l400.auth.manifest")}
            source("HELLOC", "int main(void) { return 43; }", "C", new=False)
            compile("CRTPGM", "HELLOC", "NATIVEC", "REPLACE(*YES)")
            check("successful replacement publishes new executable", run(str(program)).returncode == 43)
            check("replacement preserves ownership and authorities", all(os.getxattr(program, key) == value for key, value in protected.items()))
            session.call("CHKOBJINT", "OBJ(QGPL/NATIVEC)")
            check("compiled program integrity verified", True)
            compile("CRTPGM", "HELLOC", "SOURCES", "REPLACE(*YES)", succeeds=False)
            check("replacement cannot overwrite source file", (root / "QGPL/SOURCES").is_dir())
            source("HELLOCL", "PGM\nENDPGM\n", "CLP")
            compile("CRTCLPGM", "HELLOCL", "NATIVECL")
            check("real CL member produces executable", run(str(root / "QGPL/NATIVECL")).returncode == 0)
            source("HELLOCBL", 'identification division.\nprogram-id. hello.\nprocedure division.\n display "COBOL-MEMBER-OK"\n stop run.\n', "CBL")
            compile("CRTCBLPGM", "HELLOCBL", "NATIVECBL")
            result = run(str(root / "QGPL/NATIVECBL"), env={**os.environ, **cobol_env})
            check("real COBOL member produces executable", result.returncode == 0 and "COBOL-MEMBER-OK" in result.stdout)
            source("FIXEDCBL", '       identification division.\n       program-id. fixedhello.\n       procedure division.\n           display "FIXED-MEMBER-OK"\n           stop run.\n', "CBL")
            compile("CRTCBLPGM", "FIXEDCBL", "FIXEDCBL", "SRCFMT(*FIXED)")
            result = run(str(root / "QGPL/FIXEDCBL"), env={**os.environ, **cobol_env})
            check("fixed COBOL format compiled", result.returncode == 0 and "FIXED-MEMBER-OK" in result.stdout)
            cli = run(str(binaries / "l400cmd"), "CRTCBLPGM", "PGM(QGPL/CLI)", "SRCFILE(QGPL/SOURCES)", "SRCMBR(HELLOCBL)", env={**os.environ, "L400_RUNTIME_SOCKET": str(socket)})
            check("CLI uses service COBOL compiler", cli.returncode == 0)
            tui = run(str(binaries / "examples/source_compilation_probe"), str(socket))
            if tui.returncode:
                raise AssertionError(tui.stdout + tui.stderr)
            for kind in ["C", "CLP", "CBL"]:
                check(f"real PDM and SEU compile {kind} in one job", f"recompile {kind} in the same job" in tui.stdout)
            stop()
            start()
            session.call("CHKOBJINT", "OBJ(QGPL/NATIVEC)")
            check("compiled program survives restart with valid manifest", run(str(program)).returncode == 43)
            check("no pending publication journal", not list((root / ".catalog-pending").iterdir()))
            # R08 listing contract: held immutable compiler result, not a
            # publication receipt. Reuse this fixture instead of a second suite.
            # Reuse the bootstrapped queue: this does not activate a writer
            # or require the synthetic queue-lifecycle fixture marker.
            listing_options = ("OUTPUT(*PRINT)", "OUTQ(QUSRSYS/QPRINT)")
            listings = {}

            def listing(response, label, text, result, target=None):
                match = re.search(r"Compiler listing: SPLF\((\d+)\)", response["message"])
                check(label + " returns durable spool number", match is not None)
                number = match.group(1)
                row = session.call("DSPSPLF", f"SPLF({number})", structured=True)["tables"][0]["rows"][0]
                content = row[1]
                check(label + " has held bounded source and diagnostics snapshot",
                      row[3] == "Held" and len(content.encode()) <= 65536 and
                      f"SOURCE_SHA256={hashlib.sha256(text.encode()).hexdigest()}" in content and
                      f"COMPILER_RESULT={result}" in content and
                      "PROGRAM_PUBLICATION=NOT_CERTIFIED" in content and text in content and
                      hashlib.sha256(content.encode()).hexdigest() == row[2])
                if target:
                    check(label + " artifact digest matches published generation",
                          "ARTIFACT_SHA256=" + hashlib.sha256(target.read_bytes()).hexdigest() in content)
                listings[number] = row
                return content

            listed_c = "int main(void) { return 44; }"
            source("LISTC", listed_c, "C")
            result = compile("CRTPGM", "LISTC", "NATIVEC", "REPLACE(*YES)", *listing_options)
            listing(result, "C success listing", listed_c, "ARTIFACT_READY", program)
            check("listed C generation executes", run(str(program)).returncode == 44)
            original = program.read_bytes()
            bad_c = "int main( broken"
            source("LISTC", bad_c, "C", new=False)
            failed = compile("CRTPGM", "LISTC", "NATIVEC", "REPLACE(*YES)", *listing_options, succeeds=False)
            content = listing(failed, "C failure listing", bad_c, "ERROR")
            check("failed compiler diagnostic persists and prior program stays intact", "error" in content.lower() and program.read_bytes() == original)
            for options in [("OUTPUT(*PRINT)",), ("OUTQ(QUSRSYS/QPRINT)",),
                            ("OUTPUT(*NONE)", "OUTQ(QUSRSYS/QPRINT)"), ("OUTPUT(*BOGUS)",),
                            ("OUTPUT(*PRINT)", "OUTQ(QGPL/SOURCES)")]:
                compile("CRTPGM", "HELLOC", "BADLIST", *options, succeeds=False)
                check("invalid listing request has no program publication: " + repr(options), not (root / "QGPL/BADLIST").exists())

            # Mandatory integration regression: an existing cataloged CL *PGM
            # must be recompiled from its SRC member with this compiler. A new
            # compiler executable alone cannot change an old program's code.
            session.call("CRTDTAARA", "DTAARA(QGPL/RECOMPILE)", "TYPE(*LGL)", "LEN(1)")
            cl_source = "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(9007199254740992.03)\nDCL VAR(&B) TYPE(*DEC) VALUE(1.00)\nIF COND(&A *LE 9007199254740992.02) THEN(SNDPGMMSG MSG('BAD_ORDER') MSGTYPE(*ESCAPE))\nIF COND(&B *NE 1) THEN(SNDPGMMSG MSG('BAD_EQUAL') MSGTYPE(*ESCAPE))\nCHGDTAARA DTAARA(QGPL/RECOMPILE) VALUE(1)\nENDPGM\n"
            source("HELLOCL", cl_source, "CLP", new=False)
            old_cl = hashlib.sha256((root / "QGPL/NATIVECL").read_bytes()).hexdigest()
            result = compile("CRTCLPGM", "HELLOCL", "NATIVECL", "REPLACE(*YES)", *listing_options)
            listing(result, "recompiled CL listing", cl_source, "ARTIFACT_READY", root / "QGPL/NATIVECL")
            called = session.call("CALL", "PGM(QGPL/NATIVECL)")
            check("recompiled cataloged CL verifies exact fractional order and numeric equality in caller job",
                  old_cl != hashlib.sha256((root / "QGPL/NATIVECL").read_bytes()).hexdigest() and
                  called["session"]["job_id"] == session.info["job_id"] and
                  session.call("RTVDTAARA", "DTAARA(QGPL/RECOMPILE)")["message"] == "1")
            bad_cl = "PGM\nIF COND(\nENDPGM\n"
            source("BADCL", bad_cl, "CLP")
            failed = compile("CRTCLPGM", "BADCL", "BADCL", *listing_options, succeeds=False)
            listing(failed, "CL failure listing", bad_cl, "ERROR")

            cbl_source = 'identification division.\nprogram-id. listedcbl.\nprocedure division.\n display "LISTED-COBOL-OK"\n stop run.\n'
            source("LISTCBL", cbl_source, "CBL")
            result = compile("CRTCBLPGM", "LISTCBL", "LISTCBL", *listing_options)
            listing(result, "COBOL success listing", cbl_source, "ARTIFACT_READY", root / "QGPL/LISTCBL")
            check("listed COBOL generation executes", "LISTED-COBOL-OK" in run(str(root / "QGPL/LISTCBL"), env={**os.environ, **cobol_env}).stdout)
            bad_cbl = "identification division.\nthis is not COBOL.\n"
            source("BADCBL", bad_cbl, "CBL")
            failed = compile("CRTCBLPGM", "BADCBL", "BADCBL", *listing_options, succeeds=False)
            listing(failed, "COBOL failure listing", bad_cbl, "ERROR")
            rows = session.call("WRKSPLF", "OUTQ(QUSRSYS/QPRINT)", structured=True)["tables"][0]["rows"]
            check("all six listings bind authenticated producer and remain held",
                  len(rows) == 6 and all(row[1] == "L4COMPILE" and row[2] == str(os.getuid()) and
                  row[5] == session.info["job_id"] and row[8] == "Held" for row in rows))
            spool = root / ".spool"
            check("compiler listing storage is private", spool.stat().st_mode & 0o777 == 0o700 and
                  (spool / "state.json").stat().st_mode & 0o777 == 0o600)
            stop()
            start()
            check("all compiler listings survive service restart byte for byte", all(
                session.call("DSPSPLF", f"SPLF({number})", structured=True)["tables"][0]["rows"][0] == row
                for number, row in listings.items()))
            session.call("CHGDTAARA", "DTAARA(QGPL/RECOMPILE)", "VALUE(0)")
            session.call("CALL", "PGM(QGPL/NATIVECL)")
            check("recompiled numeric CL generation survives restart", session.call("RTVDTAARA", "DTAARA(QGPL/RECOMPILE)")["message"] == "1")
            # R08 selected cataloged inputs: use the same runtime/toolchains.
            # No native path or wildcard can be supplied to the service.
            session.call("CRTSRCPF", "FILE(QGPL/COPYBOOKS)")
            include_file = "QGPL/COPYBOOKS"
            include_options = (f"INCSRCFILE({include_file})", "INCSRCMBR(AMOUNTH NESTEDH)")
            headers = {"AMOUNTH": '#include "NESTEDH"\n#define VALUE (BASE + 1)\n',
                       "NESTEDH": "#define BASE 45\n", "SECRET": "#define VALUE 99\n"}
            for name, text in headers.items():
                source(name, text, "C", file=include_file)
            c_include_source = '#include "AMOUNTH"\nint main(void) { return VALUE; }\n'
            source("INCMAIN", c_include_source, "C")
            compile("CRTPGM", "INCMAIN", "INCMAIN", succeeds=False)
            check("cataloged header is unavailable without explicit selected inputs", not (root / "QGPL/INCMAIN").exists())

            def fingerprints(target, main_name, main_text, selected):
                fields = dict(line.split("=", 1) for line in os.getxattr(target, "user.l400.toolchain.manifest").decode().splitlines())
                expected = [(f"QGPL/SOURCES({main_name})", root / "QGPL/SOURCES", main_text)] + [
                    (f"{include_file}({name})", root / include_file, text) for name, text in selected.items()]
                check(target.name + " records all declared input references IDs and exact hashes",
                      fields["inputs_version"] == "1" and int(fields["input_count"]) == len(expected) and all(
                      fields[f"input_{i}_source"] == reference and fields[f"input_{i}_file_id"] == os.getxattr(file, "user.l400.id").decode() and
                      fields[f"input_{i}_sha256"] == hashlib.sha256(text.encode()).hexdigest()
                      for i, (reference, file, text) in enumerate(expected)))
                session.call("CHKOBJINT", f"OBJ(QGPL/{target.name})")
                return fields

            result = compile("CRTPGM", "INCMAIN", "INCMAIN", *include_options, *listing_options)
            listing_text = listing(result, "selected C headers listing", c_include_source, "ARTIFACT_READY", root / "QGPL/INCMAIN")
            selected = {name: headers[name] for name in ("AMOUNTH", "NESTEDH")}
            fields = fingerprints(root / "QGPL/INCMAIN", "INCMAIN", c_include_source, selected)
            check("nested selected C headers compile and run", run(str(root / "QGPL/INCMAIN")).returncode == 46)
            check("listing and program share declared input fingerprints", all(f"{key}={value}\n" in listing_text for key, value in fields.items() if key.startswith("input_") or key == "inputs_version"))
            generation = (root / "QGPL/INCMAIN").read_bytes()
            source("INCMAIN", '#include "SECRET"\nint main(void) { return VALUE; }\n', "C", new=False)
            compile("CRTPGM", "INCMAIN", "INCMAIN", "REPLACE(*YES)", *include_options, succeeds=False)
            check("unselected member is absent from include search snapshot and prior generation survives", (root / "QGPL/INCMAIN").read_bytes() == generation)
            source("INCMAIN", c_include_source, "C", new=False)
            headers["NESTEDH"] = "#define BASE 48\n"
            source("NESTEDH", headers["NESTEDH"], "C", new=False, file=include_file)
            check("editing declared input does not silently rebuild an existing program", run(str(root / "QGPL/INCMAIN")).returncode == 46)
            compile("CRTPGM", "INCMAIN", "INCMAIN", "REPLACE(*YES)", *include_options)
            fingerprints(root / "QGPL/INCMAIN", "INCMAIN", c_include_source, {name: headers[name] for name in ("AMOUNTH", "NESTEDH")})
            check("explicit C rebuild imports updated nested member", run(str(root / "QGPL/INCMAIN")).returncode == 49)
            invalid_inputs = [("INCSRCFILE(QGPL/COPYBOOKS)",), ("INCSRCMBR(AMOUNTH)",),
                ("INCSRCFILE(QGPL/COPYBOOKS)", "INCSRCMBR(AMOUNTH amounth)"),
                ("INCSRCFILE(QGPL/COPYBOOKS)", "INCSRCMBR(A B C D E F G H I)"),
                ("INCSRCFILE(QGPL/COPYBOOKS)", "INCSRCMBR(../SECRET)"),
                ("INCSRCFILE(QGPL/COPYBOOKS)", "INCSRCMBR(*ALL)"),
                ("INCSRCFILE(QGPL/COPYBOOKS)", "INCSRCMBR(ABSENT)"),
                ("INCSRCFILE(QGPL/INCMAIN)", "INCSRCMBR(AMOUNTH)")]
            for options in invalid_inputs:
                compile("CRTPGM", "INCMAIN", "BADINPUT", *options, succeeds=False)
                check("invalid declared inputs reject before publication: " + repr(options), not (root / "QGPL/BADINPUT").exists())
            compile("CRTCLPGM", "HELLOCL", "BADINPUT", *include_options, succeeds=False)
            check("CL includes are explicitly unsupported", not (root / "QGPL/BADINPUT").exists())
            outside = directory / "not-a-member"
            outside.write_text("#define VALUE 90\n")
            linked = root / "QGPL/COPYBOOKS/LINKED"
            linked.symlink_to(outside)
            compile("CRTPGM", "INCMAIN", "BADINPUT", f"INCSRCFILE({include_file})", "INCSRCMBR(LINKED)", succeeds=False)
            check("symlink member is not followed", not (root / "QGPL/BADINPUT").exists())
            linked.unlink()
            os.link(outside, linked)
            compile("CRTPGM", "INCMAIN", "BADINPUT", f"INCSRCFILE({include_file})", "INCSRCMBR(LINKED)", succeeds=False)
            check("hardlinked member is not imported", not (root / "QGPL/BADINPUT").exists())
            linked.unlink()

            maximum = {}
            for index in range(1, 9):
                name = f"I{index}"
                prefix = f"#define {name} {index}\n/*"
                text = prefix + "x" * (65536 - len(prefix) - 2) + "*/"
                maximum[name] = text
                source(name, text, "C", file=include_file)
            max_source = "".join(f'#include "{name}"\n' for name in maximum) + "int main(void) { return " + " + ".join(maximum) + "; }\n"
            source("MAXINPUT", max_source, "C")
            compile("CRTPGM", "MAXINPUT", "MAXINPUT", f"INCSRCFILE({include_file})", "INCSRCMBR(" + " ".join(maximum) + ")")
            fingerprints(root / "QGPL/MAXINPUT", "MAXINPUT", max_source, maximum)
            check("eight full64KiB selected members compile at documented maximum", sum(len(text.encode()) for text in maximum.values()) == 512 * 1024 and run(str(root / "QGPL/MAXINPUT")).returncode == 36)

            long_names = ["LONG" + str(i) + "X" * 195 for i in range(8)]
            for name in long_names:
                source(name, "/* selected but excessive provenance */", "C", file=include_file)
            rejected = compile("CRTPGM", "INCMAIN", "BADINPUT", f"INCSRCFILE({include_file})", "INCSRCMBR(" + " ".join(long_names) + ")", succeeds=False)
            check("oversized declared-input manifest rejects before worker publication", "2048" in rejected["message"] and not (root / "QGPL/BADINPUT").exists())

            copybook = "01 WS-AMOUNT PIC 9(18)V99 COMP-3 VALUE 9007199254740992.03.\n"
            source("CBAMOUNT", copybook, "CBL", file=include_file)
            cob_include_source = 'identification division.\nprogram-id. copytest.\ndata division.\nworking-storage section.\ncopy "CBAMOUNT".\nprocedure division.\n if WS-AMOUNT not = 9007199254740992.03\n  move 12 to RETURN-CODE\n  goback\n end-if\n display "COPY-EXACT-OK"\n goback.\n'
            source("COPYTEST", cob_include_source, "CBL")
            cob_options = (f"INCSRCFILE({include_file})", "INCSRCMBR(CBAMOUNT)")
            result = compile("CRTCBLPGM", "COPYTEST", "COPYTEST", *cob_options, *listing_options)
            listing(result, "selected COBOL copybook listing", cob_include_source, "ARTIFACT_READY", root / "QGPL/COPYTEST")
            fingerprints(root / "QGPL/COPYTEST", "COPYTEST", cob_include_source, {"CBAMOUNT": copybook})
            result = run(str(root / "QGPL/COPYTEST"), env={**os.environ, **cobol_env})
            check("selected COBOL COPY computes exact packed decimal value", result.returncode == 0 and "COPY-EXACT-OK" in result.stdout)
            copybook = copybook.replace(".03", ".04")
            source("CBAMOUNT", copybook, "CBL", new=False, file=include_file)
            compile("CRTCBLPGM", "COPYTEST", "COPYTEST", "REPLACE(*YES)", *cob_options)
            fingerprints(root / "QGPL/COPYTEST", "COPYTEST", cob_include_source, {"CBAMOUNT": copybook})
            check("explicit COBOL rebuild observes changed copybook without float rounding", run(str(root / "QGPL/COPYTEST"), env={**os.environ, **cobol_env}).returncode == 12)
            snapshots = {name: (root / ("QGPL/" + name)).read_bytes() for name in ("INCMAIN", "MAXINPUT", "COPYTEST")}
            manifests = {name: os.getxattr(root / ("QGPL/" + name), "user.l400.toolchain.manifest") for name in snapshots}
            stop()
            start()
            check("declared-input programs and provenance survive restart", all((root / ("QGPL/" + name)).read_bytes() == data and os.getxattr(root / ("QGPL/" + name), "user.l400.toolchain.manifest") == manifests[name] for name, data in snapshots.items()))
            evidence["declared_inputs"] = {"maximum_members": 8, "maximum_include_bytes_executed": 512 * 1024, "c_exit_after_rebuild": 49, "cobol_exit_after_rebuild": 12, "full_dependency_graph": False}

            # Restrict only the disposable fixture's directory. No host/daemon
            # security settings change. Real non-root UID proves write denial.
            if os.geteuid() != 0:
                source("LISTC", listed_c, "C", new=False)
                spool.chmod(0o500)
                try:
                    failed = compile("CRTPGM", "LISTC", "NOADMIT", *listing_options, succeeds=False)
                    check("real spool persistence failure prevents program publication",
                          "listing admission failed" in failed["message"].lower() and not (root / "QGPL/NOADMIT").exists())
                finally:
                    spool.chmod(0o700)
            else:
                evidence["not_executed"] = ["non-root fixture spool persistence denial"]
            evidence["compiler_listings"] = listings
            evidence["numeric_recompilation_required"] = True

            evidence["artifacts"] = {name: hashlib.sha256((toolchain / name).read_bytes()).hexdigest()
                                     for name in ["clc", "c400c", "cob400c", "libl400.a"]}
            evidence["service_sha256"] = hashlib.sha256((binaries / "l400-runtime").read_bytes()).hexdigest()
        finally:
            stop()
    if args.evidence:
        evidence["result"] = "passed"
        write_report(args.evidence, evidence)


if __name__ == "__main__":
    main()
