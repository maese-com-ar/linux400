#!/usr/bin/env python3
"""Qualify ORDAPP search or order lifecycle with owned PostgreSQL and runtime processes.

Requires prebuilt native SDK and PostgreSQL binaries. Does not install software,
use Docker, inspect /proc, change host services, or accept an existing database.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import uuid

from order_entry_search_support import parse_output, request
from order_report_probe import finish_close, plan_close, snapshot
from order_search_source_routing_probe import verify_source_routing
from test_runtime_database import Session


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1048576), b""):
            h.update(chunk)
    return h.hexdigest()


def receipt_state(client):
    def query(sql):
        return client.call("STRSQL", sql, structured=True)["tables"][0]["rows"]
    return {
        "stock": query("SELECT qty FROM ordapp.stock WHERE sku='NUT'"),
        "receipts": query("SELECT rid,sku,qty,balance FROM ordapp.stkmove "
                          "WHERE rid IN ('RACEA','RACEB') ORDER BY rid"),
    }


def concurrent_receipts(endpoint, pg, socket_dir, env, report, check):
    """Hold the stock row until PostgreSQL observes both native callers waiting."""
    with ExitStack() as stack:
        owner, first, second = [stack.enter_context(closing(Session(endpoint))) for _ in range(3)]
        jobs = [uuid.UUID(c.info["job_id"]).hex for c in (owner, first, second)]
        check("three distinct authenticated jobs for stock contention", len(set(jobs)) == 3)
        before = receipt_state(owner)
        check("fresh competing receipt identifiers", not before["receipts"])
        initial = int(before["stock"][0][0])
        args = [("PGM(ORDAPP/RECEIVE)", f"PARM({rid} NUT {qty})")
                for rid, qty in [("RACEA", 2), ("RACEB", 3)]]
        # Establish each SQL context before starting the two retained CALLs.
        check("both callers observe original stock", all(receipt_state(c) == before for c in (first, second)))
        query = ("SELECT right(usename,32),pid,pg_blocking_pids(pid) FROM pg_stat_activity "
                 "WHERE datname=current_database() AND wait_event_type='Lock' "
                 f"AND right(usename,32) IN ('{jobs[1]}','{jobs[2]}') ORDER BY 1")
        observer = [pg / "psql", "-XqAt", "-h", socket_dir, "-U", "l400fixture",
                    "-d", "linux400", "-v", "ON_ERROR_STOP=1", "-c", query]
        with ThreadPoolExecutor(max_workers=2) as pool:
            owner.call("STRCMTCTL")
            try:
                owner.sql("UPDATE ordapp.stock SET qty=qty WHERE sku='NUT'")
                futures = [pool.submit(c.call, "CALL", *params)
                           for c, params in zip((first, second), args)]
                deadline = time.monotonic() + 10
                while True:
                    observed = subprocess.check_output(observer, env=env, timeout=5, text=True).splitlines()
                    if len(observed) == 2 or any(f.done() for f in futures) or time.monotonic() > deadline:
                        break
                    time.sleep(.025)
                report["stock_contention"] = {"jobs": jobs, "waiters": observed, "before": before}
                check("both native workers blocked in the private PostgreSQL cluster",
                      sorted(row.split("|")[0] for row in observed) == sorted(jobs[1:])
                      and all(not row.endswith("|{}") for row in observed))
                check("neither pending receipt visible to blocking job", receipt_state(owner) == before)
            finally:
                owner.call("ROLLBACK")
            for future in futures:
                future.result()
        after = receipt_state(owner)
        report["stock_contention"]["after"] = after
        check("no lost stock update and a serial balance per receipt",
              after["stock"] == [[str(initial + 5)]] and after["receipts"] in [
                  [["RACEA", "NUT", "2", str(a)], ["RACEB", "NUT", "3", str(b)]]
                  for a, b in [(initial + 2, initial + 5), (initial + 5, initial + 3)]])
        for client, params in zip((second, first), args):
            client.call("CALL", *params, succeeds=False)
            check("peer duplicate refused without a second effect", receipt_state(client) == after)
        return after


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--postgres-bin-dir", type=Path, required=True)
    parser.add_argument("--evidence-dir", type=Path, required=True)
    parser.add_argument("--scenario", choices=("search", "lifecycle"), default="search",
                        help="Use a fresh cluster and catalog per scenario")
    args = parser.parse_args()
    if args.evidence_dir.exists():
        parser.error("Evidence directory must be new; preserve previous results")
    bins, pg = args.bin_dir.resolve(), args.postgres_bin_dir.resolve()
    required = ["l400-runtime", "l400-bootstrap", "l400cmd", "c400c", "clc",
                "l400-order-entry-demo", "libl400.a"]
    for directory, names in [(bins, required), (pg, ["initdb", "postgres", "psql"])]:
        if any(not (directory / name).is_file() for name in names):
            parser.error("Required prebuilt binaries missing")
    if os.getuid() == 0:
        parser.error("This local fixture must run as a normal user")
    args.evidence_dir.mkdir(parents=True)
    evidence = args.evidence_dir.resolve()
    source = Path(__file__).resolve().parents[2] / "examples/order_entry"
    sdk = {name: {"sha256": digest(bins / name),
                  "bytes": (bins / name).stat().st_size,
                  "mode": (bins / name).stat().st_mode & 0o777}
           for name in required}
    report = {"result": "FAIL", "checks": [], "sdk": sdk, "phases": [],
              "scenario": args.scenario,
              "scope": "Current UID, real native C/CL and local PG ORDAPP; "
                       "includes isolated runtime and database restarts, no ISO/full/multiUID/global "
                       "checkpoint, transport lost-ack or power-loss acceptance."}
    directory = Path(tempfile.mkdtemp(prefix="l400-search-pg-"))
    report["temporary_fixture"] = str(directory)
    env = os.environ.copy()
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT",
                "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    env.update(L400_LIB_PATH=str(bins), PYTHONDONTWRITEBYTECODE="1")
    root, data, socket_dir = [directory / n for n in ["root", "data", "pg"]]
    socket_dir.mkdir(mode=0o700)
    endpoint = directory / "runtime.sock"
    runtime_log, pg_log = [directory / n for n in ["runtime.log", "postgres.log"]]
    config, compilers = [directory / n for n in ["database.conf", "toolchain.json"]]
    runtime = postmaster = None

    def checkpoint():
        (evidence / "RESULT.json").write_text(json.dumps(report, indent=2) + "\n")

    def check(label, value):
        report["checks"].append({"label": label, "pass": bool(value)})
        checkpoint()
        print(("PASS " if value else "FAIL ") + label, flush=True)
        if not value:
            raise AssertionError(label)

    def command(argv, name, timeout=120, extra_env=None):
        with (evidence / (name + ".log")).open("x") as stream:
            q = subprocess.run(list(map(str, argv)), env=extra_env or env,
                               stdout=stream, stderr=subprocess.STDOUT, timeout=timeout)
        if q.returncode:
            raise RuntimeError(f"{name}: exit {q.returncode}; inspect preserved log")
        return (evidence / (name + ".log")).read_text()

    def unchanged():
        return all(digest(bins / n) == row["sha256"]
                   and (bins / n).stat().st_size == row["bytes"]
                   and (bins / n).stat().st_mode & 0o777 == row["mode"]
                   for n, row in sdk.items())

    def start_database():
        nonlocal postmaster
        with pg_log.open("a") as stream:
            postmaster = subprocess.Popen(
                [str(pg / "postgres"), "-D", str(data), "-h", "",
                 "-k", str(socket_dir), "-c", "unix_socket_permissions=0700"],
                env=env, stdout=stream, stderr=stream)
        deadline = time.monotonic() + 20
        while True:
            if postmaster.poll() is not None:
                raise RuntimeError("Owned PostgreSQL exited; inspect postgres.log")
            q = subprocess.run([str(pg / "psql"), "-h", str(socket_dir),
                                "-U", "l400fixture", "-d", "postgres", "-XqAt",
                                "-c", "SELECT 1"], env=env, capture_output=True,
                               text=True, timeout=3)
            if q.returncode == 0 and q.stdout.strip() == "1":
                return
            if time.monotonic() > deadline:
                raise TimeoutError("Owned PostgreSQL startup")
            time.sleep(.05)

    def start_runtime():
        nonlocal runtime
        with runtime_log.open("a") as stream:
            runtime = subprocess.Popen(
                [str(bins / "l400-runtime"), "--root", str(root), "--socket",
                 str(endpoint), "--database-config", str(config),
                 "--toolchain-config", str(compilers)],
                env=env, stdout=stream, stderr=stream)
        deadline = time.monotonic() + 15
        while True:
            if runtime.poll() is not None:
                raise RuntimeError("Owned runtime exited; inspect runtime.log")
            try:
                session = Session(endpoint)
                session.close()
                return
            except (FileNotFoundError, ConnectionRefusedError):
                if time.monotonic() > deadline:
                    raise TimeoutError("Owned runtime startup")
                time.sleep(.05)

    def stop_runtime(crash=False):
        nonlocal runtime
        if runtime is not None:
            runtime.kill() if crash else runtime.terminate()
            try:
                code = runtime.wait(timeout=15)
            except subprocess.TimeoutExpired:
                runtime.kill()
                code = runtime.wait(timeout=10)
            runtime = None
            return code

    def observe_idle_history():
        # EOF on a probe socket is not an acknowledgement of the server's
        # history close. These are quiescent reopens, not atomic-write cuts.
        deadline = time.monotonic() + 5
        while True:
            headers, pending = [], []
            for path in (root / ".interactive-logs").iterdir():
                if path.name == ".runtime.lock":
                    continue
                if re.fullmatch(r"[0-9a-f]{32}\.page-[0-9]{4}\.json", path.name):
                    continue
                if re.fullmatch(r"[0-9a-f]{32}\.json", path.name):
                    headers.append(json.loads(path.read_text()))
                else:
                    pending.append(path.name)
            if headers and not pending and all(h.get("closure") is True for h in headers):
                return True
            if time.monotonic() > deadline:
                return False
            time.sleep(.01)

    checkpoint()
    try:
        for enabled, count in [(False, 7), (True, 9)]:
            argv = [bins / "l400-order-entry-demo", "--source-dir", source]
            if enabled:
                argv.append("--with-search")
            record = json.loads(command(argv, "preflight-" + str(count)))
            check(f"compiled importer preflight explicitly selects {count} sources",
                  record["status"] == "CHECKED"
                  and record["with_search"] is enabled
                  and len(record["sources"]) == count
                  and not root.exists())
        command([pg / "initdb", "-D", data, "--no-locale", "--encoding=UTF8",
                 "--username=l400fixture", "--auth-local=trust",
                 "--auth-host=reject", "--no-instructions"], "initdb")
        report["postgres_version"] = command([pg / "postgres", "--version"], "pg-version").strip()
        start_database()
        command([pg / "psql", "-h", socket_dir, "-U", "l400fixture",
                 "-d", "postgres", "-Xv", "ON_ERROR_STOP=1", "-c",
                 "CREATE DATABASE linux400"], "create-private-database")
        root.mkdir(mode=0o700)  # New private catalog, independent of the invoking shell umask.
        command([bins / "l400-bootstrap", "--root", root, "--quiet"], "bootstrap")
        config.write_text(f"host={socket_dir} user=l400fixture dbname=linux400")
        compilers.write_text(json.dumps({"library_directory": str(bins),
                                        "c": str(bins / "c400c"),
                                        "cl": str(bins / "clc")}))
        config.chmod(0o600)
        compilers.chmod(0o600)
        start_runtime()
        verify_source_routing(endpoint, root, check)
        client_env = dict(env, L400_RUNTIME_SOCKET=str(endpoint))
        install = [bins / "l400-order-entry-demo", "--source-dir", source,
                   "--with-search", "--install"]
        if args.scenario == "lifecycle":
            install.append("--with-report")
        # Presence of an inherited capability prevents fallback even with a
        # valid standalone socket available.
        inherited = subprocess.run(list(map(str, install)),
                                   env=dict(client_env, L400_RUNTIME_FD="invalid"),
                                   capture_output=True, text=True, timeout=10)
        (evidence / "install-inherited-refused.log").write_text(inherited.stderr)
        check("importer refuses an inherited job without publishing ORDAPP",
              inherited.returncode == 1
              and "inherited job channel is not supported" in inherited.stderr
              and not (root / "ORDAPP").exists())
        installed = json.loads(command(
            install, "install-search", extra_env=client_env))
        check("actual authenticated importer installs the optional native search kit",
              installed["status"] == "INSTALLED" and installed["with_search"]
              and installed["search_driver"] == "ORDAPP/FINDRUN")
        # A standalone read-only usability smoke is separate from the
        # stronger retained-job and restart checks in the full probe below.
        smoke = Session(endpoint)
        try:
            query = request("C", "Reference customer one", "", "10")
            reply = smoke.call("CALL", "PGM(ORDAPP/FINDRUN)",
                               "PARM(C 'Reference customer one' '' 10)")
            page = parse_output(reply["message"], query)
            check("standalone native FINDRUN resolves the seeded customer via LF",
                  page["page"]["count"] == 1 and not page["page"]["more"]
                  and [row["id"] for row in page["rows"]] == ["C1"])
        finally:
            smoke.close()
        search = args.scenario == "search"
        probe = Path(__file__).with_name("test_order_search_database.py" if search
                                        else "test_order_entry_database.py")
        previous = evidence / "native-initial.json"
        command([sys.executable, probe, "--runtime-socket", endpoint,
                 *(["--prepare-fixture"] if search else []),
                 "--evidence", previous], "native-initial", timeout=240)
        initial = json.loads(previous.read_text())
        check("initial C/CL " + args.scenario + " probe passes", initial["result"] == "PASS"
              and initial["runtime_peer"]["pid"] == runtime.pid)
        peers = {runtime.pid}
        for phase in ["orderly", "runtime-crash", "database-crash"]:
            check("all interactive closures are durable before " + phase,
                  observe_idle_history())
            old_runtime = runtime.pid
            runtime_exit = stop_runtime(crash=phase == "runtime-crash")
            check("owned runtime exit matches requested " + phase,
                  runtime_exit == (-signal.SIGKILL if phase == "runtime-crash" else 0))
            old_database, database_exit = postmaster.pid, None
            if phase == "database-crash":
                postmaster.kill()
                database_exit = postmaster.wait(timeout=10)
                postmaster = None
                check("owned database crash was observed", database_exit == -signal.SIGKILL)
                start_database()
                check("database reopen uses a new owned postmaster", postmaster.pid != old_database)
            start_runtime()
            current = evidence / ("native-" + phase + ".json")
            command([sys.executable, probe, "--runtime-socket", endpoint,
                     "--verify-restart", previous, "--evidence", current],
                    "native-" + phase, timeout=180)
            result = json.loads(current.read_text())
            check(phase + " preserves " + args.scenario + " business rows and IDs",
                  result["result"] == "PASS" and result["runtime_peer"]["pid"] == runtime.pid
                  and runtime.pid not in peers)
            peers.add(runtime.pid)
            report["phases"].append({"phase": phase, "runtime_before": old_runtime,
                                     "runtime_after": runtime.pid, "runtime_exit": runtime_exit,
                                     "postmaster_before": old_database,
                                     "postmaster_after": postmaster.pid,
                                     "postmaster_exit": database_exit})
            previous = current
            check("frozen native artifacts remain identical after " + phase, unchanged())
        check("complete history has four distinct runtime peers", len(peers) == 4)
        if search:
            check("LF probe independently retained the four peers",
                  len(json.loads(previous.read_text())["peer_history"]) == 4)
        else:
            after = concurrent_receipts(endpoint, pg, socket_dir, env, report, check)
            check("competing jobs closed durably before restart", observe_idle_history())
            check("clean stop after both receipts", stop_runtime() == 0)
            start_runtime()
            with closing(Session(endpoint)) as reopened:
                check("new runtime preserves both balances and unique receipts",
                      runtime.pid not in peers and receipt_state(reopened) == after and unchanged())
            with closing(Session(endpoint)) as owner, closing(Session(endpoint)) as app:
                number = plan_close(owner, app, check)
            check("clean stop with batch close held", observe_idle_history() and stop_runtime() == 0)
            start_runtime()
            with closing(Session(endpoint)) as owner, closing(Session(endpoint)) as app:
                expected = finish_close(owner, app, number, check)
            check("clean stop after close and retries", observe_idle_history() and stop_runtime() == 0)
            start_runtime()
            with closing(Session(endpoint)) as reopened:
                check("receipt, original spool and balances survive service restart", snapshot(reopened) == expected)
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
    finally:
        try:
            stop_runtime()
        finally:
            if postmaster is not None:
                postmaster.send_signal(signal.SIGINT)
                try:
                    postmaster.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    postmaster.kill()
                    postmaster.wait(timeout=10)
            for log in [runtime_log, pg_log]:
                if log.exists():
                    shutil.copy2(log, evidence / log.name)
            if report["result"] == "PASS":
                shutil.rmtree(directory)
                report["temporary_fixture_removed"] = True
            else:
                report["temporary_fixture_preserved_for_diagnosis"] = True
            checkpoint()
    if report["result"] != "PASS":
        raise SystemExit(report.get("error", "FAIL"))


if __name__ == "__main__":
    main()
