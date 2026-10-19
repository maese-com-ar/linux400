#!/usr/bin/env python3
"""Actual CL numeric decisions against an independent Decimal oracle and runtime."""
import argparse
from contextlib import ExitStack
from decimal import Decimal
import hashlib
import json
import os
import operator
from pathlib import Path
import random
import subprocess
import tempfile
import time

from test_runtime_database import Session


def matrix():
    pairs = [("9007199254740992.03", "9007199254740992.02"), ("1.00", "1"), ("-0.000", "+0"), ("-2", "-1"), ("1e400", "9e399"), ("-1e-400", "0"), (".5", "0.5000"), ("1.", "1.00"), ("  +00012.30  ", "12.3"), ("1e1000000", "9e999999"), ("1e-1000000", "0"), ("-" + "9" * 256, "-" + "8" * 256)]
    rng = random.Random(20261018)
    for _ in range(88):
        def value():
            digits = "".join(str(rng.randrange(10)) for _ in range(rng.randrange(1, 70)))
            point = rng.randrange(len(digits) + 1)
            return rng.choice(["", "+", "-"]) + (digits[:point] or "0") + "." + (digits[point:] or "0") + f"e{rng.randrange(-600, 601)}"
        pairs.append((value(), value()))
    statements = ["PGM", "DCL VAR(&A) TYPE(*DEC) VALUE(0)", "DCL VAR(&B) TYPE(*DEC) VALUE(0)", "DCL VAR(&FLAG) TYPE(*CHAR) LEN(1) VALUE(0)"]
    expected = []
    for left, right in pairs:
        statements += [f"CHGVAR VAR(&A) VALUE('{left}')", f"CHGVAR VAR(&B) VALUE('{right}')"]
        a, b = Decimal(left), Decimal(right)
        results = {"*EQ": a == b, "*NE": a != b, "*GT": a > b, "*LT": a < b, "*GE": a >= b, "*LE": a <= b}
        for operation, result in results.items():
            expected.append({"left": left, "right": right, "operator": operation, "expected": result})
            statements += ["CHGVAR VAR(&FLAG) VALUE(0)",
                           f"IF COND(&A {operation} &B) THEN(CHGVAR VAR(&FLAG) VALUE(1))",
                           f"IF COND(&FLAG *NE '{int(result)}') THEN(SNDPGMMSG MSG('ORACLE_{len(expected)}') MSGTYPE(*ESCAPE))"]
    statements += ["SNDPGMMSG MSG('NUMERIC_ORACLE_OK')", "ENDPGM"]
    return "\n".join(statements) + "\n", expected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence; use a new path")
    binaries = args.bin_dir.resolve()
    environment = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY="1", L400_LIB_PATH=str(binaries))
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        environment.pop(key, None)
    report = {"result": "failed", "scope": "CL C backend stored numeric operands and control flow; synthetic standalone and authenticated CALL, no general numeric ABI or installed/full claim", "uid": os.getuid(), "checks": [], "commands": []}
    child = session = None

    def check(label, valid):
        if not valid:
            raise AssertionError(label)
        report["checks"].append(label)
        print("PASS", label, flush=True)

    def run(argv, env=environment, succeeds=True):
        result = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=40)
        report["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode, "stdout": result.stdout[-8192:], "stderr": result.stderr[-8192:]})
        if (result.returncode == 0) != succeeds:
            raise RuntimeError(report["commands"][-1])
        return result

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="linux400-cl-numeric-")))

            def compile(name, source, output=None, env=environment):
                path, binary = directory / (name + ".clp"), output or directory / name
                path.write_text(source)
                run([binaries / "clc", "--input", path, "--output", binary], env)
                return binary

            source, expected = matrix()
            report["oracle_cases"] = expected
            result = run([compile("oracle", source)])
            check("all600 comparisons match Python Decimal, including63+digits and extreme finite exponents", len(expected) == 600 and "NUMERIC_ORACLE_OK" in result.stdout)
            aliases = [("EQ", ["*EQ", "EQ", "="], operator.eq, 0, 1),
                       ("NE", ["*NE", "NE", "<>"], operator.ne, 1, 0),
                       ("GT", ["*GT", "GT", ">"], operator.gt, 1, 0),
                       ("LT", ["*LT", "LT", "<"], operator.lt, -1, 0),
                       ("GE", ["*GE", "GE", ">="], operator.ge, 0, -1),
                       ("LE", ["*LE", "LE", "<="], operator.le, 0, 1)]
            statements = ["PGM", "DCL VAR(&A) TYPE(*DEC)", "DCL VAR(&B) TYPE(*DEC)", "DCL VAR(&C) TYPE(*CHAR)", "DCL VAR(&D) TYPE(*CHAR)", "DCL VAR(&FLAG) TYPE(*CHAR)"]
            report["relational_alias_cases"] = []
            loops = ["PGM", "DCL VAR(&A) TYPE(*DEC)"]
            report["relational_loop_cases"] = []
            for family, spellings, comparison, true_value, false_value in aliases:
                for spelling in spellings:
                    for numeric, values in [(True, [(1, 1), (1, 2), (2, 1)]), (False, [("a", "a"), ("10", "2"), ("2", "10")])]:
                        left, right = ("A", "B") if numeric else ("C", "D")
                        for a, b in values:
                            truth = comparison(a, b)
                            statements += [f"CHGVAR VAR(&{left}) VALUE('{a}')", f"CHGVAR VAR(&{right}) VALUE('{b}')", "CHGVAR VAR(&FLAG) VALUE(0)", f"IF COND(&{left} {spelling} &{right}) THEN(CHGVAR VAR(&FLAG) VALUE(1))", f"IF COND(&FLAG *NE '{int(truth)}') THEN(SNDPGMMSG MSG('BAD_ALIAS') MSGTYPE(*ESCAPE))"]
                            report["relational_alias_cases"].append({"operator": spelling, "numeric": numeric, "left": a, "right": b, "expected": truth})
                    for command, start, finish in [("DOWHILE", true_value, false_value), ("DOUNTIL", false_value, true_value)]:
                        loops += [f"CHGVAR VAR(&A) VALUE({start})", f"{command} COND(&A {spelling} 0)", f"CHGVAR VAR(&A) VALUE({finish})", "ENDDO", f"IF COND(&A *NE {finish}) THEN(SNDPGMMSG MSG('BAD_ALIAS_LOOP') MSGTYPE(*ESCAPE))"]
                        report["relational_loop_cases"].append({"command": command, "operator": spelling, "start": start, "finish": finish})
            statements += ["SNDPGMMSG MSG('ALIASES_OK')", "ENDPGM"]
            loops += ["SNDPGMMSG MSG('LOOPS_OK')", "ENDPGM"]
            check("all18 relational spellings retain108 numeric and lexical truth values", len(report["relational_alias_cases"]) == 108 and "ALIASES_OK" in run([compile("aliases", "\n".join(statements) + "\n")]).stdout)
            check("all18 spellings retain36 terminating WHILE and UNTIL paths", len(report["relational_loop_cases"]) == 36 and "LOOPS_OK" in run([compile("alias-loops", "\n".join(loops) + "\n")]).stdout)
            for command in ["IF", "DOWHILE", "DOUNTIL"]:
                for spelling in ["*BOGUS", "*AND", "!=", "==", "&EQ", "'bogus'"]:
                    tail = " THEN(DO)" if command == "IF" else ""
                    source = f"PGM\nDCL VAR(&EQ) TYPE(*CHAR) VALUE('*NE')\n{command} COND(1 {spelling} 1){tail}\nSNDPGMMSG MSG('UNSUPPORTED_BODY')\nENDDO\nENDPGM\n"
                    name = f"invalid-operator-{len(report['checks'])}"
                    path, output = directory / (name + ".clp"), directory / name
                    path.write_text(source)
                    output.write_bytes(b"PREVIOUS_ARTIFACT")
                    failed = run([binaries / "clc", "--input", path, "--output", output], succeeds=False)
                    diagnostic = failed.stdout + failed.stderr
                    check(command + " rejects relational operator before replacing artifact: " + spelling, "CPF0006 line=3 column=1" in diagnostic and "operator" in diagnostic and output.read_bytes() == b"PREVIOUS_ARTIFACT" and not Path(str(output) + ".tmp.c").exists())
            char = "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE(2)\nIF COND(&A *LT '10') THEN(SNDPGMMSG MSG('BAD_CHAR') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&A) VALUE('01')\nIF COND(&A *EQ '1') THEN(SNDPGMMSG MSG('BAD_CHAR_EQ') MSGTYPE(*ESCAPE))\nENDPGM\n"
            check("explicit CHAR operands retain lexical order and equality", run([compile("character", char)]).returncode == 0)
            for kind, initial, target in [("DOWHILE", "1", "0"), ("DOUNTIL", "0", "1")]:
                source = f"PGM\nDCL VAR(&A) TYPE(*DEC) VALUE({initial})\n{kind} COND(&A *EQ 1)\nCHGVAR VAR(&A) VALUE({target})\nENDDO\nIF COND(&A *NE {target}) THEN(SNDPGMMSG MSG('BAD_LOOP') MSGTYPE(*ESCAPE))\nENDPGM\n"
                check(kind + " reevaluates exact conditions", run([compile(kind, source)]).returncode == 0)
            for index, bad in enumerate(["bad", "", "NaN", "Infinity", "1x", "1e1000001", "1e-1000001", "1e", "--1"]):
                source = f"PGM\nDCL VAR(&A) TYPE(*DEC) VALUE('{bad}')\nIF COND(&A *EQ 0) THEN(DO)\nSNDPGMMSG MSG('BAD_THEN')\nELSE\nSNDPGMMSG MSG('BAD_ELSE')\nENDDO\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nSNDPGMMSG MSG('AFTER')\nENDPGM\n"
                output = run([compile("invalid" + str(index), source)]).stdout
                check("invalid numeric value skips both branches and invokes MONMSG once: " + repr(bad), output.count("HANDLED") == 1 and "BAD_" not in output and "AFTER" in output)
            for kind in ["DOWHILE", "DOUNTIL"]:
                source = f"PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(bad)\n{kind} COND(&A *EQ 0)\nSNDPGMMSG MSG('BAD_BODY')\nENDDO\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nENDPGM\n"
                output = run([compile(kind + "-invalid", source)]).stdout
                check(kind + " invalid condition never enters or retries the body", output.count("HANDLED") == 1 and "BAD_BODY" not in output)

            root, endpoint, log_path = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)
            toolchain = directory / "toolchain.json"
            toolchain.write_text(json.dumps({"library_directory": str(binaries), "cl": str(binaries / "clc")}))
            toolchain.chmod(0o600)
            runtime_arguments = [str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(toolchain)]
            with log_path.open("w") as log:
                child = subprocess.Popen(runtime_arguments, env=environment, stdout=log, stderr=log)
            def close_runtime():
                nonlocal session, child
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    child.wait(timeout=10)
                    child = None
            cleanup.callback(close_runtime)
            deadline = time.monotonic() + 10
            while True:
                if child.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError(log_path.read_text())
                try:
                    session = Session(endpoint)
                    break
                except (FileNotFoundError, ConnectionRefusedError):
                    time.sleep(0.01)
            check("authenticated runtime uses current real UID", session.info["uid"] == os.getuid())
            session.call("CRTDTAARA", "DTAARA(QGPL/NUMAMT)", "TYPE(*DEC)", "LEN(18 2)", "VALUE(9007199254740992.03)")
            session.call("CRTDTAARA", "DTAARA(QGPL/NUMFLAG)", "TYPE(*LGL)", "LEN(1)")
            env = dict(environment, L400_ROOT=str(root), L400_TOOLCHAIN_ARTIFACT_ONLY="0")
            source = "PGM\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(32)\nDCL VAR(&AMOUNT) TYPE(*DEC) VALUE(0)\nRTVDTAARA DTAARA(QGPL/NUMAMT) CLVAR(&TEXT)\nCHGVAR VAR(&AMOUNT) VALUE(&TEXT)\nIF COND(&AMOUNT *LE 9007199254740992.02) THEN(SNDPGMMSG MSG('BAD_AMOUNT') MSGTYPE(*ESCAPE))\nIF COND(&AMOUNT *NE 9007199254740992.030) THEN(SNDPGMMSG MSG('BAD_EQUAL') MSGTYPE(*ESCAPE))\nCHGDTAARA DTAARA(QGPL/NUMFLAG) VALUE(1)\nENDPGM\n"
            compile("business", source, root / "QGPL/NUMOK", env)
            called = session.call("CALL", "PGM(QGPL/NUMOK)")
            check("cataloged CL reads exact decimal area chooses correct branch and writes flag in caller job", called["session"]["job_id"] == session.info["job_id"] and session.call("RTVDTAARA", "DTAARA(QGPL/NUMFLAG)")["message"] == "1")
            session.call("CHGDTAARA", "DTAARA(QGPL/NUMFLAG)", "VALUE(0)")
            source = "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(bad)\nIF COND(&A *EQ 0) THEN(CHGDTAARA DTAARA(QGPL/NUMFLAG) VALUE(1))\nCHGDTAARA DTAARA(QGPL/NUMFLAG) VALUE(1)\nENDPGM\n"
            compile("uncaught", source, root / "QGPL/NUMBAD", env)
            failed = session.call("CALL", "PGM(QGPL/NUMBAD)", succeeds=False)
            check("uncaught numeric CPF0006 propagates from CALL without branch or later write", failed["code"] == "CPF0006" and session.call("RTVDTAARA", "DTAARA(QGPL/NUMFLAG)")["message"] == "0")
            source = source.replace("CHGDTAARA DTAARA(QGPL/NUMFLAG) VALUE(1)\nENDPGM", "MONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/NUMFLAG) VALUE(1))\nENDPGM")
            compile("monitored", source, root / "QGPL/NUMMON", env)
            session.call("CALL", "PGM(QGPL/NUMMON)")
            check("local numeric-condition monitor handles one error and performs only its requested write", session.call("RTVDTAARA", "DTAARA(QGPL/NUMFLAG)")["message"] == "1")

            session.call("CRTSRCPF", "FILE(QGPL/CONDSRC)")
            session.call("ADDPFM", "FILE(QGPL/CONDSRC)", "MBR(SAFE)", "SRCTYPE(CLP)")
            def save_source(text):
                revision = session.call("L400SRC", "OP(READ)", "FILE(QGPL/CONDSRC)", "MBR(SAFE)", structured=True)["tables"][0]["rows"][0][1]
                quoted = "'" + text.replace("'", "''") + "'"
                session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/CONDSRC)", "MBR(SAFE)", f"CONTENT({quoted})", f"REVISION({revision})")
            good = "PGM\nIF COND(1 *EQ 1) THEN(CHGDTAARA DTAARA(QGPL/NUMFLAG) VALUE(1))\nENDPGM\n"
            save_source(good)
            session.call("CRTCLPGM", "PGM(QGPL/CONDSAFE)", "SRCFILE(QGPL/CONDSRC)", "SRCMBR(SAFE)")
            previous = root / "QGPL/CONDSAFE"
            identity, checksum = os.getxattr(previous, "user.l400.id"), hashlib.sha256(previous.read_bytes()).hexdigest()
            session.call("CHGDTAARA", "DTAARA(QGPL/NUMFLAG)", "VALUE(0)")
            called = session.call("CALL", "PGM(QGPL/CONDSAFE)")
            check("known condition compiles from SRC and CALL retains caller job", called["session"]["job_id"] == session.info["job_id"] and session.call("RTVDTAARA", "DTAARA(QGPL/NUMFLAG)")["message"] == "1")
            for command, spelling in [("IF", "*BOGUS"), ("DOWHILE", "*BOGUS"), ("DOUNTIL", "*BOGUS"), ("IF", "&EQ")]:
                tail = " THEN(DO)" if command == "IF" else ""
                bad = f"PGM\nDCL VAR(&EQ) TYPE(*CHAR) VALUE('*NE')\n{command} COND(1 {spelling} 1){tail}\nCHGDTAARA DTAARA(QGPL/NUMFLAG) VALUE(1)\nENDDO\nENDPGM\n"
                save_source(bad)
                session.call("CHGDTAARA", "DTAARA(QGPL/NUMFLAG)", "VALUE(0)")
                failed = session.call("CRTCLPGM", "PGM(QGPL/CONDSAFE)", "SRCFILE(QGPL/CONDSRC)", "SRCMBR(SAFE)", "REPLACE(*YES)", succeeds=False)
                check("service rejects invalid " + command + " " + spelling + " with located diagnostic and unchanged program", "CPF0006 line=3 column=1" in failed["message"] and hashlib.sha256(previous.read_bytes()).hexdigest() == checksum and os.getxattr(previous, "user.l400.id") == identity and session.call("RTVDTAARA", "DTAARA(QGPL/NUMFLAG)")["message"] == "0")
                session.call("CALL", "PGM(QGPL/CONDSAFE)")
                check("previous generation remains callable after failed " + command + " " + spelling, session.call("RTVDTAARA", "DTAARA(QGPL/NUMFLAG)")["message"] == "1")
            close_runtime()
            with log_path.open("a") as log:
                child = subprocess.Popen(runtime_arguments, env=environment, stdout=log, stderr=log)
            deadline = time.monotonic() + 10
            while True:
                if child.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError(log_path.read_text())
                try:
                    session = Session(endpoint)
                    break
                except (FileNotFoundError, ConnectionRefusedError):
                    time.sleep(0.01)
            session.call("CHGDTAARA", "DTAARA(QGPL/NUMFLAG)", "VALUE(0)")
            session.call("CALL", "PGM(QGPL/CONDSAFE)")
            check("runtime restart preserves the prior compiled generation despite invalid newer SRC", hashlib.sha256(previous.read_bytes()).hexdigest() == checksum and session.call("RTVDTAARA", "DTAARA(QGPL/NUMFLAG)")["message"] == "1")
            report["sources_sha256"] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in directory.glob("*.clp")}
            report["result"] = "passed"
    except Exception as error:
        report["error"] = repr(error)
        raise
    finally:
        if session:
            session.close()
        if child:
            child.terminate()
            child.wait(timeout=10)
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
