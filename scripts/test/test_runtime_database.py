#!/usr/bin/env python3
"""Exercise actual Linux/400 sessions against disposable PostgreSQL over Unix sockets."""
import argparse
from contextlib import closing
import json
import os
import secrets
import shlex
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time
import uuid

from runtime_g06_readiness import command as postgres_entrypoint_readiness

from fixture_images import POSTGRES as IMAGE


def run(*args, **kwargs):
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=60, check=True, **kwargs)
    except subprocess.CalledProcessError as error:
        print(error.stdout, error.stderr, flush=True)
        raise


# The official entrypoint expects POSTGRES_PASSWORD. Supply it inside the
# isolated container over a private FIFO, never in Docker metadata or argv.
# The tmpfs disappears on a container restart, so each start gets a new FIFO.
POSTGRES_INIT = """
mkfifo -m 600 /run/l400-auth/init
IFS= read -r POSTGRES_PASSWORD < /run/l400-auth/init
rm /run/l400-auth/init
export POSTGRES_PASSWORD
exec "$@"
"""
POSTGRES_SEND = """
while ! test -p /run/l400-auth/init; do sleep 0.1; done
exec cat > /run/l400-auth/init
"""


def start_postgres(container, password):
    run("docker", "start", container)
    run("docker", "exec", "-i", container, "sh", "-ec", POSTGRES_SEND, input=password + "\n")


def postgres_admin(container, password, sql):
    return run("docker", "exec", "-i", container, "sh", "-ec",
               'IFS= read -r PGPASSWORD; export PGPASSWORD; exec psql "$@"', "psql",
               "-h", "/probe", "-U", "postgres", "-d", "linux400", "-XqAt",
               "-v", "ON_ERROR_STOP=1", "-c", sql, input=password + "\n").stdout.strip()


def wait_until(predicate, label, seconds=30):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.05)
    raise TimeoutError(label)


class UnexpectedResponse(AssertionError):
    """Retain the structured outcome for tests which must reconcile an operation."""
    def __init__(self, command, arguments, response):
        super().__init__(f"{command} {arguments}: {response}")
        self.response = response


class Session:
    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(40)
        self.socket.connect(str(path))
        self.info = self.call("SESSION")["session"]

    def close(self):
        self.socket.close()

    def receive(self, count):
        data = b""
        while len(data) < count:
            chunk = self.socket.recv(count - len(data))
            if not chunk:
                raise EOFError("Runtime disconnected")
            data += chunk
        return data

    def call(self, command, *arguments, succeeds=True, structured=False):
        data = json.dumps({"version": 1, "command": command, "arguments": arguments, "structured": structured}).encode()
        self.socket.sendall(struct.pack("!I", len(data)) + data)
        response = json.loads(self.receive(struct.unpack("!I", self.receive(4))[0]))
        if (response["code"] == "CPF0000") != succeeds:
            raise UnexpectedResponse(command, arguments, response)
        return response

    def sql(self, source, succeeds=True):
        return self.call("STRSQL", source, succeeds=succeeds)["message"]

    def write(self, file, values, *arguments, succeeds=True):
        literal = json.dumps(values).replace("'", "''")
        return self.call("WRTPFM", f"FILE({file})", f"VALUES('{literal}')", *arguments, succeeds=succeeds)


def prepare_workers(runtime_socket, caller, subsystem, queue):
    """Create two slots in a private queue without reusing a job bound to SQL."""
    from order_report_probe import records

    with closing(Session(runtime_socket)) as operator:
        if operator.info["uid"] != caller.info["uid"] or operator.info["job_id"] == caller.info["job_id"]:
            raise ValueError("Expected an independent operator job for the same UID")
        sbs, jobq = f"SBS(QSYS/{subsystem})", f"JOBQ(QSYS/{queue})"
        (subsystem_row,) = records(operator, "L400CRTSBSD", sbs)
        (queue_row,) = records(operator, "L400CRTJOBQ", jobq)
        sid, qid = subsystem_row["OBJECT_ID"], queue_row["OBJECT_ID"]
        if not sid or not qid or sid == qid:
            raise ValueError("Missing or ambiguous private batch identities")
        operator.call("L400ADDSBSD", sbs, f"OBJID({sid})", "MAXACT(2)")
        operator.call("L400ADDJOBQE", jobq, f"OBJID({qid})", sbs, f"SBSID({sid})", "MAXACT(2)")
        operator.call("STRSBS", f"SBS({subsystem})")
        operator.call("RLSJOBQ", f"JOBQ({queue})")
        return sid, qid


