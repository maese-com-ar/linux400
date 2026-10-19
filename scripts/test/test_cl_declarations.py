#!/usr/bin/env python3
"""Execute the 104 v0.1 CL declaration cases with native code and a private runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import threading
import time

from test_runtime_database import Session


def quote(text):
    return "'" + text.replace("'", "''") + "'"


def descriptor(text):
    if text.startswith("CHAR("):
        return "TYPE(*CHAR) LEN(" + text[5:]
    if text.startswith("INT("):
        return "TYPE(*INT) LEN(" + text[4:]
    if text.startswith("DEC("):
        return "TYPE(*DEC) LEN(" + text[4:].replace(",", " ")
    raise ValueError(text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--arithmetic", action="store_true", help="Apply explicit v0.2 S06 amendment: supported addition now succeeds")
    parser.add_argument("--logical", action="store_true", help="Apply explicit v0.3 S08 amendment: scalar LGL default0 succeeds")
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence; choose a new path")
    catalog_path = Path(__file__).with_name("fixtures") / "cl_declarations_v01.json"
    catalog = json.loads(catalog_path.read_text())
    cases = {c["id"]: c for c in catalog["cases"]}
    binaries = args.bin_dir.resolve()
    env = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY="1", L400_LIB_PATH=str(binaries))
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {
        "result": "FAIL", "uid": os.getuid(),
        "scope": "Native C backend, real libl400, actual UID authenticated private runtime; synthetic fixtures. No ISO, installed system, ARM64, foreign UID, PostgreSQL, disk or reboot qualification.",
        "catalog_sha256": hashlib.sha256(catalog_path.read_bytes()).hexdigest(),
        "cases": {name: {"status": "NO_EJECUTADO", "observations": []} for name in cases},
        "commands": [], "sources": {},
        "logical_amendment": {"version": "0.3-S08", "case": "S08", "expected": "DCL TYPE(*LGL) default0 succeeds; original v0.1 catalog retained"} if args.logical else None,
        "amendment": {"version": "0.2-S06", "case": "S06", "expected": "VALUE(&A + 1) succeeds, yielding1 from initial0; historical v0.1 rejection retained in original catalog"} if args.arithmetic else None,
    }
    child = session = None
    current_case = None

    def check(name, label, valid, **details):
        nonlocal current_case
        current_case = name
        row = {"check": label, "status": "PASS" if valid else "FAIL", **details}
        report["cases"][name]["observations"].append(row)
        report["cases"][name]["status"] = "PASS" if valid else "FAIL"
        if not valid:
            raise AssertionError(name + ": " + label)
        print("PASS", name, label, flush=True)

    def run(argv, success=True, override=None, timeout=45):
        raw_argv = [os.fsencode(a) for a in argv]
        result = subprocess.run(raw_argv, env=override or env, capture_output=True, timeout=timeout)
        entry = {"argv": [os.fsdecode(a) for a in raw_argv], "exit": result.returncode,
                 "stdout": result.stdout.decode(errors="replace"), "stderr": result.stderr.decode(errors="replace")}
        report["commands"].append(entry)
        if success is not None and (result.returncode == 0) != success:
            raise RuntimeError(entry)
        return entry

    try:
        with tempfile.TemporaryDirectory(prefix="l400-declarations-") as temporary:
            directory = Path(temporary)
            serial = 0

            def compile_program(name, text):
                nonlocal serial, current_case
                current_case = name
                serial += 1
                source = directory / (name + str(serial) + ".clp")
                binary = source.with_suffix("")
                source.write_text(text)
                report["sources"][source.name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                run([binaries / "clc", "--input", source, "--output", binary])
                return binary

            def native(name, text, arguments=(), success=True):
                binary = compile_program(name, text)
                try:
                    return run([binary, *arguments], success)
                finally:
                    # Closed synthetic artifacts are regenerable from report["sources"].
                    for artifact in [binary, binary.with_suffix(".clp"), Path(str(binary) + ".o"), Path(str(binary) + ".o.tmp.c")]:
                        artifact.unlink(missing_ok=True)

            def value_program(decl, initial, statement):
                return ("PGM\nDCL VAR(&A) " + decl + " VALUE(" + quote(initial) + ")\n" + statement +
                        "\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED_TYPE'))\n"
                        "SNDPGMMSG MSG('VALUE_BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('VALUE_END')\nENDPGM\n")

            def output_value(output):
                output = re.sub(r"(?m)^\[L400 SNDPGMMSG\] ", "", output)
                found = re.search(r"VALUE_BEGIN\n(.*?)\nVALUE_END", output, re.S)
                return found.group(1) if found else None

            def scalar(name, decl, value, previous, reject=False, statement=None):
                result = native(name, value_program(decl, previous, statement or "CHGVAR VAR(&A) VALUE(" + quote(value) + ")"))
                check(name, "whole assignment and CPF0006 monitor preserve exact bytes", output_value(result["stdout"]) == (previous if reject else value) and result["stdout"].count("HANDLED_TYPE") == int(reject))

            def invalid(name, fragment, line=2):
                source, target = directory / (name + ".clp"), directory / (name + "-previous")
                text = "PGM\n" + fragment + "\nENDPGM\n"
                source.write_text(text)
                report["sources"][source.name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                target.write_bytes(b"PREVIOUS_ARTIFACT")
                result = run([binaries / "clc", "--input", source, "--output", target], False)
                diagnostic = result["stdout"] + result["stderr"]
                check(name, "located CPF0006 before C/object/previous artifact replacement",
                      f"CPF0006 line={line} column=1" in diagnostic and target.read_bytes() == b"PREVIOUS_ARTIFACT"
                      and not Path(str(target) + ".o").exists() and not Path(str(target) + ".o.tmp.c").exists())

            # Compile failures exercise the public clc boundary, including preserved output.
            for name, case in cases.items():
                data = case["input"]
                if case["expected"]["phase"] == "compilacion" and "LEN_form" in data:
                    invalid(name, f"DCL VAR(&A) TYPE({data['type']}) {data['LEN_form']}")
            invalid("V01", "CHGVAR VALUE(1)")
            invalid("C14", "DCL VAR(&A) TYPE(*CHAR) LEN(4) VALUE('A\0B')")
            invalid("S01", "DCL VAR(&A)\nDCL VAR(&A)", 3)
            invalid("S02", "DCL VAR(&A-B)\nDCL VAR(&A_B)", 3)
            invalid("S03", "SNDPGMMSG MSG(&NOEXISTE)")
            invalid("S04", "DCL VAR(&A)\nCHGVAR VAR(&A) VALUE(1) VAL(2)", 3)
            invalid("S05", "DCL VAR(&A) TYPE(*CHAR) LEN(4) STG(*AUTO)")
            if args.arithmetic:
                scalar("S06", "TYPE(*DEC) LEN(4 2)", "1", "0", statement="CHGVAR VAR(&A) VALUE(&A + 1)")
            else:
                invalid("S06", "DCL VAR(&A) TYPE(*DEC) LEN(4 2)\nCHGVAR VAR(&A) VALUE(&A + 1)", 3)
            if args.logical:
                result = native("S08", "PGM\nDCL VAR(&A) TYPE(*LGL)\nSNDPGMMSG MSG('VALUE_BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('VALUE_END')\nENDPGM\n")
                check("S08", "explicit v0.3 amendment: scalar logical default0", output_value(result["stdout"]) == "0")
            else:
                invalid("S08", "DCL VAR(&A) TYPE(*LGL)")
            invalid("S12", "DCL VAR(&A) TYPE(&DYNAMIC) LEN(4)")
            invalid("S13", "DCL VAR(&A) TYPE(*DECIMAL) LEN(4 2)")
            invalid("S15", "DCL VAR(&A) LEN(4)")

            for name, case in cases.items():
                data = case["input"]
                if "descriptor" in data and "text" in data and name not in {"I15", "C17"}:
                    previous = data.get("previous", "X" if name.startswith("C") else "0")
                    scalar(name, descriptor(data["descriptor"]), data["text"], previous,
                           case["expected"]["diagnostic_or_runtime_cpf"] == "CPF0006")
            scalar("V02", "TYPE(*CHAR)", "kept", "kept", statement="CHGVAR VAR(&A) VALUE(&A)")
            scalar("V03", "TYPE(*CHAR)", "x" * 1024, "kept", True)
            scalar("I15", "TYPE(*INT)", "2147483648", "0")
            scalar("C17", "TYPE(*CHAR) LEN(4)", "AB", "X")
            for form in ["'4'", "0004"]:
                scalar("C13", f"TYPE(*CHAR) LEN({form})", " Ab ", "X")
            scalar("S14", "TYPE('*char') LEN(4)", " Ab ", "X")
            scalar("D24", "TYPE(*DEC) LEN(4 2)", "", "1.20", True, "CHGVAR VAR(&A)")
            for name in ["X01", "X02", "X03", "X04"]:
                data = cases[name]["input"]
                source_decl = "TYPE(*CHAR)" if data["from"] == "CHAR" else descriptor(data["from"])
                decl = descriptor(data["to"])
                previous = "X" if data["to"].startswith("CHAR") else "0"
                text = ("PGM\nDCL VAR(&SOURCE) " + source_decl + " VALUE(" + quote(data["text"]) + ")\n" +
                        value_program(decl, previous, "CHGVAR VAR(&A) VALUE(&SOURCE)").replace("PGM\n", "", 1))
                result = native(name, text)
                reject = name == "X04"
                check(name, "copy validates destination without formatting/rounding", output_value(result["stdout"]) == (previous if reject else data["text"]) and result["stdout"].count("HANDLED_TYPE") == int(reject))
            scalar("X05", "TYPE(*DEC) LEN(4 2)", cases["X05"]["input"]["text"], "0", True)

            def parameter(name, decl, default, values, expected, rejects=False):
                text = ("PGM PARM(&A)\nDCL VAR(&A) " + decl + default + "\n"
                        "SNDPGMMSG MSG('VALUE_BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('VALUE_END')\nENDPGM\n")
                result = native(name, text, values, not rejects)
                check(name, "supplied input validated before body; absent defaults remain lexical",
                      "VALUE_BEGIN" not in result["stdout"] if rejects else output_value(result["stdout"]) == expected)

            parameter("V04", "TYPE(*CHAR)", " VALUE('fallback')", [""], "")
            parameter("V05", "TYPE(*DEC)", "", [], "0")
            result = native("S07", "PGM PARM(&A)\nSNDPGMMSG MSG('VALUE_BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('VALUE_END')\nENDPGM\n", ["formal text"])
            check("S07", "undeclared formal remains a known legacy text buffer", output_value(result["stdout"]) == "formal text")
            parameter("D21", "TYPE(*DEC) LEN(4 2)", " VALUE(0)", [""], None, True)
            parameter("D22", "TYPE(*DEC) LEN(4 2)", " VALUE(bad)", ["1.20"], "1.20")
            parameter("C16", "TYPE(*CHAR) LEN(4)", "", [bytes.fromhex("c328")], None, True)
            text = "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(1e400)\nIF COND(&A *GT 9e399) THEN(SNDPGMMSG MSG('EXACT_LEGACY'))\nENDPGM\n"
            check("V06", "legacy decimal exponent comparison remains exact", native("V06", text)["stdout"].count("EXACT_LEGACY") == 1)
            text = "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(4 2) VALUE(bad)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED_DEFAULT'))\nSNDPGMMSG MSG('VALUE_BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('VALUE_END')\nENDPGM\n"
            result = native("D23", text)
            check("D23", "bad unused argument default is a monitored runtime failure when absent", result["stdout"].count("HANDLED_DEFAULT") == 1 and output_value(result["stdout"]) == "")
            text = "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(4) VALUE(&B)\nDCL VAR(&B) TYPE(*CHAR) LEN(5) VALUE(later)\nSNDPGMMSG MSG('VALUE_BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('VALUE_END')\nENDPGM\n"
            result = native("S09", text)
            check("S09", "global storage preserves lexical initialization and forward empty text", output_value(result["stdout"]) == "")
            text = "PGM PARM(&FORMAL)\nDCL VAR(&COPY) TYPE(*CHAR) LEN(4) VALUE(&FORMAL)\nDCL VAR(&FORMAL) TYPE(*CHAR) LEN(4) VALUE('no')\nSNDPGMMSG MSG('VALUE_BEGIN')\nSNDPGMMSG MSG(&COPY)\nSNDPGMMSG MSG('VALUE_END')\nENDPGM\n"
            check("S10", "local initializer sees supplied formal before its DCL", output_value(native("S10", text, ["yes"])["stdout"]) == "yes")
            scalar("S11", "TYPE(*CHAR) LEN(20)", "&A + 1", "X")

            # The unchanged public ABI is tested directly against the real Rust cache/accessor.
            for name, test in [("V07", "declaration_contract_v07_cached_capacity_keeps_cpf_and_bytes"), ("V08", "declaration_contract_v08_null_absent_and_empty_are_distinct")]:
                result = run(["cargo", "test", "--locked", "--offline", "-p", "l400", "--lib", "ffi_result::tests::" + test, "--", "--exact", "--test-threads=1"], timeout=180)
                check(name, "real cached FFI accessor preserves status/buffer without a service", "1 passed; 0 failed" in result["stdout"])

            root, endpoint, log_path = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)
            config = directory / "toolchain.json"
            config.write_text(json.dumps({"library_directory": str(binaries), "cl": str(binaries / "clc")}))
            config.chmod(0o600)

            def start():
                nonlocal child, session
                with log_path.open("a") as log:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(config)], env=env, stdout=log, stderr=log)
                deadline = time.monotonic() + 10
                while True:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log_path.read_text())
                    try:
                        session = Session(endpoint)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                if session.info["uid"] != os.getuid():
                    raise AssertionError("actual native UID authentication")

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

            try:
                start()
                session.call("CRTSRCPF", "FILE(QGPL/DECLSRC)")
                for name in ["BODY", "BEFORE", "AFTER", "HANDLED"]:
                    session.call("CRTDTAARA", f"DTAARA(QGPL/{name})", "TYPE(*LGL)", "LEN(1)")
                session.call("CRTDTAARA", "DTAARA(QGPL/SHORT)", "TYPE(*CHAR)", "LEN(2)", "VALUE(AB)")
                session.call("CRTDTAARA", "DTAARA(QGPL/AMOUNT)", "TYPE(*DEC)", "LEN(20 3)", "VALUE(1.200)")

                def flag(name):
                    return session.call("RTVDTAARA", f"DTAARA(QGPL/{name})")["message"]

                def clear_flags():
                    for name in ["BODY", "BEFORE", "AFTER", "HANDLED"]:
                        session.call("CHGDTAARA", f"DTAARA(QGPL/{name})", "VALUE(0)")

                def cataloged(member, program, text, succeeds=True, replace=False):
                    report["sources"]["cataloged-" + member] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                    session.call("ADDPFM", "FILE(QGPL/DECLSRC)", f"MBR({member})", "SRCTYPE(CLP)")
                    revision = session.call("L400SRC", "OP(READ)", "FILE(QGPL/DECLSRC)", f"MBR({member})", structured=True)["tables"][0]["rows"][0][1]
                    session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/DECLSRC)", f"MBR({member})", f"CONTENT({quote(text)})", f"REVISION({revision})")
                    return session.call("CRTCLPGM", f"PGM(QGPL/{program})", "SRCFILE(QGPL/DECLSRC)", f"SRCMBR({member})", *(["REPLACE(*YES)"] if replace else []), succeeds=succeeds)

                text = "PGM PARM(&A)\nDCL VAR(&A) TYPE(*CHAR) LEN(4)\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nIF COND(&A *NE 'ABCD') THEN(SNDPGMMSG MSG('BAD_TEXT') MSGTYPE(*ESCAPE))\nCHGDTAARA DTAARA(QGPL/BODY) VALUE(1)\nENDPGM\n"
                cataloged("ARG", "DECLARG", text)
                called = session.call("CALL", "PGM(QGPL/DECLARG)", "PARM('ABCD')")
                check("G01", "authenticated CALL preserves exact argument and calling job", flag("BODY") == "1" and called["session"]["job_id"] == session.info["job_id"])
                clear_flags()
                failed = session.call("CALL", "PGM(QGPL/DECLARG)", "PARM('ABCDE')", succeeds=False)
                check("G02", "entry overflow precedes callee body and callee program monitor", failed["code"] == "CPF0006" and flag("BODY") == flag("HANDLED") == "0", response=failed)
                text = "PGM\nCHGDTAARA DTAARA(QGPL/BEFORE) VALUE(1)\nCALL PGM(QGPL/DECLARG) PARM('ABCDE')\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nCHGDTAARA DTAARA(QGPL/AFTER) VALUE(1)\nENDPGM\n"
                cataloged("MON", "DECLMON", text)
                session.call("CALL", "PGM(QGPL/DECLMON)")
                check("G02", "caller monitor handles original entry CPF without rollback of prior effect", flag("BEFORE") == flag("AFTER") == flag("HANDLED") == "1" and flag("BODY") == "0")
                text = "PGM PARM(&A)\nDCL VAR(&A) TYPE(*CHAR) LEN(4) VALUE('ABCDE')\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nIF COND(&A *NE 'AB') THEN(SNDPGMMSG MSG('BAD_DEFAULT') MSGTYPE(*ESCAPE))\nCHGDTAARA DTAARA(QGPL/BODY) VALUE(1)\nENDPGM\n"
                cataloged("DEFAULT", "DECLDEF", text)
                clear_flags()
                session.call("CALL", "PGM(QGPL/DECLDEF)", "PARM('AB')")
                check("G03", "supplied valid input skips unused invalid default", flag("BODY") == "1" and flag("HANDLED") == "0")
                # Separate absence fixture observes the failed DCL without assuming a valid argument.
                text = text.replace("IF COND(&A *NE 'AB')", "IF COND(&A *NE '')")
                cataloged("ABSENT", "DECLABS", text)
                clear_flags()
                session.call("CALL", "PGM(QGPL/DECLABS)")
                check("G04", "absent invalid default is monitored at lexical DCL and leaves empty value", flag("BODY") == flag("HANDLED") == "1")

                path = root / "QGPL/DECLARG"
                identity, checksum = os.getxattr(path, "user.l400.id"), hashlib.sha256(path.read_bytes()).hexdigest()
                for name, invalid_source in [("V10", "PGM\nCHGVAR VALUE(1)\nENDPGM\n"), ("G05", "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(2001)\nENDPGM\n")]:
                    failed = cataloged("BAD" + name, "DECLARG", invalid_source, False, True)
                    check(name, "service CPF0001 wraps located CPF0006, preserving prior ELF and object ID", failed["code"] == "CPF0001" and "CPF0006 line=2 column=1" in failed["message"] and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum, response=failed)
                label = "José's 東京  "
                text = f"PGM PARM(&N &LABEL)\nDCL VAR(&N) TYPE(*DEC) LEN(18 2)\nDCL VAR(&LABEL) TYPE(*CHAR) LEN(40)\nIF COND(&N *NE 9007199254740992.03) THEN(SNDPGMMSG MSG('BAD_NUM') MSGTYPE(*ESCAPE))\nIF COND(&LABEL *NE {quote(label)}) THEN(SNDPGMMSG MSG('BAD_LABEL') MSGTYPE(*ESCAPE))\nCHGDTAARA DTAARA(QGPL/BODY) VALUE(1)\nENDPGM\n"
                cataloged("EXACT", "DECLEXACT", text)
                text = "PGM PARM(&N &T)\nDCL VAR(&N) TYPE(*DEC) LEN(18 2)\nDCL VAR(&T) TYPE(*CHAR) LEN(40)\nCALL PGM(QGPL/DECLEXACT) PARM(&N &T)\nENDPGM\n"
                cataloged("FORWARD", "DECLFWD", text)
                clear_flags()
                called = session.call("CALL", "PGM(QGPL/DECLFWD)", f"PARM(9007199254740992.03 {quote(label)})")
                check("G06", "nested CL call forwards exact decimal/UTF8 text in original job", flag("BODY") == "1" and called["session"]["job_id"] == session.info["job_id"])
                text = "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(QGPL/SHORT) CLVAR(&A)\nIF COND(&A *NE 'AB  ') THEN(SNDPGMMSG MSG('BAD_PADDING') MSGTYPE(*ESCAPE))\nCHGDTAARA DTAARA(QGPL/BODY) VALUE(1)\nENDPGM\n"
                cataloged("PADDING", "DECLPAD", text)
                clear_flags()
                session.call("CALL", "PGM(QGPL/DECLPAD)")
                check("C15", "CHAR data-area receipt retains its existing fixed padding", flag("BODY") == "1")
                text = "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(18 2) VALUE(9.00)\nRTVDTAARA DTAARA(QGPL/AMOUNT) CLVAR(&A)\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/HANDLED) VALUE(1))\nDCL VAR(&COPY) TYPE(*CHAR) VALUE(&A)\nIF COND(&COPY *NE '') THEN(SNDPGMMSG MSG('NOT_CLEARED') MSGTYPE(*ESCAPE))\nCHGDTAARA DTAARA(QGPL/BODY) VALUE(1)\nENDPGM\n"
                cataloged("RECEIPT", "DECLRCV", text)
                clear_flags()
                called = session.call("CALL", "PGM(QGPL/DECLRCV)")
                # A cleared numeric destination would fail a numeric comparison; inspect cached output instead.
                check("V09", "decimal receipt rejects incompatible p/s and clears target per receipt contract", flag("HANDLED") == flag("BODY") == "1" and "9.00" not in called["message"], response=called)
                stop()
                start()
                clear_flags()
                called = session.call("CALL", "PGM(QGPL/DECLFWD)", f"PARM(9007199254740992.03 {quote(label)})")
                check("G07", "actual private runtime restart retains compiled program and semantics", flag("BODY") == "1" and called["session"]["job_id"] == session.info["job_id"] and os.getxattr(path, "user.l400.id") == identity and hashlib.sha256(path.read_bytes()).hexdigest() == checksum)
            finally:
                stop()
                report["runtime_log"] = log_path.read_text(errors="replace") if log_path.exists() else ""

            # A real Unix transport accepts then closes the native client's one connection.
            endpoint = directory / "drop.sock"
            listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            listener.bind(str(endpoint))
            listener.listen(8)
            listener.settimeout(0.5)
            accepted = []
            finished = threading.Event()

            def drop_connections():
                while not finished.is_set():
                    try:
                        connection, _ = listener.accept()
                    except socket.timeout:
                        continue
                    accepted.append(1)
                    connection.close()

            thread = threading.Thread(target=drop_connections)
            thread.start()
            try:
                binary = compile_program("G08", "PGM\nCALL PGM(QGPL/MISSING)\nMONMSG MSGID(CPF9898) EXEC(SNDPGMMSG MSG('TRANSPORT_ORIGINAL'))\nSNDPGMMSG MSG('CONTINUED')\nENDPGM\n")
                result = run([binary], override=dict(env, L400_RUNTIME_SOCKET=str(endpoint)))
            finally:
                finished.set()
                thread.join(2)
                listener.close()
            check("G08", "real transport failure retains CPF9898 and makes one connection without replay", len(accepted) == 1 and result["stdout"].count("TRANSPORT_ORIGINAL") == 1 and result["stdout"].count("CONTINUED") == 1, accepted_connections=len(accepted))

        pending = [name for name, case in report["cases"].items() if case["status"] != "PASS"]
        if pending:
            raise AssertionError("Unexecuted/failed cases: " + str(pending))
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
        report["active_case"] = current_case
        raise
    finally:
        report["counts"] = {status: sum(c["status"] == status for c in report["cases"].values()) for status in ["PASS", "FAIL", "NO_EJECUTADO"]}
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2, ensure_ascii=True) + "\n")


if __name__ == "__main__":
    main()
