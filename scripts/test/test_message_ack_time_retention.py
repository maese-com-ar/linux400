#!/usr/bin/env python3
"""Real ACK wall-clock observation and explicit reviewed time retention, private root."""
import argparse
from contextlib import ExitStack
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
    env = dict(os.environ)
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Actual UID private runtime, observed host wall-clock ACK, explicit BEFORE retention/CLI/CL/restart and synthetic legacy migration; no trusted elapsed clock, automatic purge, real IO failure, foreign UID, ARM64, PG, installed ISO or full qualification", "checks": [], "commands": []}
    child = session = None

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-message-ack-time-")))
            root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            subprocess.run([str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet"], env=env, check=True, capture_output=True)
            root.chmod(0o700)
            config = directory / "toolchain.json"
            config.write_text(json.dumps({"library_directory": str(binaries), "cl": str(binaries / "clc")}))
            config.chmod(0o600)
            state_file = root / ".messages/state.json"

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

            def snapshot():
                return json.loads(state_file.read_text())

            def send(key):
                return int(row(call("SNDPGMMSG", "TOMSGQ(QGPL/TIMEMSG)", "MSGTYPE(*INFO)", f"KEY({key})", f"MSG('private-{key}')"))["NUMBER"])

            def ack(number):
                return call("L400ACKMSG", "MSGQ(QGPL/TIMEMSG)", f"MSGKEY({number})", f"KEY(ack-{number})")

            def plan(cutoff, keep=0):
                return row(call("L400RTNMSG", "MSGQ(QGPL/TIMEMSG)", "OP(*PLAN)", f"KEEP({keep})", f"BEFORE({cutoff})", f"OBJID({queue_id})"))

            def apply(planned, cutoff, keep=0, key="batch", success=True):
                return call("L400RTNMSG", "MSGQ(QGPL/TIMEMSG)", "OP(*APPLY)", f"KEEP({keep})", f"BEFORE({cutoff})", f"OBJID({queue_id})", f"PLAN({planned['PLAN']})", f"KEY({key})", "CONFIRM(*YES)", success=success)

            start()
            check("actual runtime peer UID matches current OS account", session.info["uid"] == os.getuid())
            call("CRTMSGQ", "MSGQ(QGPL/TIMEMSG)")
            queue_id = os.getxattr(root / "QGPL/TIMEMSG", "user.l400.id").decode()
            first = send("first")
            initial = snapshot()
            check("unattended message has no invented ACK timestamp in schema8", initial["version"] == 8 and "acknowledged_at_ms" not in initial["inquiries"][0])
            observed_before = time.time_ns() // 1_000_000
            ack(first)
            observed_after = time.time_ns() // 1_000_000
            stamp = snapshot()["inquiries"][0]["acknowledged_at_ms"]
            report["wall_clock_observation"] = {"before_ms": observed_before, "recorded_ms": stamp, "after_ms": observed_after, "claim": "Host wall clock observation only, no trusted elapsed time"}
            check("first durable ACK records actual observed UNIX milliseconds", type(stamp) is int and observed_before <= stamp <= observed_after)
            stable = state_file.read_bytes()
            ack(first)
            check("ACK retry preserves original timestamp and snapshot bytes", state_file.read_bytes() == stable)
            for cutoff in [0, stamp]:
                p = plan(cutoff)
                check("exclusive boundary removes nothing: " + str(cutoff), p["REMOVE_COUNT"] == "0" and p["BEFORE_ACK_MS"] == str(cutoff) and p["UNKNOWN_TIME"] == "0")
                check("empty timed apply has no artificial decision or mutation: " + str(cutoff), row(apply(p, cutoff, key="empty-" + str(cutoff)))["STATE"] == "NO_CHANGE" and state_file.read_bytes() == stable)
            for invalid in ["", "+1", "-1", "1.5", "18446744073709551616", "*NOW"]:
                rejected = call("L400RTNMSG", "MSGQ(QGPL/TIMEMSG)", "OP(*PLAN)", "KEEP(0)", f"BEFORE({invalid})", f"OBJID({queue_id})", success=False)
                check("invalid time cutoff rejected before mutation: " + repr(invalid), rejected["code"] == "CPF0001" and state_file.read_bytes() == stable)
            newest = send("newest")
            ack(newest)
            maximum = 18446744073709551615
            p = plan(maximum, 1)
            check("KEEP protects newest by sequence before explicit time filter", p["NUMBERS"] == str(first) and p["REMOVE_COUNT"] == "1" and "private-" not in json.dumps(p))
            stable = state_file.read_bytes()
            check("changed cutoff cannot apply prior reviewed digest", apply(p, maximum - 1, 1, success=False)["code"] == "CPF0001" and state_file.read_bytes() == stable)
            applied = row(apply(p, maximum, 1))
            committed = snapshot()
            check("one timed atomic decision retains original ACK provenance without private payload", applied["BEFORE_ACK_MS"] == str(maximum) and committed["retention"][0]["before_ack_ms"] == maximum and committed["retired"][0]["acknowledged_at_ms"] == stamp and "private-first" not in json.dumps(committed))
            recorded = state_file.read_bytes()
            check("exact timed retry returns original decision without mutation", row(apply(p, maximum, 1)) == applied and state_file.read_bytes() == recorded)
            stop()
            start()
            check("daemon restart retains timed decision and exact retry", row(apply(p, maximum, 1)) == applied and state_file.read_bytes() == recorded)

            # Exercise the CLI and generated CL through authenticated transport.
            cli = subprocess.run([str(binaries / "l400cmd"), "L400RTNMSG", "MSGQ(QGPL/TIMEMSG)", "OP(*PLAN)", "KEEP(0)", f"BEFORE({maximum})", f"OBJID({queue_id})"], env=dict(env, L400_RUNTIME_SOCKET=str(endpoint)), capture_output=True, text=True, timeout=10)
            report["commands"].append({"client": "l400cmd", "exit": cli.returncode, "stdout": cli.stdout, "stderr": cli.stderr})
            check("native CLI exposes reviewed time cutoff through real runtime", cli.returncode == 0 and "BEFORE_ACK_MS" in cli.stdout and str(maximum) in cli.stdout)
            source = f"PGM\nL400RTNMSG MSGQ(QGPL/TIMEMSG) OP(*PLAN) KEEP(0) BEFORE({maximum}) OBJID('{queue_id}')\nENDPGM\n"
            call("CRTSRCPF", "FILE(QGPL/TIMESRC)")
            call("ADDPFM", "FILE(QGPL/TIMESRC)", "MBR(TIMEPLAN)", "SRCTYPE(CLP)")
            revision = call("L400SRC", "OP(READ)", "FILE(QGPL/TIMESRC)", "MBR(TIMEPLAN)")["tables"][0]["rows"][0][1]
            call("L400SRC", "OP(WRITE)", "FILE(QGPL/TIMESRC)", "MBR(TIMEPLAN)", f"CONTENT({quote(source)})", f"REVISION({revision})")
            call("CRTCLPGM", "PGM(QGPL/TIMEPLAN)", "SRCFILE(QGPL/TIMESRC)", "SRCMBR(TIMEPLAN)")
            result = call("CALL", "PGM(QGPL/TIMEPLAN)")
            check("SRC-CALL compiled CL forwards explicit cutoff and retains caller job", "BEFORE_ACK_MS" in result["message"] and result["session"]["job_id"] == session.info["job_id"])

            # Only while stopped: synthesize valid schema7 history without timestamps.
            # This is a migration fixture, not an external actor/security test.
            stop()
            legacy = snapshot()
            legacy["version"] = 7
            for section in ["inquiries", "retired"]:
                for message in legacy.get(section, []):
                    message.pop("acknowledged_at_ms", None)
            for decision in legacy.get("retention", []):
                decision.pop("before_ack_ms", None)
            state_file.write_text(json.dumps(legacy))
            start()
            migrated = snapshot()
            check("actual startup migrates legacy7 to8 without fabricating ACK ages", migrated["version"] == 8 and all("acknowledged_at_ms" not in m for m in migrated["inquiries"] + migrated["retired"]))
            timed = plan(maximum)
            check("unknown legacy ACK age is protected by explicit cutoff", timed["REMOVE_COUNT"] == "0" and timed["UNKNOWN_TIME"] == "1")
            stable = state_file.read_bytes()
            ack(newest)
            check("legacy ACK retry never replaces unknown time with current wall clock", state_file.read_bytes() == stable)
            cardinal = row(call("L400RTNMSG", "MSGQ(QGPL/TIMEMSG)", "OP(*PLAN)", "KEEP(0)", f"OBJID({queue_id})"))
            check("cardinality-only legacy shape and eligibility remain available", len(cardinal) == 9 and cardinal["NUMBERS"] == str(newest))
            stop()
            healthy = state_file.read_bytes()
            bad = json.loads(healthy)
            bad["version"] = 7
            bad["inquiries"][0]["acknowledged_at_ms"] = None
            state_file.write_text(json.dumps(bad))
            rejected = False
            try:
                start()
            except RuntimeError:
                rejected = True
            finally:
                stop()
            check("startup rejects timestamp field presence under old schema even null", rejected and json.loads(state_file.read_text())["version"] == 7)
            state_file.write_bytes(healthy)
            start()
            check("restoring only synthetic fixture retains unknown-time protection", plan(maximum)["UNKNOWN_TIME"] == "1")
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