def main():
    from runtime_evidence import check_order_outputs, new_report, write_report

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=new_report)
    parser.add_argument("--clients", action="store_true", help="Exercise compiled C/CL and real TUI screen clients")
    parser.add_argument("--cobol", action="store_true", help="Exercise real GnuCOBOL/C programs; requires cobc and cob400c")
    parser.add_argument("--records", action="store_true", help="Exercise job-local record cursors and locking")
    parser.add_argument("--dds", action="store_true", help="Compile real DDS definitions and verify catalog migration")
    parser.add_argument("--pg-tmpfs-mb", type=int, choices=[128, 256, 512, 1024], help="Explicit disposable RAM PGDATA; tests postmaster crash, never container/power/disk durability")
    parser.add_argument("--call", action="store_true", help="Compile and invoke native programs in the calling job")
    parser.add_argument("--toolchain-bin-dir", type=Path, help="Native toolchain artifacts when service/TUI binaries are instrumented")
    parser.add_argument("--authorities", action="store_true", help="Exercise data authorities through different kernel UIDs")
    parser.add_argument("--catalog", action="store_true", help="Exercise object catalog and lifecycle commands")
    parser.add_argument("--journal", action="store_true", help="Inspect committed journal metadata, transaction ordering and restart; not receiver/replay acceptance")
    parser.add_argument("--journal-receivers", action="store_true", help="Sealed snapshots, private PF recovery and manual retention. Requires --journal")
    parser.add_argument("--batch", action="store_true", help="Verify native SBMJOB -> PostgreSQL -> WRKACTJOB within 30s")
    parser.add_argument("--long-batch", action="store_true", help="Opt-in45s host fixture, >30s native jobs and SQL cancellation")
    parser.add_argument("--decimal-data-areas", action="store_true", help="Decimal area/PF namespace collision and independent filesystem journal versus SQL rollback")
    parser.add_argument("--order-close", action="store_true", help="Compile D11C and run D11D against this isolated PostgreSQL fixture, including runtime/database crash reopen")
    parser.add_argument("--order-close-concurrency", action="store_true", help="Also require the independent D11D two-worker overlap case; requires --order-close")
    parser.add_argument("--order-entry", action="store_true", help="Compile consolidated D11G/H/I ORDAPP and exercise lifecycle plus three real reopen phases in this isolated fixture")
    order_matrix = parser.add_mutually_exclusive_group()
    order_matrix.add_argument("--order-entry-races", action="store_true", help="Two-worker order races without forced worker termination")
    order_matrix.add_argument("--order-entry-faults", action="store_true", help="D11P native races and worker cuts before/after COMMIT; requires --order-entry and exact candidate")
    parser.add_argument("--order-entry-candidate", help="Exact 40-hex business source commit, required with --order-entry-races or --order-entry-faults")
    parser.add_argument("--retention-only", action="store_true",
                        help="Check job isolation, disconnect rollback and retained QTEMP after runtime crash only")
    args = parser.parse_args()
    if args.retention_only and any(value is True for key, value in vars(args).items() if key != "retention_only"):
        parser.error("--retention-only cannot be combined with other scenarios")
    matrix = "races" if args.order_entry_races else "faults" if args.order_entry_faults else None
    if matrix and (not args.order_entry or args.order_entry_candidate is None):
        parser.error(f"--order-entry-{matrix} requires --order-entry and --order-entry-candidate")
    if args.order_entry_candidate is not None and not matrix:
        parser.error("--order-entry-candidate requires --order-entry-races or --order-entry-faults")
    if matrix:
        from order_entry_fault_sources import source_manifest
        source_manifest(Path(__file__).resolve().parents[2], args.order_entry_candidate)
    if args.order_entry and (not args.call or args.evidence is None):
        parser.error("--order-entry requires --call and a NEW --evidence path")
    if args.order_close_concurrency and not args.order_close:
        parser.error("--order-close-concurrency requires --order-close")
    if args.order_close and (not args.call or not args.cobol or args.evidence is None):
        parser.error("--order-close requires --call --cobol and a new --evidence path")
    if args.journal_receivers and not args.journal:
        parser.error("--journal-receivers requires --journal")
    if args.long_batch and not args.batch:
        parser.error("--long-batch requires --batch")
    if args.evidence:
        try:
            check_order_outputs(args.evidence, entry=args.order_entry,
                                faults=args.order_entry_faults, races=args.order_entry_races, close=args.order_close)
        except argparse.ArgumentTypeError as error:
            parser.error(str(error))
        args.evidence.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    binaries = args.bin_dir.resolve()
    toolchain = (args.toolchain_bin_dir or args.bin_dir).resolve()
    for binary in ("l400-runtime", "l400cmd", "l400-bootstrap"):
        if not (binaries / binary).is_file():
            raise RuntimeError(f"Build {binary} before running the test")
    if args.batch and not (binaries / "examples/runtime_client_probe").is_file():
        parser.error("Build the native runtime_client_probe before --batch")
    container = "linux400-runtime-db-" + uuid.uuid4().hex
    evidence = {"scope": "D02/D04 service integration; not full G06 acceptance", "checks": [], "blocked_checks": []}
    created = False
    child = None
    sessions = []

    def check(label, actual, expected=True):
        if actual != expected:
            raise AssertionError(f"{label}: expected {expected!r}, got {actual!r}")
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def blocked(label, reason, **details):
        evidence["blocked_checks"].append({"label": label, "reason": reason, **details})
        print("BLOCKED", label, reason, flush=True)

    authority_peers = args.authorities
    if args.authorities:
        uid_map = Path("/proc/self/uid_map").read_text().split()
        gid_map = Path("/proc/self/gid_map").read_text().split()
        # This transport crosses Docker/host namespaces and requires identical,
        # complete mappings. Never treat an overflow UID as a real NSS account.
        if uid_map != ["0", "0", "4294967295"] or gid_map != ["0", "0", "4294967295"]:
            authority_peers = False
            blocked("cross-namespace authority peer matrix",
                    "Receiver UID/GID mappings cannot certify the requested foreign peers; use test_runtime_authority_domain.py",
                    uid_map=uid_map, gid_map=gid_map)

    with tempfile.TemporaryDirectory(prefix="l400-pg-") as temporary:
        directory = Path(temporary)
        root = directory / "root"
        root.mkdir(mode=0o700)
        socket_dir = directory / "pg"
        socket_dir.mkdir(mode=0o777)
        socket_dir.chmod(0o777)  # enclosing directory is private to the test UID
        runtime_socket = directory / "runtime.sock"
        password = secrets.token_hex(32)
        config = f"host={socket_dir} user=postgres dbname=linux400 password={password}"
        runtime_log = directory / "runtime.log"
        toolchain_arguments = []
        if args.call or args.batch or args.decimal_data_areas:
            compiler_config = directory / "toolchain.json"
            cobol_wrapper = directory / "cobol-wrapper"
            compiler_env = {key: os.environ[key] for key in ["COBC", "COB_CONFIG_DIR", "COB_COPY_DIR", "COB_CFLAGS", "COB_LIBS", "LD_LIBRARY_PATH"] if key in os.environ}
            if compiler_env.get("LD_LIBRARY_PATH"):
                compiler_env["COB_LIBS"] = compiler_env.get("COB_LIBS", "-lcob") + " -Wl,-rpath," + compiler_env["LD_LIBRARY_PATH"]
            cobol_wrapper.write_text("#!/bin/sh\n" + "\n".join(f"export {key}={shlex.quote(value)}" for key, value in compiler_env.items()) + f"\nexec {shlex.quote(str(toolchain / 'cob400c'))} \"$@\"\n")
            cobol_wrapper.chmod(0o700)
            compiler_config.write_text(json.dumps({"library_directory": str(toolchain), "c": str(toolchain / "c400c"), "cl": str(toolchain / "clc"), "cobol": str(cobol_wrapper)}))
            compiler_config.chmod(0o600)
            toolchain_arguments = ["--toolchain-config", str(compiler_config)]

        def admin(sql):
            return postgres_admin(container, password, sql)

        def downgrade_catalog(sql):
            # This private, stopped cluster has no V8 lists at these checkpoints.
            # A real V7 shape must not contain the tables or identity sequences.
            admin("DROP TABLE l400_catalog.list_users, l400_catalog.list_objects, "
                  "l400_catalog.list_audit, l400_catalog.authorization_lists; " + sql)

        def disconnect_retaining_role(session):
            job_id = uuid.UUID(hex=session.info["job_id"]).hex
            role = f"'l400_' || (SELECT oid FROM pg_database WHERE datname=current_database()) || '_j_{job_id}'"
            role_oid = admin(f"SELECT oid FROM pg_roles WHERE rolname={role}")
            if not role_oid.isdecimal():
                raise AssertionError("Missing unique PostgreSQL job role")
            active = f"SELECT count(*) FROM pg_stat_activity WHERE usesysid={role_oid}"
            check("job has one live PostgreSQL backend before disconnect", admin(active), "1")
            session.close()
            wait_until(lambda: admin(active) == "0", "disconnected job backend exit")
            check("backend exit preserves the job role", admin(f"SELECT oid FROM pg_roles WHERE rolname={role}"), role_oid)
            return admin(f"SELECT rolname FROM pg_roles WHERE oid={role_oid}")

        crashed_postmaster = None
        def ready():
            if args.pg_tmpfs_mb:
                probe = 'pid=$(cat /tmp/l400-pg-child 2>/dev/null) && test -n "$pid" && test "$(cat /proc/$pid/comm 2>/dev/null)" = postgres && pg_isready -h /probe -U postgres'
                if crashed_postmaster:
                    probe = f'test "$(cat /tmp/l400-pg-child 2>/dev/null)" != "{crashed_postmaster}" && ' + probe
                readiness_argv = ["sh", "-c", probe]
            else:
                readiness_argv = postgres_entrypoint_readiness()
            result = subprocess.run(["docker", "exec", container, *readiness_argv],
                                    capture_output=True, timeout=10)
            return result.returncode == 0

        if args.long_batch:
            toolchain_arguments.extend(["--batch-execution-seconds", "45"])

        def start():
            nonlocal child
            with runtime_log.open("a") as log:
                child = subprocess.Popen([str(binaries / "l400-runtime"), "--require-command-catalog", "--root", str(root),
                                          "--socket", str(runtime_socket), "--database-config-stdin", *toolchain_arguments],
                                         stdin=subprocess.PIPE, stdout=log, stderr=log, text=True)
                with child.stdin:
                    child.stdin.write(config)
            def listening():
                if child.poll() is not None:
                    raise RuntimeError(runtime_log.read_text())
                return runtime_socket.exists() and "runtime ready" in runtime_log.read_text()
            wait_until(listening, "runtime startup")

        def connect():
            session = Session(runtime_socket)
            sessions.append(session)
            return session

        def check_qtemp_isolation(scope, name):
            # Require both the local namespace refusal and a real server
            # denial on that same observer. A fenced job cannot satisfy both.
            observer = connect()
            missing = observer.call("DSPPFM", f"FILE(QTEMP/{name})", succeeds=False)
            check(f"retained QTEMP/{name} stays outside a fresh job",
                  "42P01 (Session/NotSent)" in missing["message"])
            denied = observer.sql(f'SELECT * FROM l400_temp_{scope}."{name.lower()}"', succeeds=False)
            check(f"prior job's SQL access to {name} cannot be adopted", "42501" in denied)
            observer.close()

        def check_retained_lf():
            temporary_lf = connect()
            temporary_lf.call("CRTLF", "FILE(QTEMP/INDEX)", "SRCFILE(QGPL/ACCOUNTS)", "KEY(TEAM)")
            lf_scope = uuid.UUID(hex=temporary_lf.info["job_id"]).hex
            index_query = ("SELECT o.id, i.oid FROM l400_catalog.objects o "
                           "JOIN pg_class i ON i.oid=to_regclass('l400_data.lf_' || o.id) "
                           f"WHERE o.scope='{lf_scope}' AND o.library='QTEMP' AND o.name='INDEX' "
                           "AND o.attribute='LF' AND i.relkind='i'")
            index_identity = admin(index_query)
            check("QTEMP LF has a physical access path", bool(index_identity))
            disconnect_retaining_role(temporary_lf)
            check("disconnect retains the original QTEMP LF and index", admin(index_query), index_identity)
            check_qtemp_isolation(lf_scope, "INDEX")
            return index_query, index_identity

        def check_disconnected_transaction(observer):
            disconnected = connect()
            disconnected.call("STRCMTCTL")
            disconnected.sql("INSERT INTO qgpl.entries(key,data) VALUES('DISCONNECT','discard')")
            disconnect_retaining_role(disconnected)
            check("disconnect rolls back SQL", "DISCONNECT" not in observer.sql("SELECT * FROM qgpl.entries"))

        def restart_with_retained_qtemp(crash_job, index_query, index_identity):
            crash_job.call("CRTPF", "FILE(QTEMP/CRASH)")
            crash_scope = uuid.UUID(hex=crash_job.info["job_id"]).hex
            crash_query = ("SELECT id FROM l400_catalog.objects WHERE library='QTEMP' "
                           f"AND scope='{crash_scope}' AND name='CRASH' AND attribute='PF'")
            crash_pf = admin(crash_query)
            check("crash fixture has a job-scoped PF", crash_pf.isdecimal())
            crash_job.call("STRCMTCTL")
            crash_job.write("QGPL/ACCOUNTS", {"BAL": "55.55"}, "RRN(1)")
            child.kill()
            child.wait(timeout=10)
            for session in sessions:
                session.close()
            runtime_log.write_text("")
            start()
            recovered = connect()
            check("restart retains the interrupted job's QTEMP PF", admin(crash_query), crash_pf)
            check("restart retains the disconnected job's LF and index", admin(index_query), index_identity)
            check_qtemp_isolation(crash_scope, "CRASH")
            return recovered

        try:
            run("docker", "image", "inspect", IMAGE, "--format", "{{.Id}}")
            storage_arguments = []
            server_arguments = ["docker-entrypoint.sh", "postgres", "-c", "unix_socket_directories=/var/run/postgresql,/probe",
                                "-c", "listen_addresses=", "-c", "track_commit_timestamp=on"]
            if args.pg_tmpfs_mb:
                storage_arguments = ["--tmpfs", f"/var/lib/postgresql:rw,size={args.pg_tmpfs_mb}m"]
                # Keep this NEW container alive while the real postmaster dies;
                # Docker unmounts a container tmpfs when that container stops.
                supervisor = 'while :; do "$@" & child=$!; printf "%s\\n" "$child" > /tmp/l400-pg-child; wait "$child"; sleep 0.1; done'
                server_arguments = ["sh", "-c", supervisor, "supervisor", *server_arguments]
                evidence["pg_storage"] = {"kind": "container tmpfs", "size_mb": args.pg_tmpfs_mb, "crash_scope": "real postmaster SIGKILL with container kept alive", "disk_container_restart_and_power_durability_qualified": False}
            run("docker", "create", "--name", container, "--network", "none",
                "--label", "linux400.purpose=runtime-database-test", "--mount",
                f"type=bind,source={socket_dir},target=/probe",
                "--tmpfs", "/run/l400-auth:rw,noexec,nodev,nosuid,mode=0700",
                "-e", "POSTGRES_DB=linux400", "-e", "POSTGRES_INITDB_ARGS=--auth-local=scram-sha-256",
                "--entrypoint", "sh", *storage_arguments, IMAGE, "-ec", POSTGRES_INIT, "bootstrap", *server_arguments)
            created = True
            start_postgres(container, password)
            wait_until(ready, "PostgreSQL startup")
            # Verify actual authentication rules instead of trusting initdb environment.
            run("docker", "exec", container, "sh", "-c",
                "printf '%s\\n' 'local all all scram-sha-256' > \"$PGDATA/pg_hba.conf\"")
            admin("SELECT pg_reload_conf()")
            check("private database socket uses password authentication",
                  admin("SELECT count(*) FROM pg_hba_file_rules WHERE auth_method <> 'scram-sha-256'"), "0")
            evidence["version"] = admin("SELECT version()")
            evidence["image"] = run("docker", "inspect", "--format", "{{.Image}}", container).stdout.strip()
            env = {**os.environ, "L400_ROOT": str(root), "L400_RUN_DIR": str(directory / "run")}
            run(str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet", env=env)
            if args.order_close:
                # Same explicit synthetic-spool laboratory contract as D11A.
                # Only this newly created private root; never an installed root
                # or a marker created/adopted by the application installer.
                fd = os.open(root / ".synthetic-spool-fixture", os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
                with os.fdopen(fd, "wb") as marker:
                    marker.write(b"linux400-test-only")
                evidence["synthetic_spool_fixture"] = True
            if args.authorities:
                # Install the unchanged version-1 catalog and a real PF before
                # the new runtime opens it. The migration must preserve records.
                admin((Path(__file__).resolve().parents[2] / "libl400/src/postgres/catalog.sql").read_text())
                admin("INSERT INTO l400_catalog.objects(scope,library,name,attribute,owner_uid,sql_schema,fields_json,keys_json) "
                      f"VALUES('','QGPL','MIGRATED','PF',{os.getuid()},'qgpl',"
                      "'[ {\"name\":\"KEY\",\"kind\":{\"Char\":80},\"nullable\":false}, {\"name\":\"DATA\",\"kind\":{\"Char\":1024},\"nullable\":false} ]','[]'); "
                      "INSERT INTO l400_catalog.members(object_id,name,next_rrn) VALUES(1,'PF_MEMBER',2); "
                      "CREATE SCHEMA qgpl; CREATE TABLE l400_data.pf_1(_member text NOT NULL,_rrn bigint NOT NULL,key varchar(80),data varchar(1024)); "
                      "INSERT INTO l400_data.pf_1 VALUES('PF_MEMBER',1,'OLD','preserved'); "
                      "CREATE VIEW qgpl.migrated WITH(security_invoker=true) AS SELECT _rrn AS rrn,key,data FROM l400_data.pf_1 WHERE _member='PF_MEMBER'")
            start()
            first, second = connect(), connect()
            if args.retention_only:
                evidence["scope"] = "RetainOnly on PostgreSQL: disconnect and runtime crash, no retirement or replay"
                first.call("CRTPF", "FILE(QGPL/ACCOUNTS)", "FIELDS(TEAM:CHAR:8,BAL:DEC:31:2)")
                first.call("CRTPF", "FILE(QGPL/ENTRIES)")
                first.write("QGPL/ACCOUNTS", {"TEAM": "SHARED", "BAL": "77.77"})
                index_query, index_identity = check_retained_lf()
                check_disconnected_transaction(second)
                recovered = restart_with_retained_qtemp(first, index_query, index_identity)
                check("runtime crash preserves only committed balances",
                      recovered.call("STRSQL", "SELECT bal FROM qgpl.accounts", structured=True)["tables"][0]["rows"],
                      [["77.77"]])
                evidence["result"] = "passed"
                print(json.dumps(evidence, indent=2))
                return
            if args.decimal_data_areas:
                from decimal_data_area_probe import exercise_postgres
                exercise_postgres(first, second, check)
            if args.journal_receivers:
                first.call("CRTPF", "FILE(QGPL/JRNV6)")
                first.write("QGPL/JRNV6", {"KEY": "V6", "DATA": "preserved before migration"})
                legacy = admin("SELECT jsonb_agg(j ORDER BY sequence)::text FROM l400_catalog.journal j JOIN l400_catalog.objects o ON o.id=j.object_id WHERE o.name='JRNV6'")
                first.close()
                second.close()
                child.terminate()
                child.wait(timeout=40)
                # Reconstruct an actual v6 schema before receiver creation.
                downgrade_catalog("DROP TABLE l400_catalog.journal_receiver_entries,l400_catalog.journal_receivers,l400_catalog.journal_receiver_events; DROP INDEX l400_catalog.journal_object_sequence; UPDATE l400_catalog.version SET version=6")
                runtime_log.write_text("")
                start()
                first, second = connect(), connect()
                check("version-6 receiver migration preserves exact journal images actor and records",
                      admin("SELECT version FROM l400_catalog.version") == "8" and
                      admin("SELECT jsonb_agg(j ORDER BY sequence)::text FROM l400_catalog.journal j JOIN l400_catalog.objects o ON o.id=j.object_id WHERE o.name='JRNV6'") == legacy and
                      "preserved before migration" in first.call("DSPPFM", "FILE(QGPL/JRNV6)")["message"])
            if args.authorities:
                check("version-1 migration preserves typed file data", "preserved" in first.call("DSPPFM", "FILE(QGPL/MIGRATED)")["message"] and "preserved" in first.sql("SELECT * FROM qgpl.migrated"))
            if args.catalog and args.authorities:
                # Reconstruct the exact v2 metadata shape to exercise the direct
                # v2 -> v8 path, retaining data and a persisted private grant.
                first.close()
                second.close()
                child.terminate()
                child.wait(timeout=40)
                downgrade_catalog("DROP TABLE l400_catalog.object_audit; ALTER TABLE l400_catalog.objects DROP COLUMN text,DROP COLUMN created_at,DROP COLUMN changed_at,DROP COLUMN dds_source,DROP COLUMN descending_json; ALTER TABLE l400_catalog.journal ADD CONSTRAINT journal_object_id_fkey FOREIGN KEY(object_id) REFERENCES l400_catalog.objects(id) ON DELETE CASCADE; UPDATE l400_catalog.version SET version=2; INSERT INTO l400_catalog.authorities VALUES(1,'USER',65534,'NOBODY',1)")
                runtime_log.write_text("")
                start()
                first, second = connect(), connect()
                first.call("CHKOBJAUT","OBJ(QGPL/MIGRATED)","OBJTYPE(*FILE)","USER(NOBODY)","AUT(*USE)")
                check("version-2 migration preserves data and private authority", "preserved" in first.sql("SELECT * FROM qgpl.migrated") and admin("SELECT version FROM l400_catalog.version")=="8")
                if args.dds:
                    first.close()
                    second.close()
                    child.terminate()
                    child.wait(timeout=40)
                    downgrade_catalog("ALTER TABLE l400_catalog.objects DROP COLUMN dds_source,DROP COLUMN descending_json; UPDATE l400_catalog.version SET version=3")
                    runtime_log.write_text("")
                    start()
                    first, second = connect(), connect()
                    check("version-3 migration preserves data and private grants",
                          "preserved" in first.sql("SELECT * FROM qgpl.migrated") and
                          admin("SELECT version FROM l400_catalog.version")=="8" and
                          admin("SELECT count(*) FROM l400_catalog.authorities WHERE object_id=1 AND subject_id=65534")=="1")
            if args.dds and args.catalog and args.authorities:
                first.call("CRTPF", "FILE(QGPL/MIGRKEY)", "FIELDS(ID:INT)", "KEY(ID)")
                first.sql("INSERT INTO qgpl.migrkey(id) VALUES (2),(1)")
                first.close()
                second.close()
                child.terminate()
                child.wait(timeout=40)
                downgrade_catalog("ALTER TABLE l400_catalog.objects DROP COLUMN descending_json; UPDATE l400_catalog.version SET version=4")
                runtime_log.write_text("")
                start()
                first, second = connect(), connect()
                rows=first.call("DSPPFM", "FILE(QGPL/MIGRKEY)", structured=True)["tables"][0]["rows"]
                check("version-4 migration preserves ascending order, data and grants",
                      [r[1] for r in rows]==["1","2"] and
                      admin("SELECT version FROM l400_catalog.version")=="8" and
                      admin("SELECT count(*) FROM l400_catalog.authorities WHERE object_id=1 AND subject_id=65534")=="1")
            if args.dds and args.catalog and args.authorities:
                first.close()
                second.close()
                child.terminate()
                child.wait(timeout=40)
                downgrade_catalog("UPDATE l400_catalog.version SET version=5")
                runtime_log.write_text("")
                start()
                first, second = connect(), connect()
                check("version-5 migration preserves pre-temporal data and grants",
                      "preserved" in first.sql("SELECT * FROM qgpl.migrated") and
                      admin("SELECT version FROM l400_catalog.version")=="8" and
                      admin("SELECT count(*) FROM l400_catalog.authorities WHERE object_id=1 AND subject_id=65534")=="1")
            if args.catalog and args.authorities:
                first.close()
                second.close()
                child.terminate()
                child.wait(timeout=40)
                downgrade_catalog("UPDATE l400_catalog.version SET version=7")
                runtime_log.write_text("")
                start()
                first, second = connect(), connect()
                check("version-7 migration preserves private grants and starts without list links",
                      admin("SELECT version FROM l400_catalog.version") == "8" and
                      admin("SELECT count(*) FROM l400_catalog.list_objects") == "0" and
                      admin("SELECT count(*) FROM l400_catalog.authorities WHERE object_id=1 AND subject_id=65534") == "1" and
                      "preserved" in first.sql("SELECT * FROM qgpl.migrated"))
            if authority_peers:
                from runtime_authority_probe import exercise
                exercise(first, runtime_socket, binaries, admin, check, blocked=blocked)
            if args.catalog:
                from runtime_library_probe import exercise as exercise_library
                exercise_library(first, second, admin, check)
                from runtime_catalog_probe import exercise as exercise_catalog
                exercise_catalog(first, second, admin, check)
                from runtime_signoff_probe import exercise as exercise_signoff
                exercise_signoff(connect, admin, check)
                from runtime_copy_probe import exercise as exercise_copy
                exercise_copy(first, second, admin, check)
                from runtime_integrity_probe import exercise as exercise_integrity
                exercise_integrity(first, second, admin, check)
                from runtime_description_probe import exercise as exercise_descriptions
                exercise_descriptions(first, second, admin, check)
                if args.call:
                    from runtime_signoff_probe import exercise_compiled
                    exercise_compiled(connect, root, admin, check)
                    from runtime_catalog_pairs import exercise as exercise_pairs
                    exercise_pairs(first, check)
                    from runtime_application_save_probe import exercise as exercise_application_save
                    exercise_application_save(connect, root, toolchain / "c400c", check)
            structured = first.call("STRSQL", "SELECT E'a\\tb\\nc' AS value, NULL::text AS absent", structured=True)
            check("structured results preserve separators and null", structured["tables"][0]["rows"], [["a\tb\nc", None]])
            prompted = first.call("STRSQL", "STMT('SELECT ''Á  b'' AS txt')", structured=True)
            check("STRSQL prompt preserves literal spaces and UTF-8",
                  prompted["tables"][0]["rows"], [["Á  b"]])
            invalid = first.call("STRSQL", "STMT(SELECT 1)", "STMT(SELECT 2)", succeeds=False)
            check("STRSQL rejects a second prompted statement before SQL dispatch",
                  invalid["code"] == "CPF0006" and not invalid.get("tables"))
            if args.clients:
                repository = Path(__file__).resolve().parents[2]
                fixture = Path(__file__).parent / "fixtures"
                client_env = {**env, "L400_RUNTIME_SOCKET": str(runtime_socket), "L400_LIB_PATH": str(toolchain)}
                cl_program = directory / "cl-client"
                run(str(toolchain / "clc"), "--input", str(fixture / "runtime_client.clp"), "--output", str(cl_program), env=client_env)
                value = "O'Brien LIB(QSYS) á"
                result = run(str(cl_program), value, env=client_env)
                check("compiled CL handles CPF and shares SQL/record transaction", "Expected transaction error handled" in result.stdout and value in first.sql("SELECT data FROM qgpl.clresult"))
                c_program = directory / "c-client"
                run("cc", "-I", str(repository / "libl400/include"), str(fixture / "runtime_client.c"),
                    str(toolchain / "libl400.a"), "-ldl", "-lpthread", "-lm", "-o", str(c_program))
                run(str(c_program), env=client_env)
                check("C API keeps one job and quotes keyword values", "C data with ' quotes and ) delimiters" in first.sql("SELECT data FROM qgpl.clresult"))
                libraries = run(str(binaries / "examples/runtime_client_probe"), str(runtime_socket),
                                "--library-commands", env=client_env)
                check("TUI reviewed library deletion and record F4 dispatch at both widths",
                      "PASS TUI reviewed library deletion and prompt dispatch" in libraries.stdout)
                active_jobs = run(str(binaries / "examples/runtime_client_probe"), str(runtime_socket),
                                  "--interactive-jobs", env=client_env)
                check("interactive details and bounded job history work at both widths",
                      all(f"PASS {size} live jobs" in active_jobs.stdout for size in ("80x24", "132x27")))
                menus = run(str(binaries / "examples/runtime_client_probe"), str(runtime_socket), "--menus", env=client_env)
                check("TUI verifies the profile menu, prompts before calls and refuses replacements at both widths",
                      "PASS TUI menus" in menus.stdout)
                check("operator replies require confirmation and stay separate from acknowledgment at both widths",
                      "PASS TUI operator inquiries" in menus.stdout)
                check("save inventory and verify and restore prompts retain only the local name at both widths",
                      "PASS TUI save inventory" in menus.stdout)
                probe = run(str(binaries / "examples/runtime_client_probe"), str(runtime_socket), env=client_env)
                check("TUI screens use one real job and transaction", "PASS TUI" in probe.stdout)
                check("TUI authority batches confirm, cancel and reject replaced PostgreSQL objects", "PASS TUI authority batches" in probe.stdout)
                check("PDM and SEU create, save and compile DDS with conflict detection", "PASS TUI PDM and SEU" in probe.stdout)
                check("PDM member lifecycle rejects stale selections and supports cancellation", "PASS TUI PDM copy, change, remove" in probe.stdout)
                bad_source = directory / "unhandled.clp"
                bad_source.write_text("PGM\nUNIMPLEMENTED\nSNDPGMMSG MSG('must not run')\nENDPGM\n")
                bad_program = directory / "unhandled"
                run(str(toolchain / "clc"), "--input", str(bad_source), "--output", str(bad_program), env=client_env)
                result = subprocess.run([str(bad_program)], env=client_env, capture_output=True, text=True, timeout=10)
                check("unhandled CPF stops compiled CL with failure", result.returncode != 0 and "must not run" not in result.stdout)

            if args.cobol:
                from runtime_cobol_probe import exercise as exercise_cobol, verify_retention
                client_env = {**env, "L400_RUNTIME_SOCKET": str(runtime_socket), "L400_LIB_PATH": str(toolchain)}
                cobol_identity = exercise_cobol(first, directory, toolchain, client_env, run, check, admin, wait_until)
                verify_retention(cobol_identity, admin, check, check_qtemp_isolation, "COBOL exit")

            if args.records:
                from runtime_record_probe import exercise as exercise_records
                exercise_records(first, second, connect, admin, check)
                from runtime_override_probe import exercise as exercise_overrides
                exercise_overrides(first, second, connect, check)
            if args.dds:
                from runtime_dds_probe import exercise as exercise_dds
                exercise_dds(first, directory, runtime_socket, binaries, env, run, admin, check)
            if args.batch:
                from runtime_batch_database_probe import exercise as exercise_batch
                def capture_batch(number):
                    output = run(str(binaries / "examples/runtime_client_probe"), str(runtime_socket),
                                 "--batch-active", str(number), env=env)
                    return json.loads(output.stdout)
                def capture_completed(number):
                    output=run(str(binaries/"examples/runtime_client_probe"),str(runtime_socket),"--batch-inactive",str(number),env=env)
                    return json.loads(output.stdout)
                evidence["batch"] = exercise_batch(first, check, capture_batch, capture_completed,
                                                   host_seconds=45 if args.long_batch else 30)
                from runtime_batch_database_probe import exercise_lifecycle
                evidence["batch_lifecycle"] = []
                def capture_job_log(number):
                    output = run(str(binaries / 'examples/runtime_client_probe'), str(runtime_socket),
                                 '--batch-log', str(number), env=env)
                    return json.loads(output.stdout)
                exercise_lifecycle(first, check, connect, admin, evidence["batch_lifecycle"], capture_log=capture_job_log)
                if args.long_batch:
                    from runtime_batch_database_probe import exercise_long
                    evidence["long_batch"] = []
                    exercise_long(first,check,connect,admin,evidence["long_batch"])
            if args.call:
                from runtime_call_probe import exercise as exercise_call
                exercise_call(first, second, check)

            if args.order_close:
                repository = Path(__file__).resolve().parents[2]
                application_env = dict(env, L400_RUNTIME_SOCKET=str(runtime_socket))
                application_env.pop("L400_RUNTIME_FD", None)
                application = {"phases": [], "scope": "Current-UID native order close on the existing disposable PostgreSQL fixture; not installed/full acceptance"}
                evidence["order_close"] = application
                install = run(str(binaries / "l400-order-close-demo"), "--source-dir", str(repository / "examples/order_close"), "--install", "--database", env=application_env)
                application["install"] = json.loads(install.stdout)
                check("order-close sources compile and activate against configured fixture PostgreSQL", application["install"]["status"] == "INSTALLED" and application["install"]["database"])
                if args.order_close_concurrency:
                    sid, qid = prepare_workers(runtime_socket, first, "ORDTESTSBS", "ORDTESTQ")
                    application["private_batch_objects"] = {"subsystem": "ORDTESTSBS", "subsystem_id": sid, "jobq": "ORDTESTQ", "jobq_id": qid, "max_active": 2, "bootstrap_limits_changed": False}
                initial_application_evidence = args.evidence.with_name(args.evidence.stem + "-order-close-initial.json")
                def order_close_phase(label, previous=None):
                    target = args.evidence.with_name(args.evidence.stem + "-order-close-" + label + ".json")
                    argv = ["python3", str(repository / "scripts/test/test_order_close_database.py"), "--runtime-socket", str(runtime_socket), "--evidence", str(target)]
                    if previous is not None:
                        argv += ["--verify-restart", str(previous)]
                    elif args.order_close_concurrency:
                        argv += ["--concurrency", "--concurrency-jobq", "ORDTESTQ"]
                    with target.with_suffix(".log").open("x") as log:
                        result = subprocess.run(argv, env=application_env, text=True, stdout=log, stderr=subprocess.STDOUT, timeout=120)
                    application["phases"].append({"phase": label, "exit": result.returncode, "evidence": str(target)})
                    if result.returncode:
                        raise AssertionError(f"order-close {label} failed; inspect {target}, no automatic retry")
                    report = json.loads(target.read_text())
                    check("order-close " + label + " real application evidence", report["result"] == "PASS")
                order_close_phase("initial")

            if args.order_entry:
                entry_repository = Path(__file__).resolve().parents[2]
                entry_env = dict(env, L400_RUNTIME_SOCKET=str(runtime_socket))
                entry_env.pop("L400_RUNTIME_FD", None)
                entry = {"phases": [], "scope": "D11G/H/I current-UID ORDAPP from sources; isolated configured PG/C/CL, no installed/full or concurrency acceptance"}
                evidence["order_entry"] = entry
                # No application unit is carried by the generic observers here.
                # A long external scenario can exceed the unchanged300s idle
                # socket timeout. Close idle observers deliberately, not by
                # raising that limit or treating reconnection as a restart.
                from order_close_observations import runtime_peer
                entry_peer = runtime_peer(first.socket)
                for observer in (first, second):
                    observer.call("STRCMTCTL")
                    observer.call("ROLLBACK")
                    observer.close()
                entry["observer_refresh"] = []
                def refresh_entry_observers(label):
                    one, two = connect(), connect()
                    peers = [runtime_peer(one.socket), runtime_peer(two.socket)]
                    if any(peer != entry_peer for peer in peers):
                        raise AssertionError("Observer refresh changed runtime process/identity; not a valid same-process reconnect")
                    entry["observer_refresh"].append({"after": label, "before": entry_peer, "after_peers": peers, "restart_claimed": False})
                    return one, two
                installed = run(str(binaries / "l400-order-entry-demo"), "--source-dir", str(entry_repository / "examples/order_entry"), "--install", env=entry_env)
                entry["install"] = json.loads(installed.stdout)
                check("order-entry consolidated sources compile and activate", entry["install"]["status"] == "INSTALLED" and len(entry["install"]["sources"]) == 7)
                initial_entry_evidence = args.evidence.with_name(args.evidence.stem + "-order-entry-initial.json")
                last_entry_evidence = None
                def order_entry_phase(label, previous=None):
                    nonlocal last_entry_evidence
                    target = args.evidence.with_name(args.evidence.stem + "-order-entry-" + label + ".json")
                    argv = ["python3", str(entry_repository / "scripts/test/test_order_entry_database.py"), "--runtime-socket", str(runtime_socket), "--evidence", str(target)]
                    if previous is not None:
                        argv += ["--verify-restart", str(previous)]
                    with target.with_suffix(".log").open("x") as log:
                        # Whole sequential scenario includes many independent native calls/snapshots.
                        # This harness bound does not alter any job/SQL/lock limit.
                        result = subprocess.run(argv, env=entry_env, stdout=log, stderr=subprocess.STDOUT, timeout=600)
                    entry["phases"].append({"phase": label, "exit": result.returncode, "evidence": str(target)})
                    if result.returncode:
                        raise AssertionError(f"order-entry {label} failed; inspect {target}, no automatic retry")
                    report = json.loads(target.read_text())
                    check("order-entry " + label + " real lifecycle evidence", report["result"] == "PASS" and report["contract"] == "order-entry-lifecycle-v3")
                    last_entry_evidence = target
                order_entry_phase("initial")
                first, second = refresh_entry_observers("initial-lifecycle")
                if matrix:
                    # Hash only public build artifacts; never database config,
                    # session environment or credentials. Same files on reopen.
                    import hashlib
                    names = [binaries / n for n in ("l400-runtime", "l400-bootstrap", "l400cmd", "l400-order-entry-demo")]
                    names += [toolchain / n for n in ("c400c", "clc", "libl400.a")]
                    artifact_hashes = {}
                    for path in names:
                        digest = hashlib.sha256()
                        with path.open("rb") as source:
                            for chunk in iter(lambda: source.read(1024 * 1024), b""):
                                digest.update(chunk)
                        artifact_hashes[str(path)] = digest.hexdigest()
                    entry_fault_manifest = args.evidence.with_name(args.evidence.stem + "-order-entry-candidate.json")
                    with entry_fault_manifest.open("x") as manifest:
                        json.dump({"commit": args.order_entry_candidate, "files": artifact_hashes}, manifest, indent=2)
                    sid, qid = prepare_workers(runtime_socket, first, "OAPROBES", "OAPROBEQ")
                    entry[matrix] = {"phases": [], "candidate_manifest": str(entry_fault_manifest),
                                       "private_batch_objects": {"sbs": sid, "jobq": qid, "max_active": 2},
                                       "scope": "New logical batch objects in this disposable root; host services and execution limits unchanged"}
                    from order_entry_fault_support import CONTRACT, RACE_CONTRACT
                    expected_contract = RACE_CONTRACT if args.order_entry_races else CONTRACT
                    last_matrix_evidence = None
                    def order_entry_matrix_phase(label, previous=None):
                        nonlocal last_matrix_evidence
                        target = args.evidence.with_name(f"{args.evidence.stem}-order-entry-{matrix}-{label}.json")
                        argv = ["python3", str(entry_repository / "scripts/test/test_order_entry_faults.py"),
                                "--runtime-socket", str(runtime_socket), "--evidence", str(target),
                                "--candidate", args.order_entry_candidate, "--candidate-manifest", str(entry_fault_manifest),
                                "--jobq", "OAPROBEQ", "--races-only" if args.order_entry_races else "--include-cuts"]
                        if previous is not None:
                            argv += ["--verify-restart", str(previous)]
                        with target.with_suffix(".log").open("x") as log:
                            # Aggregate matrix; individual execution/SQL/lock limits stay intact.
                            result = subprocess.run(argv, env=entry_env, stdout=log, stderr=subprocess.STDOUT, timeout=900)
                        entry[matrix]["phases"].append({"phase": label, "exit": result.returncode, "evidence": str(target)})
                        if result.returncode:
                            raise AssertionError(f"order-entry {matrix} {label} failed; inspect {target}, no retry")
                        report = json.loads(target.read_text())
                        check(f"order-entry {matrix} {label} candidate evidence",
                              report["result"] == "PASS" and report["contract"] == expected_contract)
                        last_matrix_evidence = target
                    for observer in (first, second):
                        observer.call("STRCMTCTL")
                        observer.call("ROLLBACK")
                        observer.close()
                    order_entry_matrix_phase("initial")
                    first, second = refresh_entry_observers("initial-race-matrix" if args.order_entry_races else "initial-fault-matrix")

            first.call("CRTPF", "FILE(QGPL/ACCOUNTS)", "FIELDS(ID:CHAR:12,TEAM:CHAR:8,BAL:DEC:31:2)", "KEY(ID)", "UNIQUE(*YES)")
            first.call("CRTPF", "FILE(QGPL/ENTRIES)")
            first.write("QGPL/ACCOUNTS", {"ID": "A", "TEAM": "SHARED", "BAL": "99999999999999999999999999999.99"})
            first.write("QGPL/ACCOUNTS", {"ID": "B", "TEAM": "SHARED", "BAL": "0.01"})
            check("record-to-SQL exact decimal", "100000000000000000000000000000.00" in first.sql("SELECT sum(bal) FROM qgpl.accounts"))
            first.sql("UPDATE qgpl.accounts SET bal=10.10 WHERE id='A'")
            check("SQL-to-record visibility", "10.10" in first.call("DSPPFM", "FILE(QGPL/ACCOUNTS)")["message"])
            first.call("CHGCURLIB", "LIB(QSYS)")
            check("record lookup uses the job library list", "10.10" in first.call("DSPPFM", "FILE(ACCOUNTS)")["message"])
            first.call("CHGLIBL", "LIBL(QSYS)")
            missing = first.call("DSPPFM", "FILE(ACCOUNTS)", succeeds=False)
            check("absent library-list target is refused before record dispatch",
                  "42P01 (Session/NotSent)" in missing["message"])
            first.call("CHGLIBL", "LIBL(QTEMP QGPL QSYS)")
            first.call("CHGCURLIB", "LIB(QGPL)")
            first.call("CRTLF", "FILE(QGPL/BYTEAM)", "SRCFILE(QGPL/ACCOUNTS)", "KEY(TEAM)")
            check("logical-file duplicate keys", first.call("DSPPFM", "FILE(QGPL/BYTEAM)")["message"].count("SHARED"), 2)
            first.call("ADDPFM", "FILE(QGPL/ACCOUNTS)", "MBR(SECOND)")
            first.write("QGPL/ACCOUNTS", {"ID": "A", "TEAM": "OTHER", "BAL": "33.33"}, "MBR(SECOND)")
            check("member isolation", "33.33" not in first.sql("SELECT bal FROM qgpl.accounts"))
            if args.journal:
                from runtime_journal_probe import exercise as exercise_journal
                journal_rows = exercise_journal(connect(), connect, admin, check, disconnect_retaining_role)
                if args.call:
                    from runtime_journal_probe import exercise_programs
                    exercise_programs(connect(), check)
            if args.journal_receivers:
                from runtime_journal_receiver_probe import exercise as exercise_receivers
                from runtime_journal_recovery_probe import exercise as exercise_recovery
                receiver_state = exercise_receivers(connect(), connect, admin, check)
                exercise_recovery(connect, admin, check)
                if args.clients:
                    review = run(str(binaries / "examples/runtime_client_probe"), str(runtime_socket),
                                 "--journal-review", env=client_env)
                    check("TUI lists and selects an entire transaction in 80 and 132 columns",
                          "PASS terminal receiver selection and UTC projection" in review.stdout)
                if args.call:
                    from runtime_journal_receiver_probe import exercise_programs as exercise_receiver_programs
                    exercise_receiver_programs(connect(), receiver_state, check)

            first.call("STRCMTCTL")
            first.call("CLRPFM", "FILE(QGPL/ACCOUNTS)", "MBR(SECOND)")
            check("clear member affects only selected member", "33.33" not in first.call("DSPPFM", "FILE(QGPL/ACCOUNTS)", "MBR(SECOND)")["message"] and "10.10" in first.sql("SELECT bal FROM qgpl.accounts"))
            first.call("ROLLBACK")
            check("clear member participates in rollback", "33.33" in first.call("DSPPFM", "FILE(QGPL/ACCOUNTS)", "MBR(SECOND)")["message"])
            idle = first.call("DSPPFM", "FILE(ACCOUNTS)", "LIB(QGPL)", "LOCK(*UPDATE)", succeeds=False)
            check("read for update before commitment control keeps the same job usable",
                  "25P01 (Session/NotSent)" in idle["message"]
                  and "10.10" in first.call("DSPPFM", "FILE(ACCOUNTS)", "LIB(QGPL)")["message"])
            first.call("STRCMTCTL")
            first.call("DSPPFM", "FILE(QGPL/ACCOUNTS)", "LOCK(*UPDATE)")
            check("read-for-update blocks another writer", "55P03" in second.write("QGPL/ACCOUNTS", {"BAL": "1.00"}, "RRN(1)", succeeds=False)["message"])
            first.call("ROLLBACK")
            missing = first.call("DSPPFM", "FILE(QGPL/ACCOUNTS)", "MBR(MISSING)", succeeds=False)
            check("missing member does not dispatch a read", "42704 (Session/NotSent)" in missing["message"])
            invalid = first.write("QGPL/ACCOUNTS", {"TEAM": "LONGER THAN EIGHT"}, "RRN(1)", succeeds=False)
            check("oversize text does not dispatch a write", "22023 (Session/NotSent)" in invalid["message"])
            first.write("QGPL/ACCOUNTS", {"BAL": "NaN"}, "RRN(1)", succeeds=False)
            first.sql("UPDATE qgpl.accounts SET bal='NaN'", succeeds=False)
            first.write("QGPL/ACCOUNTS", {"ID": "A", "TEAM": "SHARED", "BAL": "1.00"}, succeeds=False)
            check("invalid values do not truncate", "SHARED" in first.call("DSPPFM", "FILE(QGPL/ACCOUNTS)")["message"])

            first.call("CRTPF", "FILE(QGPL/DUPLICATES)", "KEY(KEY)")
            first.write("QGPL/DUPLICATES", {"KEY": "A", "DATA": "one"})
            first.write("QGPL/DUPLICATES", {"KEY": "A", "DATA": "two"})
            check("keyed PF permits duplicates unless UNIQUE requested", "2 row(s)" in first.sql("SELECT * FROM qgpl.duplicates"))
            journal = admin("SELECT count(*) FROM l400_catalog.journal")
            first.call("STRCMTCTL")
            first.write("QGPL/ACCOUNTS", {"BAL": "88.88"}, "RRN(1)")
            first.sql("INSERT INTO qgpl.entries(key,data) VALUES('PENDING','rollback')")
            check("other job cannot see pending update", "88.88" not in second.sql("SELECT bal FROM qgpl.accounts"))
            first.call("ROLLBACK")
            check("native and SQL multi-file rollback", "PENDING" not in first.sql("SELECT * FROM qgpl.entries") and "88.88" not in first.sql("SELECT bal FROM qgpl.accounts"))
            check("journal rolls back with both files", admin("SELECT count(*) FROM l400_catalog.journal"), journal)
            first.call("STRCMTCTL")
            first.write("QGPL/ACCOUNTS", {"BAL": "77.77"}, "RRN(1)")
            first.sql("INSERT INTO qgpl.entries(key,data) VALUES('COMMITTED','persist')")
            error = second.write("QGPL/ACCOUNTS", {"BAL": "66.66"}, "RRN(1)", succeeds=False)
            check("concurrent native update respects lock", "55P03" in error["message"])
            first.call("COMMIT")
            check("commit visible to another job", "77.77" in second.sql("SELECT bal FROM qgpl.accounts"))
            first.call("STRCMTCTL")
            first.sql("SELECT 1/0", succeeds=False)
            first.call("COMMIT", succeeds=False)
            first.sql("ROLLBACK")
            check("SQL rollback recovers aborted transaction", "42" in first.sql("SELECT 42"))

            first.call("CRTPF", "FILE(QTEMP/PRIVATE)")
            first.write("QTEMP/PRIVATE", {"KEY": "A", "DATA": "private"})
            private_schema = "l400_temp_" + first.info["job_id"]
            second.call("DSPPFM", "FILE(QTEMP/PRIVATE)", succeeds=False)
            second.sql(f"SELECT * FROM {private_schema}.private", succeeds=False)
            check("QTEMP isolated even between jobs of the same UID", True)
            for statement in ("SET ROLE postgres", "UPDATE l400_catalog.members SET next_rrn=1",
                              "COPY (SELECT 1) TO PROGRAM 'true'", "CREATE TABLE qgpl.unmanaged(id int)",
                              "TRUNCATE qgpl.accounts"):
                first.sql(statement, succeeds=False)
            check("SQL role cannot bypass administration", True)
            index_query, index_identity = check_retained_lf()
            first.sql("INSERT INTO qgpl.duplicates(key,data) SELECT 'B',i::text FROM generate_series(1,1001) i")
            native_limit = connect()
            error = native_limit.call("DSPPFM", "FILE(QGPL/DUPLICATES)", succeeds=False)
            check("record result count bounded", "result limit" in error["message"] and "Transport/Unknown" in error["message"])
            native_limit.sql("SELECT 1", succeeds=False)
            native_limit.close()
            limited = connect()
            error = limited.sql("SELECT generate_series(1,1001)", succeeds=False)
            check("streamed result count bounded", "result limit" in error and "Transport/Unknown" in error)
            limited.sql("SELECT 1", succeeds=False)
            limited.close()
            large = connect()
            error = large.sql("SELECT repeat('x',600000)", succeeds=False)
            check("SQL result bytes bounded", "result limit" in error and "Transport/Unknown" in error)
            large.sql("SELECT 1", succeeds=False)
            large.close()
            timed = connect()
            started = time.monotonic()
            error = timed.sql("SET statement_timeout=0; SELECT pg_sleep(60)", succeeds=False)
            check("runtime deadline survives SQL timeout override", "timed out" in error and "Transport/Unknown" in error
                  and time.monotonic() - started < 38)
            timed.sql("SELECT 1", succeeds=False)
            timed.close()

            first.call("STRCMTCTL")
            first.write("QGPL/ACCOUNTS", {"BAL": "55.55"}, "RRN(1)")
            check_disconnected_transaction(second)
            # Prove cancellation while PostgreSQL is actually executing both
            # requests, including a transaction whose timeout was disabled.
            cancelling = [connect(), connect()]
            # Prepare every catalog object before launching requests that hold
            # the shared catalog operation lock until PostgreSQL completes.
            for index, session in enumerate(cancelling):
                session.call("CRTPF", f"FILE(QGPL/CANCEL{index})")
            if args.long_batch:
                from runtime_batch_database_probe import start_shutdown_batch
                evidence["shutdown_batch_number"] = start_shutdown_batch(check,connect)
            for index, session in enumerate(cancelling):
                # Separate transactional RRN allocators let both jobs reach
                # pg_sleep concurrently without contending on the same member.
                session.call("STRCMTCTL")
                session.sql(f"INSERT INTO qgpl.cancel{index}(key,data) VALUES('CANCEL_{index}','discard')")
                request = json.dumps({"version": 1, "command": "STRSQL", "arguments": ["SET statement_timeout=0; SELECT pg_sleep(60)"]}).encode()
                session.socket.sendall(struct.pack("!I", len(request)) + request)
            ids = " OR ".join("usename LIKE '%" + session.info["job_id"] + "'" for session in cancelling)
            wait_until(lambda: admin("SELECT count(*) FROM pg_stat_activity WHERE (" + ids + ") AND wait_event='PgSleep'") == "2", "active cancellation probes")
            started = time.monotonic()
            child.terminate()
            child.wait(timeout=8)
            check("shutdown cancels concurrent SQL with disabled timeouts", child.returncode == 0 and time.monotonic() - started < 8)
            wait_until(lambda: admin("SELECT count(*) FROM pg_stat_activity WHERE " + ids) == "0", "cancelled backends close")
            check("cancelled database connections are closed", True)
            for session in sessions:
                session.close()
            runtime_log.write_text("")
            start()
            crash_job = connect()
            if args.cobol:
                verify_retention(cobol_identity, admin, check, check_qtemp_isolation, "COBOL runtime restart")
            if args.order_close:
                order_close_phase("orderly-reopen", initial_application_evidence)
            if args.order_entry:
                if matrix:
                    order_entry_matrix_phase("orderly-reopen", last_matrix_evidence)
                else:
                    order_entry_phase("orderly-reopen", last_entry_evidence)
            if args.journal_receivers:
                from runtime_journal_receiver_probe import verify_reopened as verify_receivers_reopened
                verify_receivers_reopened(crash_job, receiver_state, admin, check)
            if args.journal:
                from runtime_journal_probe import verify_reopened
                verify_reopened(crash_job, journal_rows, check)
            if args.batch:
                from runtime_batch_database_probe import verify_lifecycle_recovery
                verify_lifecycle_recovery(crash_job, check, evidence["batch_lifecycle"], capture_log=capture_job_log)
                if args.long_batch:
                    from runtime_batch_database_probe import verify_long_recovery
                    evidence["recovered_shutdown_batch"] = verify_long_recovery(crash_job,check,evidence["long_batch"],evidence["shutdown_batch_number"])
            if args.dds:
                check("DDS field metadata and data survive runtime restart",
                      crash_job.call("DSPFFD", "FILE(QGPL/DDSDATA)", structured=True)["tables"][0]["rows"][1][8]=="Amount á" and
                      "9007199254740992.03" in crash_job.sql("SELECT amount FROM qgpl.ddsdata"))
            if args.dds:
                check("temporal fields and constraints survive restart",
                      crash_job.call("DSPPFM", "FILE(QGPL/TEMPORAL)", structured=True)["tables"][0]["rows"][0][1:]==["2024-02-29","23:59:59","2024-02-29 23:59:59.000001"])
                crash_job.call("CHKOBJINT", "OBJ(QGPL/TEMPORAL)")
                check("descending access path and metadata survive restart",
                      [r[0] for r in crash_job.call("DSPPFM", "FILE(QGPL/DESCDATA)", structured=True)["tables"][0]["rows"]]==["5","1","2","3","7","4","6"] and
                      crash_job.call("DSPFFD", "FILE(QGPL/DESCDATA)", structured=True)["tables"][0]["rows"][1][-1]=="DESC")
                crash_job.call("CHKOBJINT", "OBJ(QGPL/DESCDATA)")
            if args.dds:
                source=crash_job.call("L400SRC", "OP(READ)", "FILE(QGPL/QDDSSRC)", "MBR(BALANCE)", structured=True)
                check("source members and their compiled LF survive runtime restart",
                      "ALWNULL" in source["tables"][0]["rows"][0][0] and "42.75" in crash_job.sql("SELECT amount FROM qgpl.srclf"))
            check("shutdown cancellation rolls back pending inserts",
                  all("0 row(s)" in crash_job.sql(f"SELECT * FROM qgpl.cancel{index}") for index in range(2)))
            if args.catalog:
                table=crash_job.call("DSPOBJD","OBJ(QGPL/CATALOG)",structured=True)["tables"][0]
                check("file description and dependency metadata survive restart",
                      crash_job.call("DSPFD", "FILE(QGPL/FDRENAMED)", "TYPE(*MBR)", structured=True)["tables"][0]["rows"][1][2:]==["2","3"] and
                      crash_job.call("DSPDBR", "FILE(QGPL/FDRENAMED)", structured=True)["tables"][0]["rows"]==[["QGPL","FDRENAMED","","QGPL","FDNEWLF","","*DATA"]])
                check("catalog description survives runtime restart",dict(zip(table["columns"],table["rows"][0]))["TEXT"],"Catalog restart evidence")
                check("copied data and LF remain usable after restart", "3 row(s)" in crash_job.sql("SELECT * FROM qgpl.copyfull") and "2.00" in crash_job.sql("SELECT * FROM qgpl.copylf2"))
            if authority_peers:
                crash_job.call("CHKOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*USE)")
                crash_job.call("CHKOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*CHANGE)", succeeds=False)
                check("catalog authorities survive runtime restart", admin("SELECT version FROM l400_catalog.version"), "8")
                exercise(crash_job, runtime_socket, binaries, admin, check, restarted=True, blocked=blocked)
            check("orderly shutdown rolls back an active job", "77.77" in crash_job.sql("SELECT bal FROM qgpl.accounts"))
            recovered = restart_with_retained_qtemp(crash_job, index_query, index_identity)
            if args.order_close:
                order_close_phase("runtime-crash-reopen", initial_application_evidence)
            if args.order_entry:
                if matrix:
                    order_entry_matrix_phase("runtime-crash-reopen", last_matrix_evidence)
                else:
                    order_entry_phase("runtime-crash-reopen", last_entry_evidence)
            check("runtime crash preserves commit and rolls back active job", "77.77" in recovered.sql("SELECT bal FROM qgpl.accounts") and "55.55" not in recovered.sql("SELECT bal FROM qgpl.accounts"))
            check("committed second file survives", "COMMITTED" in recovered.sql("SELECT * FROM qgpl.entries"))
            recovered.call("STRCMTCTL")
            recovered.write("QGPL/ACCOUNTS", {"BAL": "44.44"}, "RRN(1)")
            if args.pg_tmpfs_mb:
                crashed_postmaster = run("docker", "exec", container, "cat", "/tmp/l400-pg-child").stdout.strip()
                if not crashed_postmaster.isdecimal() or int(crashed_postmaster) <= 1:
                    raise RuntimeError("Invalid synthetic postmaster identity; do not signal")
                run("docker", "exec", container, "sh", "-c", f'test "$(cat /proc/{crashed_postmaster}/comm)" = postgres && kill -KILL {crashed_postmaster}')
            else:
                run("docker", "kill", "--signal", "KILL", container)
            child.kill()
            child.wait(timeout=10)
            recovered.close()
            if not args.pg_tmpfs_mb:
                start_postgres(container, password)
            wait_until(ready, "database crash recovery")
            if args.pg_tmpfs_mb:
                evidence["pg_storage"]["postmaster_before_crash"] = crashed_postmaster
                evidence["pg_storage"]["postmaster_after_crash"] = run("docker", "exec", container, "cat", "/tmp/l400-pg-child").stdout.strip()
                check("tmpfs fixture recovers a new real postmaster without stopping its container", evidence["pg_storage"]["postmaster_after_crash"] != crashed_postmaster)
            runtime_log.write_text("")
            start()
            durable = connect()
            if args.cobol:
                verify_retention(cobol_identity, admin, check, check_qtemp_isolation, "COBOL database restart")
            if args.order_close:
                order_close_phase("database-crash-reopen", initial_application_evidence)
            if args.order_entry:
                if matrix:
                    order_entry_matrix_phase("database-crash-reopen", last_matrix_evidence)
                else:
                    order_entry_phase("database-crash-reopen", last_entry_evidence)
            if args.journal_receivers:
                verify_receivers_reopened(durable, receiver_state, admin, check, crash=True)
            if args.journal:
                from runtime_journal_probe import inspect
                check("journal metadata survives actual disposable PostgreSQL crash recovery",
                      inspect(durable)[0]["rows"], journal_rows)
            check("database crash recovers the committed record", "77.77" in durable.sql("SELECT bal FROM qgpl.accounts"))
            check("database crash recovers the committed SQL write", "COMMITTED" in durable.sql("SELECT * FROM qgpl.entries"))
            check("uncommitted record absent from recovered journal", admin("SELECT count(*) FROM l400_catalog.journal WHERE after_image->>'bal'='44.44'"), "0")
            if args.authorities:
                child.terminate()
                child.wait(timeout=40)
                for session in sessions:
                    session.close()
                admin("UPDATE l400_catalog.version SET version=999")
                failed = subprocess.run([str(binaries / "l400-runtime"), "--root", str(root),
                                         "--socket", str(runtime_socket), "--database-config-stdin"],
                                        input=config, capture_output=True, text=True, timeout=15)
                check("unknown catalog version rejected without migration", failed.returncode != 0 and "Unsupported catalog version" in failed.stderr and admin("SELECT version FROM l400_catalog.version") == "999")
                admin("UPDATE l400_catalog.version SET version=8")
                runtime_log.write_text("")
                start()
                restored = connect()
                check("authority catalog reopens after rejected version", "preserved" in restored.sql("SELECT * FROM qgpl.migrated"))
            evidence["result"] = "partial" if evidence["blocked_checks"] else "passed"
        except Exception as error:
            evidence.update(result="failed", error_type=type(error).__name__)
            raise
        finally:
            for session in sessions:
                session.close()
            if child is not None and child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=40)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait(timeout=5)
            if created:
                if evidence.get("result") != "passed":
                    logs = run("docker", "logs", container)
                    print(logs.stdout, logs.stderr)
                # Stop the server while the mount exists; remove only our container/volume.
                run("docker", "rm", "-f", "-v", container)
            if runtime_log.exists() and evidence.get("result") != "passed":
                print(runtime_log.read_text())
            if args.evidence:
                write_report(args.evidence, evidence)
    print(json.dumps(evidence, indent=2))
    if evidence.get("result") == "partial":
        raise SystemExit(2)  # Never report a full gate PASS with an unavailable UID.


if __name__ == "__main__":
    main()
