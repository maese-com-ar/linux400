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

from test_runtime_database import Session


def quote(value):
    return "'" + value.replace("'", "''") + "'"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--toolchain-bin-dir", type=Path)
    parser.add_argument("--cobol-toolchain-root", type=Path)
    parser.add_argument("--evidence", type=Path)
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

        def source(member, text, kind, new=True):
            if new:
                session.call("ADDPFM", "FILE(QGPL/SOURCES)", f"MBR({member})", f"SRCTYPE({kind})")
            document = session.call("L400SRC", "OP(READ)", "FILE(QGPL/SOURCES)", f"MBR({member})", structured=True)
            revision = document["tables"][0]["rows"][0][1]
            session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/SOURCES)", f"MBR({member})",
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
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
