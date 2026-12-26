#!/usr/bin/env python3
"""Restore a mixed application and interrupt publication in a private Unix-only test cluster."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
from hashlib import sha256
from itertools import count
import json
import os
from pathlib import Path
import pwd
import signal
import subprocess
import tempfile
import time

from installed_restore_decision_probe import deferred_commit, state
from installed_application_probe import exercise as command_restore
from installed_order_probe import CommandSession
from order_report_probe import records, rows
from runtime_application_save_probe import CONFIRM, exercise
from test_postgresql_backup_local import running
from test_runtime_database import Session

LIB = "LIB(DECIDEAPP)"
SAVE = "SAVF(DECIDEAPP)"
QUERY = "SELECT k FROM decideapp.run"
CALL = "PGM(DECIDEAPP/RUN)"
MENU = "MENU(DECIDEAPP/TOOLS)"


def prepare(job):
    job.call("CRTCLPGM", CALL, "SRCFILE(APPSAVE/SOURCE)", "SRCMBR(HELLO)", "L400CTX(*JOB)")
    options = json.dumps([dict(number=1, label="Test", command=f"CALL {CALL}")])
    job.call("CRTMNU", MENU, "TEXT('Decision')", f"OPTIONS('{options}')")
    job.call("CRTPF", "FILE(DECIDEAPP/RUN)", "FIELDS(K:INT)", "KEY(K)")
    job.write("DECIDEAPP/RUN", {"K": "456"})
    saved, = records(job, "SAVLIB", LIB, SAVE)
    for name, kind in [("RUN", "*PGM"), ("RUN", "*FILE"), ("TOOLS", "*MENU")]:
        job.call("DLTOBJ", f"OBJ(DECIDEAPP/{name})", f"OBJTYPE({kind})", CONFIRM)
    return f"SHA256({saved['SHA256']})"


def decisions(runtime, sql, base, check):
    pending = base / ".restore-library"
    library = base / "DECIDEAPP"
    with runtime(crash=True) as connect:
        with closing(connect()) as creator:
            creator.call("CRTLIB", LIB)
        with closing(connect()) as job:
            pin = prepare(job)
            with deferred_commit(True, sql):
                job.call("RSTLIB", LIB, SAVE, pin, CONFIRM, succeeds=False)
            check("aborted vote leaves the target empty", state(pending, sql) == "aborted"
                  and not any(library.iterdir()))
    with runtime(crash=True) as connect, closing(connect()) as job:
        for cmd in [("STRSQL", QUERY), ("CALL", CALL), ("GO", MENU)]:
            job.call(*cmd, succeeds=False)
        check("restart resolves rollback without exposing a program or data",
              not pending.exists() and not any(library.iterdir()))
        with deferred_commit(False, sql), ThreadPoolExecutor(max_workers=1) as executor:
            result = executor.submit(job.call, "RSTLIB", LIB, SAVE, pin, CONFIRM, succeeds=False)
            deadline = time.monotonic() + 30
            while not pending.is_dir() and time.monotonic() < deadline and not result.done():
                time.sleep(.02)
            marker = pending / ".synthetic-hold"
            with marker.open("xb") as stream:
                stream.write(b"test")
            result.result(timeout=30)
            for cmd in [("STRSQL", QUERY), ("CALL", CALL), ("GO", MENU)]:
                job.call(*cmd, succeeds=False)
            check("committed SQL and staged programs stay inaccessible before publication",
                  state(pending, sql) == "committed" and not any(library.iterdir()))
    if marker.read_bytes() != b"test":
        raise AssertionError("Unexpected hold marker")
    marker.unlink()
    staged = pending / "DECIDEAPP/TOOLS"
    original = staged.read_bytes()
    staged.write_bytes(original + b" ")
    with runtime(refused=True):
        check("restart refuses a modified staged menu after commit",
              pending.is_dir() and not any(library.iterdir()))
    staged.write_bytes(original)
    for n in range(2):
        with runtime() as connect, closing(connect()) as job:
            check(f"restart {n+1} exposes one coherent committed generation",
                  not pending.exists() and records(job, "GO", MENU)[0]["COMMAND"] == f"CALL {CALL}"
                  and rows(job, QUERY) == [["456"]]
                  and "RESTORED-APP" in job.call("CALL", CALL)["message"]
                  and records(job, "DSPMNU", MENU) == records(job, "GO", MENU)
                  and sql("SELECT count(*) FROM l400_catalog.object_audit WHERE "
                          "operation='RSTLIB' AND after_object->>'library'='DECIDEAPP'") == "1")

    with runtime() as connect, closing(connect()) as job:
        job.call("STRCMTCTL")
        job.call("STRSQL", "UPDATE decideapp.run SET k=789 WHERE k=456")
        job.call("CRTMNU", "MENU(DECIDEAPP/OTHER)", "TEXT('Blocked')",
                 """OPTIONS('[{"number":1,"label":"Jobs","command":"WRKACTJOB"}]')""", succeeds=False)
        check("menu inspection preserves the active transaction",
              records(job, "GO", MENU)[0]["COMMAND"] == f"CALL {CALL}"
              and rows(job, QUERY) == [["789"]])
        job.call("ROLLBACK")
        check("rollback retains original row and refuses menu publication",
              rows(job, QUERY) == [["456"]] and not (library / "OTHER").exists())


def suite(root, bins, pg, check, previous=None):
    data, sockets, base = root / "data", root / "pg", root / "root"
    sockets.mkdir(mode=0o700)
    env = {"PATH": os.defpath, "HOME": str(root), "TMPDIR": str(root), "LC_ALL": "C"}

    def run(*args):
        result = subprocess.run(args, env=env, stdin=subprocess.DEVNULL, capture_output=True,
                                text=True, timeout=60)
        if result.returncode:
            raise RuntimeError(f"{args[0].name} {result.stderr.strip()}")
        return result.stdout.strip()

    def sql(statement):
        return run(pg / "psql", "-XqAtw", "-h", sockets, "-U", "l400fixture", "-d", "postgres",
                   "-v", "ON_ERROR_STOP=1", "-c", statement)

    run(pg / "initdb", "-D", data, "--no-locale", "--encoding=UTF8", "--username=l400fixture",
        "--auth-local=trust", "--auth-host=reject", "--no-instructions")
    command = [pg / "postgres", "-D", data, "-h", "", "-k", sockets, "-c", "unix_socket_permissions=0700"]
    with running(command, env, root / "pg.log", signal.SIGINT) as child:
        deadline = time.monotonic() + 25
        while True:
            try:
                sql("SELECT 1")
                break
            except RuntimeError:
                if child.poll() is not None or time.monotonic() > deadline:
                    raise
                time.sleep(.05)
        cfg = root / "db.conf"
        cfg.write_text(f"host={sockets} user=l400fixture dbname=postgres")
        tool = root / "tool.json"
        tool.write_text(json.dumps(dict(library_directory=str(bins), cl=str(bins / "clc"),
                                        c=str(bins / "c400c"))))
        run((previous or bins) / "l400-bootstrap", "--root", base, "--quiet")
        boots = count()

        @contextmanager
        def runtime(crash=False, refused=False, previous=None, *, command_line=False):
            name = str(next(boots))
            endpoint, log = root / (name + ".sock"), root / (name + ".log")
            cmd = [(previous or bins) / "l400-runtime", "--root", base, "--socket", endpoint,
                   "--database-config", cfg]
            if not previous:
                cmd += ["--toolchain-config", tool, "--require-command-catalog"]
            with log.open("xb") as output, subprocess.Popen(
                cmd, env=env, stdin=subprocess.DEVNULL, stdout=output, stderr=output
            ) as process:
                try:
                    if refused:
                        if process.wait(timeout=20) <= 0 or endpoint.exists():
                            raise AssertionError("Expected startup to refuse a damaged staged tree")
                        yield None
                        return
                    deadline = time.monotonic() + 25
                    while True:
                        try:
                            Session(endpoint).close()
                            break
                        except (FileNotFoundError, ConnectionRefusedError):
                            if process.poll() is not None or time.monotonic() > deadline:
                                raise RuntimeError(log.read_text(errors="replace")[-1024:])
                            time.sleep(.05)
                    if command_line:
                        user = pwd.getpwuid(os.geteuid()).pw_name
                        yield lambda: CommandSession(bins, endpoint, user, {})
                    else:
                        yield lambda: Session(endpoint)
                finally:
                    if process.poll() is None:
                        process.send_signal(signal.SIGKILL if crash else signal.SIGTERM)
                    try:
                        status = process.wait(timeout=30)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        raise
                if status != (-signal.SIGKILL if crash else 0):
                    raise RuntimeError(log.read_text(errors="replace")[-1024:])

        if previous:
            from upgrade_service_probe import exercise as migrate
            migrate(base, previous, bins, run, runtime, sql, check)
        with runtime() as connect:
            exercise(connect, base, bins / "c400c", check)
        decisions(runtime, sql, base, check)
        command_restore(lambda: runtime(command_line=True), check)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--postgres-bin-dir", type=Path, required=True)
    parser.add_argument("--upgrade-from", type=Path, help="Trusted prior release bin directory with schema 116")
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if os.geteuid() == 0 or args.evidence.exists():
        parser.error("Use an ordinary UID and a new evidence file")
    os.umask(0o077)
    bins, pg = args.bin_dir.resolve(), args.postgres_bin_dir.resolve()
    tools = [bins / "l400-runtime", bins / "l400-bootstrap", bins / "l400-session", bins / "clc", bins / "c400c",
             pg / "postgres", pg / "initdb", pg / "psql"]
    previous = args.upgrade_from.resolve() if args.upgrade_from else None
    if previous:
        tools += [previous / "l400-bootstrap", previous / "l400-runtime"]
    hashes = {str(p): sha256(p.read_bytes()).hexdigest() for p in tools}
    report = dict(result="FAIL", scope=__doc__, sha256=hashes, checks=[])

    def check(label, actual, expected=True):
        report["checks"].append(dict(name=label, passed=actual == expected))
        if actual != expected:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with tempfile.TemporaryDirectory(prefix="l400-app-") as directory:
            suite(Path(directory), bins, pg, check, previous)
        report["result"] = "PASS"
    finally:
        with args.evidence.open("x") as stream:
            json.dump(report, stream, indent=2)
            stream.write("\n")


if __name__ == "__main__":
    main()
