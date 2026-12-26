#!/usr/bin/env python3
"""Strict scalar LGL, typed bare conditions and logical-area receipt with actual runtime."""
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


def decision(condition, name):
    return f"IF COND({condition}) THEN(DO)\nSNDPGMMSG MSG('TRUE_{name}')\nELSE\nSNDPGMMSG MSG('FALSE_{name}')\nENDDO\n"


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
    report = {"result": "FAIL", "scope": "Native generated C and actual libl400/UID runtime, strict logical scalars/conditions/typed area; no LLVM/ISO/foreign UID/PG/ARM64/full qualification", "checks": [], "truth_decisions": [], "sources": {}, "commands": []}
    child = session = None

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def run(argv, success=True, environment=env):
        result = subprocess.run([str(a) for a in argv], env=environment, capture_output=True, text=True, timeout=45)
        report["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode, "stdout": result.stdout, "stderr": result.stderr})
        if (result.returncode == 0) != success:
            raise RuntimeError(report["commands"][-1])
        return result.stdout + result.stderr

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-cl-logical-")))

            def compile_program(name, text):
                source, binary = directory / (name + ".clp"), directory / name
                source.write_text(text)
                report["sources"][name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                run([binaries / "clc", "--input", source, "--output", binary])
                return binary

            def clean(binary):
                for path in [binary, Path(str(binary) + ".o"), Path(str(binary) + ".o.tmp.c")]:
                    path.unlink(missing_ok=True)

            def local(name, text, arguments=(), success=True):
                binary = compile_program(name, text)
                try:
                    return run([binary, *arguments], success)
                finally:
                    clean(binary)

            def printed(output):
                return [line.removeprefix("[L400 SNDPGMMSG] ") for line in output.splitlines() if line.startswith("[L400 SNDPGMMSG] ") and not line.removeprefix("[L400 SNDPGMMSG] ").startswith("[clc] ")]

            expressions = [
                ("&F", lambda f, g, h: f), ("*NOT &F", lambda f, g, h: not f),
                ("&F *AND &G", lambda f, g, h: f and g), ("&F *OR &G", lambda f, g, h: f or g),
                ("&F *OR &G *AND &H", lambda f, g, h: f or (g and h)),
                ("(&F *OR &G) *AND &H", lambda f, g, h: (f or g) and h),
                ("*NOT (&F *OR (&G *AND &H))", lambda f, g, h: not (f or (g and h))),
                ("*NOT *NOT &F", lambda f, g, h: f),
                ("*NOT &F *AND &G", lambda f, g, h: (not f) and g),
                ("&F *AND (&G *OR &H)", lambda f, g, h: f and (g or h)),
                ("&F *EQ '1' *AND *NOT &G", lambda f, g, h: f and not g),
                ("('José 東京' *EQ 'José 東京') *AND &H", lambda f, g, h: h),
            ]
            source = "PGM PARM(&F &G &H)\nDCL VAR(&F) TYPE(*LGL)\nDCL VAR(&G) TYPE(*LGL) LEN(1)\nDCL VAR(&H) TYPE(*LGL)\n"
            source += "".join(decision(condition, str(i)) for i, (condition, _) in enumerate(expressions)) + "ENDPGM\n"
            binary = compile_program("truth", source)
            for values in itertools.product([False, True], repeat=3):
                output = run([binary, *map(int, values)])
                for i, (condition, oracle) in enumerate(expressions):
                    expected = bool(oracle(*values))
                    report["truth_decisions"].append({"condition": condition, "values": list(values), "expected": expected})
                    assert printed(output).count(f"{'TRUE' if expected else 'FALSE'}_{i}") == 1
                    assert f"{'FALSE' if expected else 'TRUE'}_{i}" not in printed(output)
            clean(binary)
            check("96 typed truth decisions match independent Python oracle", len(report["truth_decisions"]) == 96)
            scalar = "PGM PARM(&F)\nDCL VAR(&F) TYPE(*LGL)\nSNDPGMMSG MSG('BODY')\nSNDPGMMSG MSG(&F)\nENDPGM\n"
            binary = compile_program("scalar", scalar)
            for arguments, expected in [([], "0"), (["0"], "0"), (["1"], "1")]:
                output = run([binary, *arguments])
                check("default and supplied flag retain exact01: " + repr(arguments), printed(output) == ["BODY", expected])
            invalid_values = ["", "2", "01", "+1", "-0", "1.0", "*ON", "true", " 1", "1 ", "é"]
            for value in invalid_values:
                output = run([binary, value], False)
                check("invalid provided logical value prevents all body effects: " + repr(value), "BODY" not in printed(output))
            clean(binary)
            assigned = "PGM PARM(&INPUT)\nDCL VAR(&INPUT) TYPE(*CHAR) LEN(64)\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nCHGVAR VAR(&F) VALUE(&INPUT)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nSNDPGMMSG MSG(&F)\nENDPGM\n"
            binary = compile_program("atomic", assigned)
            for value in invalid_values:
                assert printed(run([binary, value])) == ["HANDLED", "1"]
            clean(binary)
            check("all invalid assignments preserve prior logical value and exact CPF monitor", True)
            arithmetic = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nCHGVAR VAR(&F) VALUE(&F - 1)\nSNDPGMMSG MSG(&F)\nCHGVAR VAR(&F) VALUE(1 + 1)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG(&F))\nENDPGM\n"
            check("actual arithmetic results obey logical domain without changing prior flag", printed(local("arithmetic", arithmetic)) == ["0", "0"])
            invalid_default = scalar.replace("TYPE(*LGL)", "TYPE(*LGL) VALUE(2)")
            check("supplied valid flag skips entire invalid default", printed(local("skip-default", invalid_default, ["1"])) == ["BODY", "1"])
            check("absent invalid default fails before body", "BODY" not in printed(local("bad-default", invalid_default, success=False)))
            shorts = [("&F *AND &U", False), ("&G *OR &U", True), ("*NOT (&F *AND &U)", True), ("&U *OR &G", None), ("*NOT &U", None), ("&G *AND &U", None)]
            source = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(0)\nDCL VAR(&G) TYPE(*LGL) VALUE(1)\nIF COND(1 *EQ 0) THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\n"
            for i, (condition, _) in enumerate(shorts):
                source += decision(condition, str(i)) + f"MONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT_{i}'))\nSNDPGMMSG MSG('DONE_{i}')\n"
            output = printed(local("short", source + "ENDPGM\n"))
            for i, (condition, expected) in enumerate(shorts):
                check("bare logical short circuit and CPF under NOT: " + condition, output.count(f"CAUGHT_{i}") == int(expected is None) and output.count(f"TRUE_{i}") == int(expected is True) and output.count(f"FALSE_{i}") == int(expected is False) and output.count(f"DONE_{i}") == 1)
            source = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nDOWHILE COND(&F)\nSNDPGMMSG MSG('WHILE_ONCE')\nCHGVAR VAR(&F) VALUE(0)\nENDDO\nDOUNTIL COND(*NOT &F)\nSNDPGMMSG MSG('NEVER')\nENDDO\nDOUNTIL COND(&F)\nSNDPGMMSG MSG('UNTIL_ONCE')\nCHGVAR VAR(&F) VALUE(1)\nENDDO\nENDPGM\n"
            check("bare WHILE/UNTIL preserve pretest and finite transitions", printed(local("loops", source)) == ["WHILE_ONCE", "UNTIL_ONCE"])

            def invalid(name, fragment, line=2, formal=False):
                source, target = directory / (name + ".clp"), directory / name
                text = ("PGM PARM(&F)\n" if formal else "PGM\n") + fragment + "\nENDPGM\n"
                source.write_text(text)
                report["sources"][name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                target.write_bytes(b"PREVIOUS_ARTIFACT")
                output = run([binaries / "clc", "--input", source, "--output", target], False)
                check("invalid syntax/type preserved located error and previous artifact: " + name, (line is None or f"CPF0006 line={line} column=1" in output) and target.read_bytes() == b"PREVIOUS_ARTIFACT" and not Path(str(target) + ".o").exists() and not Path(str(target) + ".o.tmp.c").exists())
                target.unlink()

            for i, length in enumerate(["0", "2", "1 0", "&DYNAMIC"]):
                invalid("length" + str(i), f"DCL VAR(&F) TYPE(*LGL) LEN({length})")
            for i, kind in enumerate(["*BOOLEAN", "*LOGICAL", "*DECIMAL"]):
                invalid("alias" + str(i), f"DCL VAR(&F) TYPE({kind})")
            for i, decl in enumerate(["TYPE(*CHAR) LEN(1)", "TYPE(*INT) LEN(2)", "TYPE(*DEC) LEN(4 0)", ""]):
                invalid("bare" + str(i), f"DCL VAR(&F) {decl}\nIF COND(&F) THEN(SNDPGMMSG MSG('BAD'))", 3)
            invalid("bare-formal", "IF COND(&F) THEN(SNDPGMMSG MSG('BAD'))", formal=True)
            invalid("bare-literal", "IF COND(1) THEN(SNDPGMMSG MSG('BAD'))")
            for i, (command, key) in enumerate([("RCVMSG", "MSG"), ("RCVMSG", "STATE"), ("L400WAITMSG", "RPY"), ("SNDPGMMSG", "KEYVAR"), ("RCVDTAQ", "HEXVAR"), ("RCVDTAQ", "LENVAR")]):
                invalid("receipt" + str(i), f"DCL VAR(&F) TYPE(*LGL)\n{command} {key}(&F)", 3)
            for i, command in enumerate(["IF COND(1 *EQ 1) THEN(SNDPGMMSG MSG(ok)) ELSE(SNDPGMMSG MSG(discarded))", "ELSE CMD(SNDPGMMSG MSG(discarded))", "ENDDO EXTRA(x)"]):
                invalid("control" + str(i), command)
            invalid("partial-area", "DCL VAR(&F) TYPE(*LGL)\nRTVDTAARA DTAARA(QGPL/A) POS(1) CLVAR(&F)", None)
            invalid("formal-area", "DCL VAR(&F) TYPE(*LGL)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&F)", None, formal=True)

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
                assert session.info["uid"] == os.getuid()

            def call(command, *arguments, success=True, structured=False):
                result = session.call(command, *arguments, succeeds=success, structured=structured)
                report["commands"].append({"command": command, "arguments": arguments, "response": result})
                return result

            def flag(name):
                return call("RTVDTAARA", f"DTAARA(QGPL/{name})", structured=True)["tables"][0]["rows"][0][4]

            def cataloged(member, text, target=None, success=True, replace=False):
                call("ADDPFM", "FILE(QGPL/LGLSRC)", f"MBR({member})", "SRCTYPE(CLP)")
                revision = call("L400SRC", "OP(READ)", "FILE(QGPL/LGLSRC)", f"MBR({member})", structured=True)["tables"][0]["rows"][0][1]
                call("L400SRC", "OP(WRITE)", "FILE(QGPL/LGLSRC)", f"MBR({member})", f"CONTENT({quote(text)})", f"REVISION({revision})")
                report["sources"][member] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                return call("CRTCLPGM", f"PGM(QGPL/{target or member})", "SRCFILE(QGPL/LGLSRC)", f"SRCMBR({member})", *(["REPLACE(*YES)"] if replace else []), success=success)

            start()
            call("CRTSRCPF", "FILE(QGPL/LGLSRC)")
            for name, kind, value in [("BODY", "*LGL", "0"), ("HANDLED", "*LGL", "0"), ("FLAG", "*LGL", "1"), ("CHARFLAG", "*CHAR", "1")]:
                call("CRTDTAARA", f"DTAARA(QGPL/{name})", f"TYPE({kind})", "LEN(1)", f"VALUE({value})")
            callee = "PGM PARM(&F)\nDCL VAR(&F) TYPE(*LGL) VALUE(2)\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nIF COND(&F) THEN(CHGDTAARA DTAARA(QGPL/BODY) VALUE(1))\nENDPGM\n"
            cataloged("CALLEE", callee)
            called = call("CALL", "PGM(QGPL/CALLEE)", "PARM(1)")
            check("real CALL retains logical input and original authenticated job", flag("BODY") == "1" and flag("HANDLED") == "0" and called["session"]["job_id"] == session.info["job_id"])
            call("CHGDTAARA", "DTAARA(QGPL/BODY)", "VALUE(0)")
            failed = call("CALL", "PGM(QGPL/CALLEE)", "PARM('01')", success=False)
            check("entry failure preserves CPF0006 before callee monitor or body", failed["code"] == "CPF0006" and flag("BODY") == flag("HANDLED") == "0")
            cataloged("CALLER", "PGM\nCALL PGM(QGPL/CALLEE) PARM('01')\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nENDPGM\n")
            call("CALL", "PGM(QGPL/CALLER)")
            check("caller monitor observes actual logical entry CPF", flag("HANDLED") == "1" and flag("BODY") == "0")
            area = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(0)\nRTVDTAARA DTAARA(QGPL/FLAG) CLVAR(&F)\nIF COND(&F) THEN(CHGDTAARA DTAARA(QGPL/BODY) VALUE(&F))\nENDPGM\n"
            cataloged("AREA", area)
            call("CALL", "PGM(QGPL/AREA)")
            check("whole logical area receipt drives typed condition and sends01 through existing ABI", flag("BODY") == "1")
            call("CHGDTAARA", "DTAARA(QGPL/FLAG)", "VALUE(0)")
            call("CHGDTAARA", "DTAARA(QGPL/BODY)", "VALUE(0)")
            call("CALL", "PGM(QGPL/AREA)")
            check("logical false area skips condition body", flag("BODY") == "0")
            for member, name, cpf in [("WRONGTYPE", "CHARFLAG", "CPF0006"), ("MISSING", "ABSENT", "CPF0000")]:
                call("CHGDTAARA", "DTAARA(QGPL/HANDLED)", "VALUE(0)")
                text = f"PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nRTVDTAARA DTAARA(QGPL/{name}) CLVAR(&F)\nMONMSG MSGID({cpf}) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(&F))\nENDPGM\n"
                cataloged(member, text)
                call("CALL", f"PGM(QGPL/{member})")
                check("logical receipt error preserves previous flag instead of clear/coercion: " + member, flag("HANDLED") == "1")
            path = root / "QGPL/AREA"
            identity, checksum = os.getxattr(path, "user.l400.id"), hashlib.sha256(path.read_bytes()).hexdigest()
            rejected = cataloged("INVALID", "PGM\nDCL VAR(&F) TYPE(*LGL) LEN(2)\nENDPGM\n", "AREA", False, True)
            check("rejected logical declaration replacement preserves prior ELF and ID", rejected["code"] == "CPF0001" and "CPF0006 line=2 column=1" in rejected["message"] and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum)
            stop()
            start()
            call("CHGDTAARA", "DTAARA(QGPL/FLAG)", "VALUE(1)")
            call("CALL", "PGM(QGPL/AREA)")
            check("restart preserves logical area/program identity and behavior", flag("BODY") == "1" and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum)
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
