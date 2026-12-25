#!/usr/bin/env python3
"""Typed local CL keyed projection with the actual UID and private runtime."""
import argparse
import fcntl
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import subprocess
import signal
import stat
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
    if args.evidence.exists() or args.evidence.with_suffix(".retired.jsonl").exists():
        parser.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    env = dict(os.environ, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY="1")
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Actual UID private runtime, native CL generated C, keyed local encoded outputs; no general binary/by-reference ABI, LLVM, PG, foreign UID, ARM64, kernel or ISO qualification", "checks": [], "commands": [], "sources": {}}
    child = session = None

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def run(argv, environment=env, success=True):
        done = subprocess.run([str(a) for a in argv], env=environment, capture_output=True, text=True, timeout=40)
        report["commands"].append({"argv": [str(a) for a in argv], "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
        if (done.returncode == 0) != success:
            raise AssertionError(report["commands"][-1])
        return done.stdout + done.stderr

    def printed(output):
        return [line.removeprefix("[L400 SNDPGMMSG] ") for line in output.splitlines() if line.startswith("[L400 SNDPGMMSG] ") and not line.removeprefix("[L400 SNDPGMMSG] ").startswith("[clc] ")]

    def source(search="01", order="EQ", peek="*NO", maximum=None, length="TYPE(*INT) LEN(2)", extra="", monitor="CPF0001", formal=False):
        return ("PGM PARM(&SEARCH)\nDCL VAR(&SEARCH) TYPE(*CHAR) LEN(512)\n" if formal else "PGM\n") + f"DCL VAR(&H) TYPE(*CHAR) LEN(6) VALUE('oldH')\nDCL VAR(&K) TYPE(*CHAR) LEN(4) VALUE('oldK')\nDCL VAR(&N) {length} VALUE(7)\nRCVDTAQ DTAQ(QGPL/KPROJ) KEYHEX({search}) KEYORDER({order}) PEEK({peek}) RCVFMT(*HEX) HEXVAR(&H) KEYVAR(&K) LENVAR(&N)" + (f" MAXLEN({maximum})" if maximum is not None else "") + (" " + extra if extra else "") + f"\nMONMSG MSGID({monitor}) EXEC(SNDPGMMSG MSG('HANDLED'))\nSNDPGMMSG MSG(&H)\nSNDPGMMSG MSG(&K)\nSNDPGMMSG MSG(&N)\nENDPGM\n"

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-cl-keyed-")))
            root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            native = dict(env, L400_RUNTIME_SOCKET=str(endpoint))

            def compile_program(name, text, success=True):
                src, binary = directory / (name + ".clp"), directory / name
                src.write_text(text)
                report["sources"][name] = {"text": text, "sha256": hashlib.sha256(text.encode()).hexdigest()}
                output = run([binaries / "clc", "--input", src, "--output", binary], success=success)
                return binary, output

            def retire_finished_local(binary):
                # Each local artifact is used by one completed subprocess only.
                # Keep its source, command/result and SHA; do not accumulate a
                # separate statically linked runtime for every projection case.
                assert binary.parent == directory and not binary.is_symlink()
                interrupted = [False]
                previous = signal.signal(signal.SIGIO, lambda *_: interrupted.__setitem__(0, True))
                fd = os.open(binary, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
                leased = False
                try:
                    before = os.fstat(fd)
                    assert stat.S_ISREG(before.st_mode) and before.st_uid == os.getuid() and before.st_nlink == 1
                    fcntl.fcntl(fd, fcntl.F_SETLEASE, fcntl.F_WRLCK)
                    leased = True
                    with os.fdopen(os.dup(fd), "rb") as stream:
                        digest = hashlib.file_digest(stream, "sha256").hexdigest()
                    current = binary.lstat()
                    assert not interrupted[0] and fcntl.fcntl(fd, fcntl.F_GETLEASE) == fcntl.F_WRLCK
                    assert (current.st_dev, current.st_ino, current.st_size, current.st_mtime_ns) == (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns)
                    row = {"path": str(binary), "bytes": before.st_size, "mode": stat.S_IMODE(before.st_mode), "sha256": digest, "rebuild_source": str(binary.with_suffix(".clp"))}
                    report.setdefault("retired_local_artifacts", []).append(row)
                    journal = args.evidence.with_suffix(".retired.jsonl")
                    journal.parent.mkdir(parents=True, exist_ok=True)
                    with journal.open("a") as stream:
                        stream.write(json.dumps(dict(row, state="UNLINK_INTENT")) + "\n")
                        stream.flush()
                        os.fsync(stream.fileno())
                        binary.unlink()
                        stream.write(json.dumps(dict(row, state="UNLINK_RETURNED_SUCCESS")) + "\n")
                        stream.flush()
                        os.fsync(stream.fileno())
                finally:
                    if leased:
                        fcntl.fcntl(fd, fcntl.F_SETLEASE, fcntl.F_UNLCK)
                    os.close(fd)
                    signal.signal(signal.SIGIO, previous)

            def local(name, text, arguments=(), environment=native):
                binary, _ = compile_program(name, text)
                output = printed(run([binary, *arguments], environment))
                retire_finished_local(binary)
                return output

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

            def count(key="02"):
                table = call("DSPDTAQ", "DTAQ(QGPL/KPROJ)", f"KEYHEX({key})")["tables"][0]
                return int(dict(zip(table["columns"], table["rows"][0]))["COUNT"])

            def send(key="02", data="00ff80"):
                call("SNDDTAQ", "DTAQ(QGPL/KPROJ)", f"KEYHEX({key})", f"DATAHEX({data})")

            start()
            check("authenticated runtime uses actual current OS UID", session.info["uid"] == os.getuid())
            call("CRTDTAQ", "DTAQ(QGPL/KPROJ)", "SEQ(*KEYED)", "KEYLEN(1)")
            for order, search in [("EQ", "02"), ("NE", "FF"), ("LT", "FF"), ("LE", "02"), ("GT", "01"), ("GE", "02")]:
                send()
                for peek, remaining in [("*YES", 1), ("*NO", 0)]:
                    output = local(order + peek[1:], source(search, order, peek))
                    check(order + " " + peek + " returns all three canonical values and exact selection", output == ["00ff80", "02", "3"] and count() == remaining)
            send("0a", "ff")
            output = local("decimal", source("0A", maximum=1, length="TYPE(*DEC) LEN(1 0)"))
            check("DEC precision1 receives canonical length through native assignment", output == ["ff", "0a", "1"] and count("0a") == 0)
            send()
            output = local("limit", source("02", maximum=2))
            check("oversized selected payload preserves all old local outputs and queue entry", output == ["HANDLED", "oldH", "oldK", "7"] and count() == 1)
            output = local("zero", source("02", maximum=0))
            check("MAXLEN0 preserves nonempty queue and previous three values", output == ["HANDLED", "oldH", "oldK", "7"] and count() == 1)
            output = local("too-wide-key", source("&SEARCH", formal=True, monitor="CPF0006"), ["010203"])
            check("variable key cannot fit KEYVAR: preflight rejects before consuming any entry", output == ["HANDLED", "oldH", "oldK", "7"] and count() == 1)
            invalid_endpoint = dict(env, L400_RUNTIME_SOCKET=str(directory / "absent.sock"))
            for key in ["", "0", "gg", "010203"]:
                output = local("preflight" + str(len(report["checks"])), source("&SEARCH", formal=True, monitor="CPF0006"), [key], invalid_endpoint)
                check("invalid dynamic key rejects before attempting absent endpoint: " + repr(key), output == ["HANDLED", "oldH", "oldK", "7"])
            output = local("unconfigured", source("02", monitor="CPF9898"), environment=env)
            check("unconfigured runtime fails closed and preserves all three variables", output == ["HANDLED", "oldH", "oldK", "7"] and count() == 1)
            output = local("timeout", source("03", extra="WAIT(1)"))
            check("real finite timeout preserves prior local values without consuming other key", output == ["HANDLED", "oldH", "oldK", "7"] and count() == 1)
            binary, _ = compile_program("delayed", source("03", extra="WAIT(2)"))
            delayed = subprocess.Popen([str(binary)], env=native, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            cleanup.callback(lambda: delayed.kill() if delayed.poll() is None else None)
            time.sleep(.08)
            send("03")
            stdout, stderr = delayed.communicate(timeout=5)
            report["commands"].append({"argv": [str(binary)], "exit": delayed.returncode, "stdout": stdout, "stderr": stderr})
            check("one delayed native CL receive returns staged outputs through cooperative wait", delayed.returncode == 0 and printed(stdout) == ["00ff80", "03", "3"] and count("03") == 0)
            identity = os.getxattr(root / "QGPL/KPROJ", "user.l400.id").decode()
            output = local("reviewed", source("02", extra=f"OBJID({quote(identity)})"))
            check("reviewed queue ID echoed by actual service permits one consume", output == ["00ff80", "02", "3"] and count() == 0)

            # Static errors are rejected before replacing a previous artifact.
            valid = source()
            invalid_sources = [
                valid.replace("KEYVAR(&K)", ""), valid.replace("HEXVAR(&H)", ""), valid.replace("LENVAR(&N)", ""),
                valid.replace("KEYVAR(&K)", "KEYVAR(&H)"), valid.replace("KEYHEX(01)", "KEYHEX(&K)"),
                valid.replace("DTAQ(QGPL/KPROJ)", "DTAQ(&H)"), valid.replace("PGM\n", "PGM PARM(&H)\n", 1),
                valid.replace("TYPE(*CHAR) LEN(6)", "TYPE(*CHAR)"), valid.replace("TYPE(*CHAR) LEN(4)", "TYPE(*CHAR) LEN(1)"),
                valid.replace("TYPE(*INT) LEN(2)", "TYPE(*DEC) LEN(1 1)"), valid.replace("TYPE(*INT) LEN(2)", "TYPE(*CHAR) LEN(4)"),
                valid.replace("TYPE(*INT) LEN(2)", "TYPE(*LGL)"), valid.replace("TYPE(*INT) LEN(2)", "TYPE(*DEC) LEN(4)"),
                valid.replace("RCVFMT(*HEX)", "RCVFMT(*TEXT)"), valid.replace("KEYHEX(01)", "KEYHEX(010203)"),
                valid.replace("KEYHEX(01)", "KEYHEX(0g)"), valid.replace("KEYORDER(EQ)", "KEYORDER(BOGUS)"),
                valid.replace("PEEK(*NO)", "PEEK(*DYNAMIC)"), valid.replace("LENVAR(&N)", "LENVAR(&N) MAXLEN(4)"),
                valid.replace("LENVAR(&N)", "LENVAR(&N) WAIT(31)"), valid.replace("LENVAR(&N)", "LENVAR(&N) OBJID(x) WAIT(1)"),
                valid.replace("LENVAR(&N)", "LENVAR(&N) UNKNOWN(x)"), valid.replace("LENVAR(&N)", "LENVAR(&N) MAXLEN(1) MAXLEN(2)"),
            ]
            for i, text in enumerate(invalid_sources):
                target = directory / ("invalid" + str(i))
                target.write_bytes(b"PREVIOUS_ARTIFACT")
                _, output = compile_program(target.name, text, False)
                check("invalid keyed contract preserves prior artifact: " + str(i), "CPF0006" in output and target.read_bytes() == b"PREVIOUS_ARTIFACT" and not Path(str(target) + ".o").exists() and not Path(str(target) + ".o.tmp.c").exists())

            call("CRTSRCPF", "FILE(QGPL/KPSRC)")

            def cataloged(member, text, target="KEYED", success=True, replace=False):
                call("ADDPFM", "FILE(QGPL/KPSRC)", f"MBR({member})", "SRCTYPE(CLP)")
                revision = call("L400SRC", "OP(READ)", "FILE(QGPL/KPSRC)", f"MBR({member})")["tables"][0]["rows"][0][1]
                call("L400SRC", "OP(WRITE)", "FILE(QGPL/KPSRC)", f"MBR({member})", f"CONTENT({quote(text)})", f"REVISION({revision})")
                return call("CRTCLPGM", f"PGM(QGPL/{target})", "SRCFILE(QGPL/KPSRC)", f"SRCMBR({member})", *(["REPLACE(*YES)"] if replace else []), success=success)

            cataloged("KEYED", source("02"))
            program = root / "QGPL/KEYED"
            original_id = os.getxattr(program, "user.l400.id")
            original_hash = hashlib.sha256(program.read_bytes()).hexdigest()
            send()
            called = call("CALL", "PGM(QGPL/KEYED)")
            check("SRC-CRTCLPGM-CALL uses same authenticated job and projects complete keyed receipt", all(part in called["message"] for part in ["00ff80", "02", "3"]) and called["session"]["job_id"] == session.info["job_id"] and count() == 0)
            rejected = cataloged("BAD", invalid_sources[0], success=False, replace=True)
            check("invalid replacement preserves cataloged PGM identity and bytes", rejected["code"] == "CPF0001" and "CPF0006" in rejected["message"] and os.getxattr(program, "user.l400.id") == original_id and hashlib.sha256(program.read_bytes()).hexdigest() == original_hash)
            send()
            stop()
            start()
            called = call("CALL", "PGM(QGPL/KEYED)")
            check("daemon restart retains PGM identity and pending entry for exactly one later CALL", "00ff80" in called["message"] and count() == 0 and os.getxattr(program, "user.l400.id") == original_id)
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
