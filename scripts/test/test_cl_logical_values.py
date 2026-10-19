#!/usr/bin/env python3
"""Logical VALUE assignments, independent truth oracle and actual UID runtime."""
import argparse
from contextlib import ExitStack
import hashlib
import itertools
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from test_runtime_database import Session


def quote(value):
    return "'" + value.replace("'", "''") + "'"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    env = dict(os.environ, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY="1")
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Native CL C local assignments and actual UID private SRC/CALL runtime; no LLVM, mutable general ABI, foreign UID, PG, ARM64 or ISO certification", "checks": [], "truth_decisions": [], "sources": {}, "commands": []}
    child = session = None

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def run(argv, success=True):
        done = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=40)
        report["commands"].append({"argv": [str(a) for a in argv], "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
        if (done.returncode == 0) != success:
            raise AssertionError(report["commands"][-1])
        return done.stdout + done.stderr

    def printed(output):
        return [line.removeprefix("[L400 SNDPGMMSG] ") for line in output.splitlines() if line.startswith("[L400 SNDPGMMSG] ") and not line.removeprefix("[L400 SNDPGMMSG] ").startswith("[clc] ")]

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-cl-logical-value-")))

            def compile_program(name, text):
                source, binary = directory / (name + ".clp"), directory / name
                source.write_text(text)
                report["sources"][name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                run([binaries / "clc", "--input", source, "--output", binary])
                return binary

            def local(name, text, arguments=(), success=True):
                return printed(run([compile_program(name, text), *arguments], success))

            expressions = [
                ("&F *AND &G", lambda f, g, h: f and g),
                ("&F *OR &G", lambda f, g, h: f or g),
                ("*NOT &F", lambda f, g, h: not f),
                ("&F *OR &G *AND &H", lambda f, g, h: f or (g and h)),
                ("(&F *OR &G) *AND &H", lambda f, g, h: (f or g) and h),
                ("*NOT (&F *OR (&G *AND &H))", lambda f, g, h: not (f or (g and h))),
                ("*NOT *NOT &F", lambda f, g, h: f),
                ("*NOT &F *AND &G", lambda f, g, h: (not f) and g),
                ("&F *AND (&G *OR &H)", lambda f, g, h: f and (g or h)),
                ("&F *EQ '1' *AND *NOT &G", lambda f, g, h: f and not g),
                ("('José 東京' *EQ 'José 東京') *AND &H", lambda f, g, h: h),
                ("&F *EQ &G", lambda f, g, h: f == g),
            ]
            source = "PGM PARM(&F &G &H)\nDCL VAR(&F) TYPE(*LGL)\nDCL VAR(&G) TYPE(*LGL)\nDCL VAR(&H) TYPE(*LGL)\nDCL VAR(&R) TYPE(*LGL)\n"
            source += "".join(f"CHGVAR VAR(&R) VALUE({expression})\nSNDPGMMSG MSG(&R)\n" for expression, _ in expressions) + "ENDPGM\n"
            binary = compile_program("truth", source)
            for values in itertools.product([False, True], repeat=3):
                actual = printed(run([binary, *map(int, values)]))
                expected = [str(int(oracle(*values))) for _, oracle in expressions]
                for i, (expression, _) in enumerate(expressions):
                    report["truth_decisions"].append({"expression": expression, "values": list(values), "expected": expected[i], "actual": actual[i]})
                assert actual == expected
            check("96 logical assignments match independent Python truth oracle", len(report["truth_decisions"]) == 96)

            declarations = "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(20 2) VALUE(9007199254740992.03)\nDCL VAR(&B) TYPE(*DEC) LEN(20 2) VALUE(9007199254740992.02)\nDCL VAR(&C) TYPE(*CHAR) LEN(2) VALUE('10')\nDCL VAR(&D) TYPE(*CHAR) LEN(2) VALUE('2')\nDCL VAR(&R) TYPE(*LGL)\n"
            comparisons = [("&A *GT &B", "1"), ("&A *EQ &B", "0"), ("&A >= &B", "1"), ("&A <> &B", "1"), ("&C *LT &D", "1"), ("&C *EQ &D", "0"), ("*NOT (&A *GT &B *AND &C *LT &D)", "0")]
            output = local("exact", declarations + "".join(f"CHGVAR VAR(&R) VAL({c})\nSNDPGMMSG MSG(&R)\n" for c, _ in comparisons) + "ENDPGM\n")
            check("logical VALUE retains exact beyond2^53 numeric and lexical CHAR semantics", output == [result for _, result in comparisons])

            for i, (condition, expected, caught) in enumerate([("*NOT &U", "1", True), ("*NOT &U *OR &R", "1", True), ("&U *OR &R", "1", True), ("&R *OR &U", "1", False), ("*NOT &R *AND &U", "0", False)]):
                text = f"PGM\nDCL VAR(&R) TYPE(*LGL) VALUE(1)\nIF COND(1 *EQ 0) THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\nCHGVAR VAR(&R) VALUE({condition})\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nSNDPGMMSG MSG(&R)\nENDPGM\n"
                check("logical error preserves flag or short circuit skips uninitialized operand: " + condition, local("short" + str(i), text) == (["HANDLED"] if caught else []) + [expected])
            # Legacy DEC retains its numeric classification and can contain bad data.
            for i, condition in enumerate(["&A *EQ 1", "*NOT (&A *EQ 1)", "(&A *EQ 1) *OR &R"]):
                text = f"PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(bad)\nDCL VAR(&R) TYPE(*LGL) VALUE(1)\nCHGVAR VAR(&R) VALUE({condition})\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nSNDPGMMSG MSG(&R)\nENDPGM\n"
                check("invalid numeric condition retains CPF and previous logical destination: " + condition, local("invalid-numeric" + str(i), text) == ["HANDLED", "1"])
            default = "PGM PARM(&R)\nDCL VAR(&R) TYPE(*LGL) VALUE(*NOT &R)\nCHGVAR VAR(&R) VAL(*NOT &R)\nSNDPGMMSG MSG('BODY')\nSNDPGMMSG MSG(&R)\nENDPGM\n"
            check("supplied parameter skips full logical default and self-alias assignment stages", local("default", default, ["1"]) == ["BODY", "0"])
            check("missing parameter with uninitialized default fails before body", not local("absent", default, success=False))
            check("invalid supplied logical parameter fails entry before body", not local("bad-entry", default, ["01"], False))
            for kind in ["adjacent", "program"]:
                handler = "MONMSG MSGID(CPF0006) EXEC(CHGVAR VAR(&R) VALUE(&A *EQ &B))\n"
                text = "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(4 2) VALUE(1.00)\nDCL VAR(&B) TYPE(*DEC) LEN(4 2) VALUE(1)\nDCL VAR(&R) TYPE(*LGL) VALUE(0)\n" + (handler if kind == "program" else "") + "CHGVAR VAR(&A) VALUE(bad)\n" + (handler if kind == "adjacent" else "") + "SNDPGMMSG MSG(&R)\nENDPGM\n"
                check("logical assignment in monitor EXEC retains numeric context: " + kind, local(kind, text) == ["1"])
            failed_handler = "PGM\nDCL VAR(&R) TYPE(*LGL) VALUE(1)\nIF COND(1 *EQ 0) THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\nCHGVAR VAR(&R) VALUE(2)\nMONMSG MSGID(CPF0006) EXEC(CHGVAR VAR(&R) VALUE(*NOT &U))\nMONMSG MSGID(CPF0000) EXEC(SNDPGMMSG MSG('SECOND'))\nSNDPGMMSG MSG('BODY')\nENDPGM\n"
            check("logical handler failure propagates without second monitor or later effects", not local("failed-handler", failed_handler, success=False))

            base = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nDCL VAR(&G) TYPE(*LGL) VALUE(0)\nCHGVAR VAR(&F) VALUE(&F *AND *NOT &G)\nENDPGM\n"
            invalid = [base.replace("TYPE(*LGL) VALUE(1)", "TYPE(*CHAR) LEN(1) VALUE(1)"), base.replace("TYPE(*LGL) VALUE(0)", "TYPE(*INT) LEN(2) VALUE(0)"), base.replace("*AND", "*XOR"), base.replace("*NOT &G", "*NOT &MISSING"), base.replace("&F *AND *NOT &G", "1 *EQ 1 *OR"), base.replace("&F *AND *NOT &G", "(1 + 2) *EQ 3"), base.replace("&F *AND *NOT &G", "*NOT " * 33 + "&G"), base.replace("&F *AND *NOT &G", " *AND ".join(["1 *EQ 1"] * 65))]
            for i, text in enumerate(invalid):
                source, target = directory / f"reject{i}.clp", directory / f"reject{i}"
                source.write_text(text)
                target.write_bytes(b"PREVIOUS_ARTIFACT")
                output = run([binaries / "clc", "--input", source, "--output", target], False)
                check("invalid logical VALUE retains located error and previous artifact: " + str(i), "CPF0006 line=4 column=1" in output and target.read_bytes() == b"PREVIOUS_ARTIFACT" and not Path(str(target) + ".o").exists())

            root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)
            config = directory / "toolchain.json"
            config.write_text(json.dumps({"library_directory": str(binaries), "cl": str(binaries / "clc")}))
            config.chmod(0o600)

            def stop():
                nonlocal child, session
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    try:
                        child.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait(timeout=5)
                    child = None

            cleanup.callback(stop)

            def start():
                nonlocal child, session
                with log.open("a") as stream:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(config)], env=env, stdout=stream, stderr=stream)
                deadline = time.monotonic() + 10
                while session is None:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log.read_text())
                    try:
                        session = Session(endpoint)
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(.01)

            def call(command, *arguments, success=True):
                response = session.call(command, *arguments, succeeds=success, structured=True)
                report["commands"].append({"command": command, "arguments": arguments, "response": response})
                return response

            def cataloged(member, text, target="BOOLVAL", success=True, replace=False):
                call("ADDPFM", "FILE(QGPL/BOOLSRC)", f"MBR({member})", "SRCTYPE(CLP)")
                revision = call("L400SRC", "OP(READ)", "FILE(QGPL/BOOLSRC)", f"MBR({member})")["tables"][0]["rows"][0][1]
                call("L400SRC", "OP(WRITE)", "FILE(QGPL/BOOLSRC)", f"MBR({member})", f"CONTENT({quote(text)})", f"REVISION({revision})")
                return call("CRTCLPGM", f"PGM(QGPL/{target})", "SRCFILE(QGPL/BOOLSRC)", f"SRCMBR({member})", *(["REPLACE(*YES)"] if replace else []), success=success)

            start()
            check("native runtime observes actual OS UID", session.info["uid"] == os.getuid())
            call("CRTSRCPF", "FILE(QGPL/BOOLSRC)")
            text = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*DEC) LEN(20 2)\nDCL VAR(&B) TYPE(*DEC) LEN(20 2)\nDCL VAR(&R) TYPE(*LGL) VALUE(&A *GT &B)\nCHGDTAARA DTAARA(QGPL/FLAG) VALUE(&R)\nENDPGM\n"
            cataloged("BOOLVAL", text)
            call("CRTDTAARA", "DTAARA(QGPL/FLAG)", "TYPE(*LGL)", "LEN(1)", "VALUE(0)")

            def flag():
                return call("RTVDTAARA", "DTAARA(QGPL/FLAG)")["tables"][0]["rows"][0][4]

            called = call("CALL", "PGM(QGPL/BOOLVAL)", "PARM(9007199254740992.03 9007199254740992.02)")
            check("SRC-CRTCLPGM-CALL evaluates logical default exactly in original authenticated job", flag() == "1" and called["session"]["job_id"] == session.info["job_id"])
            call("CALL", "PGM(QGPL/BOOLVAL)", "PARM(1 1.00)")
            check("exact equality returns false GT through logical area command", flag() == "0")
            failed = call("CALL", "PGM(QGPL/BOOLVAL)", "PARM(bad 1)", success=False)
            check("actual entry CPF0006 propagates without later area update", failed["code"] == "CPF0006" and flag() == "0")
            program = root / "QGPL/BOOLVAL"
            identity, checksum = os.getxattr(program, "user.l400.id"), hashlib.sha256(program.read_bytes()).hexdigest()
            rejected = cataloged("BAD", invalid[0], success=False, replace=True)
            check("rejected logical VALUE replacement preserves program identity and bytes", rejected["code"] == "CPF0001" and "CPF0006 line=4 column=1" in rejected["message"] and os.getxattr(program, "user.l400.id") == identity and hashlib.sha256(program.read_bytes()).hexdigest() == checksum)
            stop()
            start()
            call("CALL", "PGM(QGPL/BOOLVAL)", "PARM(2 1)")
            check("daemon restart retains logical VALUE program and exact CALL behavior", flag() == "1" and os.getxattr(program, "user.l400.id") == identity)
            stop()
            report["runtime_log"] = log.read_text(errors="replace")
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")
    if report["result"] != "PASS":
        raise SystemExit(report.get("error", "FAIL"))


if __name__ == "__main__":
    main()
