#!/usr/bin/env python3
"""Exact CL arithmetic against Fraction, with native code and authenticated CALL."""
import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import random
import re
import subprocess
import tempfile
import time

from cl_arithmetic_oracle import evaluate
from test_runtime_database import Session


def quote(value):
    return "'" + value.replace("'", "''") + "'"


def assignment_case(variable, expression, index):
    return (f"CHGVAR VAR(&{variable}) VALUE({expression})\n"
            f"MONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT_{index}'))\n"
            f"SNDPGMMSG MSG('BEGIN_{index}')\nSNDPGMMSG MSG(&{variable})\nSNDPGMMSG MSG('END_{index}')\n")


def observed(output, index):
    output = re.sub(r"(?m)^\[L400 SNDPGMMSG\] ", "", output)
    match = re.search(rf"BEGIN_{index}\n(.*?)\nEND_{index}", output, re.S)
    return match.group(1) if match else None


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
    report = {"result": "FAIL", "scope": "Native C backend, exact expression text and actual UID authenticated private runtime; no installed/platform/full qualification", "checks": [], "oracle_cases": [], "sources": {}, "commands": []}
    child = session = None

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def run(argv, success=True):
        result = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=50)
        report["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode, "stdout": result.stdout, "stderr": result.stderr})
        if (result.returncode == 0) != success:
            raise RuntimeError(report["commands"][-1])
        return result.stdout + result.stderr

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-cl-arithmetic-")))

            def compile_program(name, source):
                path, binary = directory / (name + ".clp"), directory / name
                path.write_text(source)
                report["sources"][name] = {"text": source, "sha256": hashlib.sha256(source.encode()).hexdigest()}
                run([binaries / "clc", "--input", path, "--output", binary])
                return binary

            pairs = [("0", "0.01"), ("-0", "0"), ("0", "-12.30"), ("9007199254740992.03", "0.01"), ("9" * 63, "1"), ("1", "8"), ("1", "3"), ("1.20", "0.030"), ("-1.20", "-0.030"), ("1e400", "1e-400"), ("9" * 1023, "1"), ("1e-1021", "1")]
            rng = random.Random(20261019)
            for _ in range(25):
                def number():
                    digits = "".join(str(rng.randrange(10)) for _ in range(rng.randrange(1, 65)))
                    split = rng.randrange(len(digits) + 1)
                    return rng.choice(["", "+", "-"]) + (digits[:split] or "0") + "." + (digits[split:] or "0") + f"e{rng.randrange(-30, 31)}"
                pairs.append((number(), number()))
            text = "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(2000) VALUE('kept')\n"
            for left, right in pairs:
                for operation in "+-*/":
                    index = len(report["oracle_cases"])
                    expected = evaluate(left, operation, right)
                    report["oracle_cases"].append({"left": left, "operation": operation, "right": right, "expected": expected})
                    text += "CHGVAR VAR(&A) VALUE('kept')\n" + assignment_case("A", f"{quote(left)} {operation} {quote(right)}", index)
            binary = compile_program("oracle", text + "ENDPGM\n")
            output = run([binary])
            for i, case in enumerate(report["oracle_cases"]):
                assert observed(output, i) == (case["expected"] if case["expected"] is not None else "kept"), (i, case, observed(output, i))
                assert output.count(f"[L400 SNDPGMMSG] CAUGHT_{i}\n") == int(case["expected"] is None), (i, case)
            check("148 native operations match Fraction including errors, exact text and unchanged target", len(report["oracle_cases"]) == 148)

            expressions = [("1 + 2 * 3", "7"), ("(1 + 2) * 3", "9"), ("5 - 3 - 1", "1"), ("100 / 2 / 5", "10"), ("- - + 1.200", "1.2"), ("- (1 + 2) * - 3", "9"), ("1.200 + 0", "1.2"), ("'  +001.200  ' + 0", "1.2"), ("0e1000000 + 0", "0"), ("bad + 1", None), ("NaN + 1", None), ("Infinity + 1", None), (quote("١.٢") + " + 0", None), ("1e1000000 + 0", None), ("1e-1000000 + 0", None), (quote("0" * 1024) + " + 0", None), ("(1e1022 + 1e-1021) - 1e1022", None)]
            text = "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(2000) VALUE('kept')\n"
            for i, (expression, _) in enumerate(expressions):
                text += "CHGVAR VAR(&A) VALUE('kept')\n" + assignment_case("A", expression, i)
            output = run([compile_program("grammar-values", text + "ENDPGM\n")])
            check("precedence/unary/canonical text and bounded invalid values keep CPF/target", all(observed(output, i) == (value if value is not None else "kept") and output.count(f"[L400 SNDPGMMSG] CAUGHT_{i}\n") == int(value is None) for i, (_, value) in enumerate(expressions)))

            destinations = [
                ("TYPE(*DEC) LEN(4 2)", "1.20", "1.200 + 0", "1.2"),
                ("TYPE(*DEC) LEN(4 2)", "1.20", "1 / 8", None),
                ("TYPE(*DEC) LEN(4 2)", "1.20", "100 + 0", None),
                ("TYPE(*INT) LEN(2)", "7", "32767 + 1", None),
                ("TYPE(*INT) LEN(2)", "7", "-32768 - 1", None),
                ("TYPE(*INT) LEN(8)", "7", "9223372036854775807 + 0", "9223372036854775807"),
                ("TYPE(*INT) LEN(8)", "7", "9223372036854775807 + 1", None),
                ("TYPE(*INT) LEN(4)", "7", "1 / 2", None),
                ("TYPE(*INT) LEN(4)", "7", "2 / 2", "1"),
                ("TYPE(*CHAR) LEN(1)", "X", "9 + 1", None),
                ("TYPE(*DEC) LEN(18 2)", "9007199254740992.02", "&V10 + 0.01", "9007199254740992.03"),
            ]
            text = "PGM\n"
            for i, (decl, previous, _, _) in enumerate(destinations):
                text += f"DCL VAR(&V{i}) {decl} VALUE({quote(previous)})\n"
            for i, (_, _, expression, _) in enumerate(destinations):
                text += assignment_case("V" + str(i), expression, i)
            output = run([compile_program("destinations", text + "ENDPGM\n")])
            check("all11 typed destinations validate canonical result atomically, including self-reference", all(observed(output, i) == (expected if expected is not None else previous) and output.count(f"[L400 SNDPGMMSG] CAUGHT_{i}\n") == int(expected is None) for i, (_, previous, _, expected) in enumerate(destinations)))
            source = "PGM PARM(&A)\nDCL VAR(&A) TYPE(*DEC) LEN(4 2) VALUE(1 / 0)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED_DEFAULT'))\nSNDPGMMSG MSG('BEGIN_0')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('END_0')\nENDPGM\n"
            binary = compile_program("default", source)
            output = run([binary, "1.20"])
            check("supplied argument preserves spelling and skips complete invalid default", observed(output, 0) == "1.20" and "HANDLED_DEFAULT" not in output)
            output = run([binary])
            check("absent invalid default is handled once without partially initializing target", observed(output, 0) == "" and output.count("[L400 SNDPGMMSG] HANDLED_DEFAULT\n") == 1)
            for command in ["DOWHILE", "DOUNTIL"]:
                condition = "&A *LT 3" if command == "DOWHILE" else "&A *GE 3"
                source = f"PGM\nDCL VAR(&A) TYPE(*INT) LEN(2) VALUE(0)\n{command} COND({condition})\nCHGVAR VAR(&A) VALUE(&A + 1)\nSNDPGMMSG MSG('ITERATION')\nENDDO\nENDPGM\n"
                check(command + " uses arithmetic counter for three exact iterations", run([compile_program(command, source)]).count("[L400 SNDPGMMSG] ITERATION\n") == 3)
            source = "PGM\nDCL VAR(&A) TYPE(*INT) LEN(2) VALUE(1)\nIF COND(1 *EQ 1) THEN(CHGVAR VAR(&A) VALUE(&A + 1))\nSNDPGMMSG MSG('error') MSGTYPE(*ESCAPE) MSGID(CPF2204)\nMONMSG MSGID(CPF2204) EXEC(CHGVAR VAR(&A) VALUE(&A + 1))\nSNDPGMMSG MSG('BEGIN_0')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('END_0')\nENDPGM\n"
            check("IF inline and MONMSG EXEC both evaluate arithmetic without losing original control", observed(run([compile_program("inline", source)]), 0) == "3")

            malformed = ["1 ** 2", "1 +", "1 2", "1 / * 2", "(MAX(1)) + 2", "(&MISSING + 1)", "1 *AND 2", "&A &OP 1", "- " * 33 + "1", "(" * 33 + "1" + ")" * 33, " + ".join(["1"] * 129)]
            for i, expression in enumerate(malformed):
                path, target = directory / f"bad{i}.clp", directory / f"bad{i}"
                source = f"PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(0)\nCHGVAR VAR(&A) VALUE({expression})\nENDPGM\n"
                path.write_text(source)
                target.write_bytes(b"PREVIOUS_ARTIFACT")
                report["sources"][path.name] = {"text": source, "sha256": hashlib.sha256(source.encode()).hexdigest()}
                output = run([binaries / "clc", "--input", path, "--output", target], False)
                check("invalid arithmetic grammar/symbol/limit preserves artifact: " + str(i), "CPF0006 line=3 column=1" in output and target.read_bytes() == b"PREVIOUS_ARTIFACT" and not Path(str(target) + ".o").exists())
            valid = ["(" * 32 + "1" + ")" * 32, "- " * 32 + "1", " + ".join(["1"] * 128)]
            source = "PGM\nDCL VAR(&A) TYPE(*INT) LEN(4)\n" + "".join(assignment_case("A", expression, i) for i, expression in enumerate(valid)) + "ENDPGM\n"
            output = run([compile_program("limits", source)])
            check("32 groups/32 unary signs/255 tokens execute within frontend limits", [observed(output, i) for i in range(3)] == ["1", "1", "128"])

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
                    child.wait(timeout=10)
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
                        time.sleep(0.01)
                assert session.info["uid"] == os.getuid()

            start()
            session.call("CRTSRCPF", "FILE(QGPL/MATHSRC)")
            session.call("CRTDTAARA", "DTAARA(QGPL/BALANCE)", "TYPE(*DEC)", "LEN(18 2)", "VALUE(9007199254740992.02)")
            session.call("CRTDTAARA", "DTAARA(QGPL/HANDLED)", "TYPE(*LGL)", "LEN(1)")

            def cataloged(member, program, source, success=True, replace=False):
                report["sources"][member] = {"text": source, "sha256": hashlib.sha256(source.encode()).hexdigest()}
                session.call("ADDPFM", "FILE(QGPL/MATHSRC)", f"MBR({member})", "SRCTYPE(CLP)")
                revision = session.call("L400SRC", "OP(READ)", "FILE(QGPL/MATHSRC)", f"MBR({member})", structured=True)["tables"][0]["rows"][0][1]
                session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/MATHSRC)", f"MBR({member})", f"CONTENT({quote(source)})", f"REVISION({revision})")
                return session.call("CRTCLPGM", f"PGM(QGPL/{program})", "SRCFILE(QGPL/MATHSRC)", f"SRCMBR({member})", *(["REPLACE(*YES)"] if replace else []), succeeds=success)

            def balance():
                return session.call("RTVDTAARA", "DTAARA(QGPL/BALANCE)")["message"]

            source = "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(18 2)\nRTVDTAARA DTAARA(QGPL/BALANCE) CLVAR(&A)\nCHGVAR VAR(&A) VALUE(&A + 0.01)\nCHGDTAARA DTAARA(QGPL/BALANCE) VALUE(&A)\nENDPGM\n"
            cataloged("BALANCE", "MATHBAL", source)
            called = session.call("CALL", "PGM(QGPL/MATHBAL)")
            check("SRC-compiled business calculation adds exact cent above2^53 in calling job", balance() == "9007199254740992.03" and called["session"]["job_id"] == session.info["job_id"])
            error_source = source.replace("&A + 0.01", "&A / 0")
            cataloged("ERROR", "MATHBAD", error_source)
            failed = session.call("CALL", "PGM(QGPL/MATHBAD)", succeeds=False)
            check("division failure preserves CPF0006 and prevents later durable write", failed["code"] == "CPF0006" and balance() == "9007199254740992.03")
            caller = "PGM\nCALL PGM(QGPL/MATHBAD)\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nENDPGM\n"
            cataloged("CALLER", "MATHCALL", caller)
            session.call("CALL", "PGM(QGPL/MATHCALL)")
            check("caller MONMSG handles original arithmetic CPF without replay or balance write", balance() == "9007199254740992.03" and session.call("RTVDTAARA", "DTAARA(QGPL/HANDLED)")["message"] == "1")
            path = root / "QGPL/MATHBAL"
            identity, checksum = os.getxattr(path, "user.l400.id"), hashlib.sha256(path.read_bytes()).hexdigest()
            failed = cataloged("INVALID", "MATHBAL", source.replace("&A + 0.01", "1 ** 2"), False, True)
            check("invalid expression replacement wraps located CPF0006 and preserves ELF/ID", failed["code"] == "CPF0001" and "CPF0006 line=4 column=1" in failed["message"] and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum and balance() == "9007199254740992.03")
            session.call("CALL", "PGM(QGPL/MATHBAL)")
            check("previous arithmetic generation remains callable after rejected source", balance() == "9007199254740992.04")
            stop()
            start()
            called = session.call("CALL", "PGM(QGPL/MATHBAL)")
            check("private runtime restart preserves exact arithmetic, prior ELF/ID and caller job", balance() == "9007199254740992.05" and called["session"]["job_id"] == session.info["job_id"] and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum)
            stop()
            report["runtime_log"] = log.read_text(errors="replace")
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
