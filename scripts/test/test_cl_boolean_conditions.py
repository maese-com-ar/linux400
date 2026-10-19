#!/usr/bin/env python3
"""Native logical CL conditions, short circuit, CPF, source service and restart."""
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
    report = {"result": "FAIL", "scope": "Native C backend, actual libl400 and UID private synthetic runtime; no LLVM/ISO/foreign UID/platform qualification", "checks": [], "truth_decisions": [], "sources": {}, "commands": []}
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
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-cl-boolean-")))

            def compile_program(name, text):
                source, binary = directory / (name + ".clp"), directory / name
                source.write_text(text)
                report["sources"][name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                run([binaries / "clc", "--input", source, "--output", binary])
                return binary

            expressions = [
                ("&A *EQ 1 *AND &B *EQ 1", lambda a, b, c: a and b),
                ("&A *EQ 1 *OR &B *EQ 1", lambda a, b, c: a or b),
                ("*NOT &A *EQ 1", lambda a, b, c: not a),
                ("&A *EQ 1 *OR &B *EQ 1 *AND &C *EQ 1", lambda a, b, c: a or (b and c)),
                ("(&A *EQ 1 *OR &B *EQ 1) *AND &C *EQ 1", lambda a, b, c: (a or b) and c),
                ("*NOT (&A *EQ 1 *OR (&B *EQ 1 *AND &C *EQ 1))", lambda a, b, c: not (a or (b and c))),
                ("*NOT *NOT &A *EQ 1", lambda a, b, c: a),
                ("*NOT &A *EQ 1 *AND &B *EQ 1", lambda a, b, c: (not a) and b),
                ("&A *EQ 1 *AND (&B *EQ 1 *OR &C *EQ 1)", lambda a, b, c: a and (b or c)),
                ("(&A *EQ 1) *AND *NOT (&B *EQ 1 *OR &C *EQ 1)", lambda a, b, c: a and not (b or c)),
                ("&A 'eq' 1 *OR &B <> 0 *AND &C GE 1", lambda a, b, c: a or (b and c)),
                ("*not (&A *eq 1 *or &B *eq 1) *and &C *eq 1", lambda a, b, c: not (a or b) and c),
                ("'José''s 東京  ' *EQ 'José''s 東京  ' *AND &A *EQ 1", lambda a, b, c: a),
                ("&N *GT 9007199254740992.02 *AND &B *EQ 1", lambda a, b, c: b),
                ("&E *GT 9e399 *OR &C *EQ 1", lambda a, b, c: True),
                ("'*AND' *EQ '*AND' *AND '*NOT' *NE '*OR' *AND &C *EQ 1", lambda a, b, c: c),
            ]
            text = "PGM PARM(&A &B &C)\n" + "".join(f"DCL VAR(&{name}) TYPE(*INT) LEN(2)\n" for name in "ABC")
            text += "DCL VAR(&N) TYPE(*DEC) LEN(18 2) VALUE(9007199254740992.03)\nDCL VAR(&E) TYPE(*DEC) VALUE(1e400)\n"
            text += "".join(decision(expression, str(i)) for i, (expression, _) in enumerate(expressions)) + "ENDPGM\n"
            binary = compile_program("truth", text)
            for values in itertools.product([False, True], repeat=3):
                output = run([binary, *map(int, values)])
                for i, (expression, oracle) in enumerate(expressions):
                    expected = bool(oracle(*values))
                    report["truth_decisions"].append({"expression": expression, "values": list(values), "expected": expected})
                    assert output.count(f"[L400 SNDPGMMSG] {'TRUE' if expected else 'FALSE'}_{i}\n") == 1
                    assert f"[L400 SNDPGMMSG] {'FALSE' if expected else 'TRUE'}_{i}\n" not in output
            check("128 decisions match independent Python truth/precedence oracle", len(report["truth_decisions"]) == 128)

            short = [
                ("1 *EQ 0 *AND &BAD *GT 0", False),
                ("1 *EQ 1 *OR &BAD *GT 0", True),
                ("*NOT (1 *EQ 0 *AND &BAD *GT 0)", True),
                ("(1 *EQ 1 *OR &BAD *GT 0) *AND 2 *EQ 2", True),
                ("&BAD *GT 0 *OR 1 *EQ 1", None),
                ("1 *EQ 0 *OR &BAD *GT 0", None),
                ("1 *EQ 1 *AND &BAD *GT 0", None),
                ("*NOT (&BAD *GT 0)", None),
                ("*NOT *NOT (&BAD *GT 0)", None),
                ("(*NOT (&BAD *GT 0)) *OR 1 *EQ 1", None),
                ("(&BAD *GT 0) *OR (&BAD *GT 1)", None),
            ]
            text = "PGM\nDCL VAR(&BAD) TYPE(*DEC) VALUE(bad)\n"
            for i, (condition, _) in enumerate(short):
                text += decision(condition, str(i)) + f"MONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT_{i}'))\nSNDPGMMSG MSG('DONE_{i}')\n"
            binary = compile_program("short", text + "ENDPGM\n")
            output = run([binary])
            for i, (condition, expected) in enumerate(short):
                check("short-circuit/CPF: " + condition, output.count(f"[L400 SNDPGMMSG] CAUGHT_{i}\n") == int(expected is None)
                      and output.count(f"[L400 SNDPGMMSG] TRUE_{i}\n") == int(expected is True)
                      and output.count(f"[L400 SNDPGMMSG] FALSE_{i}\n") == int(expected is False)
                      and output.count(f"[L400 SNDPGMMSG] DONE_{i}\n") == 1)
            for command, condition in [("DOWHILE", "&FLAG *EQ 0 *AND (1 *EQ 1)"), ("DOUNTIL", "&FLAG *EQ 1 *OR 0 *EQ 1")]:
                text = f"PGM\nDCL VAR(&FLAG) TYPE(*INT) LEN(2) VALUE(0)\n{command} COND({condition})\nSNDPGMMSG MSG('ITERATION')\nCHGVAR VAR(&FLAG) VALUE(1)\nENDDO\nENDPGM\n"
                check(command + " composed pre-test exits after one iteration", run([compile_program(command, text)]).count("[L400 SNDPGMMSG] ITERATION\n") == 1)
                text = f"PGM\nDCL VAR(&BAD) TYPE(*DEC) VALUE(bad)\n{command} COND(*NOT (&BAD *EQ 0) *OR 1 *EQ 1)\nSNDPGMMSG MSG('BAD_BODY')\nENDDO\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT'))\nENDPGM\n"
                output = run([compile_program(command + "bad", text)])
                check(command + " preserves numeric error before body despite NOT/OR", "BAD_BODY" not in output and output.count("[L400 SNDPGMMSG] CAUGHT\n") == 1)

            malformed = ["", "*NOT", "*AND 1 *EQ 1", "1 *EQ 1 *OR", "1 *EQ *AND", "(1 *EQ 1) *EQ 1", "1 *EQ 1 *XOR 1 *EQ 1", "1 *EQ 1 AND 2 *EQ 2", "1 *EQ 1 2 *EQ 2", "(1 *EQ 1) *OR (&MISSING *EQ 1)", "(1 *EQ 1) *AND &DYNAMIC", "(" * 33 + "1 *EQ 1" + ")" * 33, "*NOT " * 33 + "1 *EQ 1", "*NOT " * 17 + "(" * 16 + "1 *EQ 1" + ")" * 16, " *AND ".join(["1 *EQ 1"] * 65)]
            for i, condition in enumerate(malformed):
                source, target = directory / f"bad{i}.clp", directory / f"bad{i}"
                text = "PGM\n" + decision(condition, "BAD") + "ENDPGM\n"
                source.write_text(text)
                target.write_bytes(b"PREVIOUS_ARTIFACT")
                report["sources"][source.name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                output = run([binaries / "clc", "--input", source, "--output", target], False)
                check("invalid grammar/symbol/limit preserves artifact: " + str(i), "CPF0006 line=2 column=1" in output and target.read_bytes() == b"PREVIOUS_ARTIFACT" and not Path(str(target) + ".o").exists())
            positive = ["(" * 32 + "1 *EQ 1" + ")" * 32, "*NOT " * 32 + "1 *EQ 1", "*NOT " * 16 + "(" * 16 + "1 *EQ 1" + ")" * 16, " *AND ".join(["1 *EQ 1"] * 64)]
            binary = compile_program("limits", "PGM\n" + "".join(decision(c, str(i)) for i, c in enumerate(positive)) + "ENDPGM\n")
            output = run([binary])
            check("all four exact nesting/token boundaries execute successfully", all(f"[L400 SNDPGMMSG] TRUE_{i}\n" in output for i in range(4)))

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
            session.call("CRTSRCPF", "FILE(QGPL/BOOLSRC)")
            for name in ["BODY", "HANDLED"]:
                session.call("CRTDTAARA", f"DTAARA(QGPL/{name})", "TYPE(*LGL)", "LEN(1)")

            def flag(name):
                return session.call("RTVDTAARA", f"DTAARA(QGPL/{name})")["message"]

            def cataloged(member, program, text, success=True, replace=False):
                session.call("ADDPFM", "FILE(QGPL/BOOLSRC)", f"MBR({member})", "SRCTYPE(CLP)")
                revision = session.call("L400SRC", "OP(READ)", "FILE(QGPL/BOOLSRC)", f"MBR({member})", structured=True)["tables"][0]["rows"][0][1]
                session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/BOOLSRC)", f"MBR({member})", f"CONTENT({quote(text)})", f"REVISION({revision})")
                report["sources"][member] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                return session.call("CRTCLPGM", f"PGM(QGPL/{program})", "SRCFILE(QGPL/BOOLSRC)", f"SRCMBR({member})", *(["REPLACE(*YES)"] if replace else []), succeeds=success)

            text = "PGM PARM(&A)\nDCL VAR(&A) TYPE(*INT) LEN(2)\nDCL VAR(&BAD) TYPE(*DEC) VALUE(bad)\nIF COND(&A *EQ 1 *OR (*NOT (&BAD *EQ 0))) THEN(CHGDTAARA DTAARA(QGPL/BODY) VALUE(1))\nENDPGM\n"
            cataloged("GOOD", "BOOLGOOD", text)
            called = session.call("CALL", "PGM(QGPL/BOOLGOOD)", "PARM(1)")
            check("SRC-compiled CALL short-circuits in original authenticated job", flag("BODY") == "1" and called["session"]["job_id"] == session.info["job_id"])
            session.call("CHGDTAARA", "DTAARA(QGPL/BODY)", "VALUE(0)")
            failed = session.call("CALL", "PGM(QGPL/BOOLGOOD)", "PARM(0)", succeeds=False)
            check("executed invalid comparison propagates CPF0006 before data effect", failed["code"] == "CPF0006" and flag("BODY") == "0")
            text = "PGM\nCALL PGM(QGPL/BOOLGOOD) PARM(0)\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nENDPGM\n"
            cataloged("CALLER", "BOOLCALLER", text)
            session.call("CALL", "PGM(QGPL/BOOLCALLER)")
            check("caller monitor observes original logical comparison error", flag("BODY") == "0" and flag("HANDLED") == "1")
            path = root / "QGPL/BOOLGOOD"
            identity, checksum = os.getxattr(path, "user.l400.id"), hashlib.sha256(path.read_bytes()).hexdigest()
            failed = cataloged("INVALID", "BOOLGOOD", "PGM\nIF COND((1 *EQ 1) *OR) THEN(CHGDTAARA DTAARA(QGPL/BODY) VALUE(1))\nENDPGM\n", False, True)
            check("invalid composition replacement wraps CPF0006 and preserves ELF/ID", failed["code"] == "CPF0001" and "CPF0006 line=2 column=1" in failed["message"] and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum and flag("BODY") == "0")
            stop()
            start()
            called = session.call("CALL", "PGM(QGPL/BOOLGOOD)", "PARM(1)")
            check("runtime restart retains prior compiled logical semantics and identity", flag("BODY") == "1" and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum and called["session"]["job_id"] == session.info["job_id"])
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
