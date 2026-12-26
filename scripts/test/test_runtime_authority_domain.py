#!/usr/bin/env python3
"""Qualify PostgreSQL authorities with three real UIDs in one disposable domain.

The host-to-container matrix remains separate: an unmapped UID is still blocked
there. This fixture never substitutes a peer identity or changes host mappings.
"""
import argparse
import json
from pathlib import Path
import select
import subprocess
import tempfile
import uuid

from runtime_authority_probe import IMAGE as RUNTIME_IMAGE, UnavailablePeerIdentity, exercise_authorities
from runtime_binary_fixture import stage_executables
from runtime_evidence import new_report, write_report
from test_runtime_database import IMAGE, wait_until


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=new_report, required=True)
    parser.add_argument("--journal", action="store_true", help="Exercise cross-UID committed journal observation and persisted authority")
    parser.add_argument("--journal-receivers", action="store_true", help="Sealed receiver capture/retention authority; requires --journal")
    parser.add_argument("--postgres-backup", action="store_true", help="Actual same-domain PostgreSQL component snapshot/restore; requires --journal-receivers")
    args = parser.parse_args()
    if args.journal_receivers and not args.journal:
        parser.error("--journal-receivers requires --journal")
    if args.postgres_backup and not args.journal_receivers:
        parser.error("--postgres-backup requires --journal-receivers")
    binaries = args.bin_dir.resolve()
    evidence = {"scope": "Synthetic PostgreSQL/filesystem authorities; real kernel UIDs in one container; not ISO/full or cross-namespace acceptance",
                "checks": [], "peers": [], "result": "failed"}
    name = "linux400-authority-domain-" + uuid.uuid4().hex
    database_name = name + "-pg"
    password = uuid.uuid4().hex  # Only the disposable, offline database fixture.
    clients, exits = [], []
    created, database_created, daemon, staged_owner, temporary = False, False, None, None, None

    def run(*command, **kwargs):
        result = subprocess.run(command, capture_output=True, text=True, timeout=45, **kwargs)
        if result.returncode:
            raise RuntimeError(result.stdout + result.stderr)
        return result.stdout.strip()

    def check(label, actual, expected=True):
        if actual != expected:
            raise AssertionError(f"{label}: expected {expected!r}, got {actual!r}")
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    class NativeSession:
        def __init__(self, uid, structured=True, socket="/run/probe/runtime.sock"):
            self.uid = uid
            self.child = subprocess.Popen(["docker", "exec", "-i", "--user", f"{uid}:{uid}",
                "-e", "L400_USER=ROOT", "-e", "L400_GROUPS=ROOT", "-e", "USER=root",
                name, "/opt/l400-session", "--socket", socket, "--json",
                *(["--structured"] if structured else [])],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                text=True, bufsize=1)
            clients.append(self)
            handshake = self.receive()
            if handshake["code"] != "CPF0000":
                raise RuntimeError(handshake)
            self.info = handshake["session"]
            evidence["peers"].append({"requested_uid": uid, "observed_uid": self.info["uid"],
                                      "profile": self.info["profile"], "job_id": self.info["job_id"]})
            if self.info["uid"] != uid:
                raise UnavailablePeerIdentity(uid, self.info["uid"])
            expected = {0: "ROOT", 1: "DAEMON", 1001: "PROBEOWNER", 65534: "NOBODY"}[uid]
            if self.info["profile"] != expected:
                raise AssertionError(f"Kernel UID {uid} has unexpected NSS profile {self.info['profile']}")

        def receive(self):
            if not select.select([self.child.stdout], [], [], 40)[0]:
                raise TimeoutError("Same-domain authority client response")
            line = self.child.stdout.readline()
            if not line:
                raise RuntimeError("Authority client ended: " + self.child.stderr.read())
            return json.loads(line)

        def call(self, command, *arguments, succeeds=True, structured=False):
            # The native client forwards the normal CL invocation grammar.
            self.child.stdin.write(" ".join([command, *arguments]) + "\n")
            self.child.stdin.flush()
            response = self.receive()
            if response["code"] != "CPF0000":
                evidence.setdefault("denials", []).append({
                    "uid": self.uid, "job_id": self.info["job_id"],
                    "command": command.split()[0], "code": response["code"],
                    "message": response["message"][:240], "expected_success": succeeds,
                })
            if (response["code"] == "CPF0000") != succeeds:
                raise AssertionError(f"{command} {arguments}: {response}")
            return response

        def sql(self, source):
            return self.call("STRSQL", source)["message"]

        def write(self, file, values):
            literal = json.dumps(values).replace("'", "''")
            return self.call("WRTPFM", f"FILE({file})", f"VALUES('{literal}')")

        def close(self):
            if self.child.poll() is None:
                self.child.stdin.close()
                self.child.stdin = None
                self.child.communicate(timeout=10)

    class AuthorityJobs(NativeSession):
        """One data job and a separate catalog job authenticated as the same user.

        A job retaining SQL and record state cannot publish catalog changes.
        Choose the job before execution. Never replay a rejected request on
        another connection or move live cursors, transactions or QTEMP.
        """
        catalog_commands = {
            "GRTOBJAUT", "RVKOBJAUT", "CHKOBJAUT", "DSPOBJAUT",
            "CRTLIB", "CRTDTAQ", "RCVDTAQ", "SNDDTAQ", "DSPDTAQ",
            "WRKOBJ", "CHKOBJINT", "DSPOBJD", "CHGOBJD", "RNMOBJ", "DLTOBJ", "CPYOBJ",
            "CRTSRCPF", "WRKMBRPDM", "L400SRC", "CPYSRCF", "CHGPFM", "RMVM",
            "L400DSPJRN", "L400JRNRCV",
        }

        def __init__(self, uid, structured=True, *, receiver=False):
            # Journal writes identify the data job. A receiver is created by
            # the catalog job, whose identity the receiver probe verifies.
            self.primary_catalog = receiver
            self.other = None
            super().__init__(uid, structured)
            self.other = NativeSession(uid, structured)
            if (self.other.info["job_id"] == self.info["job_id"]
                    or self.other.info["profile"] != self.info["profile"]):
                raise AssertionError("Expected distinct jobs with the same authenticated profile")
            data, catalog = (self.other, self) if receiver else (self, self.other)
            evidence.setdefault("job_pairs", []).append({
                "uid": uid, "data": data.info["job_id"], "catalog": catalog.info["job_id"],
            })
            self.transaction = False

        def call(self, command, *arguments, succeeds=True, structured=False):
            source = " ".join([command, *arguments]).upper()
            name = source.split()[0]
            catalog = name in self.catalog_commands or (
                name == "ADDPFM" and "FILE(QGPL/SRCAUTH)" in source
            )
            catalog = catalog and not self.transaction and "QTEMP/" not in source
            invoke = super().call if catalog == self.primary_catalog else self.other.call
            response = invoke(command, *arguments, succeeds=succeeds, structured=structured)
            if name == "STRCMTCTL" and succeeds:
                self.transaction = True
            elif name in {"COMMIT", "ROLLBACK"}:
                self.transaction = False
            return response

        def close(self):
            if self.other is not None:
                self.other.close()
            super().close()

    def receiver_jobs(uid):
        return AuthorityJobs(uid, receiver=True)

    class Peer:
        def __init__(self, uid=65534):
            self.session = AuthorityJobs(uid, structured=False)

        def call(self, source, succeeds=True):
            return self.session.call(source, succeeds=succeeds)["message"]

        def close(self):
            self.session.close()

    def admin(sql):
        return run("docker", "exec", "-e", f"PGPASSWORD={password}", database_name,
                   "psql", "-h", "/probe", "-U", "postgres", "-d", "linux400",
                   "-XqAt", "-v", "ON_ERROR_STOP=1", "-c", sql)

    def start():
        nonlocal daemon
        daemon = subprocess.Popen(["docker", "exec", name, "sh", "-c",
            "echo $$ > /run/probe/runtime.pid; exec /opt/l400-runtime --require-command-catalog --root /l400 "
            "--socket /run/probe/runtime.sock --database-config /run/probe/database.conf"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if not select.select([daemon.stdout], [], [], 20)[0] or "runtime ready" not in daemon.stdout.readline():
            raise RuntimeError("Same-domain runtime did not become ready")
        # Only this disposable socket is exposed to the fixture's local UIDs.
        run("docker", "exec", name, "chmod", "666", "/run/probe/runtime.sock")

    def stop():
        nonlocal daemon
        if daemon is None:
            return
        run("docker", "exec", name, "sh", "-c", "kill -TERM $(cat /run/probe/runtime.pid)")
        stdout, stderr = daemon.communicate(timeout=40)
        exits.append({"returncode": daemon.returncode, "stdout": stdout, "stderr": stderr})
        if daemon.returncode:
            raise RuntimeError(stdout + stderr)
        daemon = None

    try:
        # Never implicitly pull a provider image on an integration-test run.
        run("docker", "image", "inspect", IMAGE, RUNTIME_IMAGE, "--format", "{{.Id}}")
        staged_owner, staged = stage_executables([binaries / x for x in
                                                   ["l400-runtime", "l400-session", "l400-bootstrap", *(["l400-pg-backup"] if args.postgres_backup else [])]])
        temporary = tempfile.TemporaryDirectory(prefix="l400-uid-domain-")
        socket_dir = Path(temporary.name) / "pg"
        socket_dir.mkdir(mode=0o777)
        socket_dir.chmod(0o777)  # The enclosing temporary directory stays private.
        run("docker", "create", "--name", database_name, "--network", "none",
            "--label", "linux400.purpose=authority-domain-test",
            "--mount", f"type=bind,source={socket_dir},target=/probe",
            "-e", f"POSTGRES_PASSWORD={password}", "-e", "POSTGRES_DB=linux400",
            "-e", "POSTGRES_INITDB_ARGS=--auth-local=scram-sha-256",
            IMAGE, "postgres", "-c", "unix_socket_directories=/var/run/postgresql,/probe",
            "-c", "listen_addresses=")
        database_created = True
        run("docker", "start", database_name)

        def ready():
            # initdb starts a temporary server before the final PostgreSQL PID1.
            return subprocess.run(["docker", "exec", database_name, "sh", "-c",
                                   'test "$(cat /proc/1/comm)" = postgres && pg_isready -h /probe -U postgres'],
                                  capture_output=True, timeout=10).returncode == 0

        wait_until(ready, "same-domain PostgreSQL startup")
        run("docker", "exec", database_name, "sh", "-c",
            "printf '%s\\n' 'local all all scram-sha-256' > \"$PGDATA/pg_hba.conf\"")
        admin("SELECT pg_reload_conf()")
        check("same-domain database still requires password authentication",
              admin("SELECT count(*) FROM pg_hba_file_rules WHERE auth_method <> 'scram-sha-256'"), "0")
        evidence["postgres_image"] = run("docker", "inspect", "--format", "{{.Image}}", database_name)
        if args.postgres_backup:
            from postgresql_backup_probe import stage_tools
            pgtools = stage_tools(database_name, Path(temporary.name) / "pgtools")
        command = ["docker", "create", "--name", name, "--network", "none",
                   "--label", "linux400.purpose=authority-domain-test",
                   "--tmpfs", "/l400:rw,mode=0700", "--tmpfs", "/run/probe:rw,mode=0755",
                   "--mount", f"type=bind,source={socket_dir},target=/probe,readonly"]
        if args.postgres_backup:
            command += ["--mount", f"type=bind,source={pgtools},target=/opt/pgtools,readonly"]
        for binary, source in staged.items():
            command += ["--mount", f"type=bind,source={source},target=/opt/{binary},readonly"]
        run(*command, RUNTIME_IMAGE, "sleep", "600")
        created = True
        run("docker", "start", name)
        evidence["image"] = run("docker", "inspect", "--format", "{{.Image}}", name)
        evidence["user_namespace"] = run("docker", "exec", name, "readlink", "/proc/self/ns/user")
        evidence["uid_map"] = run("docker", "exec", name, "cat", "/proc/self/uid_map")
        evidence["host_uid_map"] = Path("/proc/self/uid_map").read_text().strip()
        check("fixture uses private PID namespace and no added capabilities",
              run("docker", "inspect", "--format", "{{.HostConfig.PidMode}}|{{.HostConfig.Privileged}}|{{json .HostConfig.CapAdd}}", name),
              "|false|null")
        run("docker", "exec", name, "/opt/l400-bootstrap", "--root", "/l400", "--quiet")
        run("docker", "exec", name, "useradd", "-u", "1001", "-M", "--no-log-init",
            "--shell", "/usr/sbin/nologin", "probeowner")
        config = f"host=/probe user=postgres dbname=linux400 password={password}"
        run("docker", "exec", "-i", name, "sh", "-c", "umask 077; cat > /run/probe/database.conf", input=config)
        start()
        bootstrap_admin = NativeSession(0)
        for library in ["QSYS", "QGPL"]:
            bootstrap_admin.call("GRTOBJAUT", f"OBJ(QSYS/{library})", "OBJTYPE(*LIB)",
                                 "USER(PROBEOWNER)", "AUT(*ALL)")
        exiting, survivor = NativeSession(1001), NativeSession(65534)
        # Keep both sessions open. Command access must be rechecked even
        # when the SQL role, job identity and backend remain unchanged.
        grant = ["OBJ(QSYS/STRSQL)", "OBJTYPE(*CMD)", "USER(NOBODY)"]
        survivor.call("STRSQL", "SELECT 41")
        bootstrap_admin.call("GRTOBJAUT", *grant, "AUT(*EXCLUDE)")
        denied = survivor.call("STRSQL", "SELECT 42", succeeds=False)
        check("a revoked command stops SQL before dispatch on a live job",
              denied["code"] == "CPF2204" and not denied.get("tables")
              and "QSYS/STRSQL" in denied["message"]
              and "42" in exiting.call("STRSQL", "SELECT 42")["message"])
        refused = survivor.call("RUNSQL", "SQL('SELECT 44')", succeeds=False)
        check("revoking STRSQL also blocks SQL through RUNSQL",
              refused["code"] == "CPF2204" and "QSYS/STRSQL" in refused["message"]
              and not refused.get("tables"))
        bootstrap_admin.call("RVKOBJAUT", *grant, "AUT(*ALL)")
        sql_command = ["OBJ(QSYS/RUNSQL)", "OBJTYPE(*CMD)", "USER(NOBODY)"]
        bootstrap_admin.call("GRTOBJAUT", *sql_command, "AUT(*EXCLUDE)")
        refused = survivor.call("RUNSQL", "SQL('SELECT 45')", succeeds=False)
        check("RUNSQL checks its own definition before SQL execution",
              refused["code"] == "CPF2204" and "QSYS/RUNSQL" in refused["message"]
              and "46" in survivor.call("STRSQL", "SELECT 46")["message"])
        bootstrap_admin.call("RVKOBJAUT", *sql_command, "AUT(*ALL)")
        for control_command in ("STRCMTCTL", "COMMIT", "ROLLBACK"):
            survivor.call(control_command, "UNEXPECTED", succeeds=False)
        survivor.call("STRCMTCTL")
        check("commitment control runs SQL in the live authorized job",
              "44" in survivor.call("RUNSQL", "SQL('SELECT 44')")["message"])
        power = ["PWRDWNSYS", "OPTION(*RESTART)", "CONFIRM(*YES)"]
        pending = survivor.call(*power, succeeds=False)
        survivor.call("ROLLBACK")
        idle = survivor.call(*power, succeeds=False)
        check("power review requires both idle SQL and an authorized console on the same job",
              "idle SQL job" in pending["message"] and "authorized QSECOFR console" in idle["message"]
              and not pending.get("tables") and not idle.get("tables"))
        survivor.call("STRCMTCTL")
        survivor.call("COMMIT")
        check("removing a command exclusion restores use on the same job",
              "43" in survivor.call("STRSQL", "SELECT 43")["message"])
        editor_job = NativeSession(65534)
        from runtime_interactive_jobs import revoked
        revoked(bootstrap_admin, survivor, editor_job, exiting, check)
        source_file = "FILE(QTEMP/EDITOR)"
        source_member = "MBR(START)"
        editor_job.call("CRTSRCPF", source_file)
        editor_job.call("ADDPFM", source_file, source_member, "SRCTYPE(CLP)")
        editor = editor_job.call("STRSEU", source_file, source_member)["tables"][0]
        original_revision = editor["rows"][0][editor["columns"].index("REVISION")]
        pdm = editor_job.call("STRPDM", "LIB(QTEMP)")["tables"][0]
        check("PDM lists the current source file and SEU reads its revision",
              pdm["rows"][0][pdm["columns"].index("NAME")] == "EDITOR" and bool(original_revision))
        editor_grant = ["OBJ(QSYS/STRSEU)", "OBJTYPE(*CMD)", "USER(NOBODY)"]
        bootstrap_admin.call("GRTOBJAUT", *editor_grant, "AUT(*EXCLUDE)")
        refused = editor_job.call("STRSEU", source_file, source_member, succeeds=False)
        editor_job.call("L400SRC", source_file, source_member, "OP(WRITE)",
                      f"REVISION({original_revision})", "CONTENT('refused')", succeeds=False)
        bootstrap_admin.call("RVKOBJAUT", *editor_grant, "AUT(*ALL)")
        check("revoking the editor during review blocks reads and saves without changing source",
              refused["code"] == "CPF2204" and not refused.get("tables")
              and editor_job.call("STRSEU", source_member, source_file)["tables"][0] == editor)
        editor_job.call("STRPDM", "LIB(QTEMP)", "BAD(1)", succeeds=False)
        editor_job.call("STRSEU", source_file, source_member, "OP(WRITE)", succeeds=False)
        editor_job.call("PWRDWNSYS", "OPTION(*RESTART)", "CONFIRM(*YES)", succeeds=False)
        editor_job.close()
        exiting.call("CRTLIB", "LIB(HIDDENPF)")
        exiting.call("GRTOBJAUT", "OBJ(QSYS/HIDDENPF)", "OBJTYPE(*LIB)", "USER(NOBODY)", "AUT(*CHANGE)")
        survivor.call("CRTPF", "FILE(HIDDENPF/SECRET)")
        survivor.call("GRTOBJAUT", "OBJ(HIDDENPF/SECRET)", "OBJTYPE(*FILE)", "USER(PROBEOWNER)", "AUT(*EXCLUDE)")
        lib = exiting.call("WRKLIB", "LIB(HIDDENPF)")["tables"][0]
        reviewed = lib["rows"][0][lib["columns"].index("ID")]
        hidden = exiting.call("DSPLIB", "LIB(HIDDENPF)")["tables"][0]["rows"]
        blocked = exiting.call("DLTLIB", "LIB(HIDDENPF)", f"OBJID({reviewed})",
                               "CONFIRM(*YES)", succeeds=False)
        check("an invisible database file prevents library deletion without disclosing the name",
              not hidden and "not empty" in blocked["message"] and "SECRET" not in blocked["message"]
              and survivor.call("DSPLIB", "LIB(HIDDENPF)")["tables"][0]["rows"][0][1] == "SECRET")
        source = ["OBJ(HIDDENPF/SOURCE)", "OBJTYPE(*FILE)"]
        exiting.call("CRTSRCPF", "FILE(HIDDENPF/SOURCE)")
        rights = [*source, "USER(NOBODY)"]
        exiting.call("GRTOBJAUT", *rights, "AUT(*CHANGE)")
        selected = survivor.call("DSPOBJD", *source)["tables"][0]
        file_id = selected["rows"][0][selected["columns"].index("ID")]
        remove = ["DLTOBJ", *source, f"OBJID({file_id})", "CONFIRM(*YES)"]
        refused = survivor.call(*remove, succeeds=False)
        check("library and file change rights do not allow source file deletion",
              "Authority insufficient" in refused["message"] and not refused.get("tables")
              and survivor.call("DSPOBJD", *source)["tables"][0]["rows"] == selected["rows"])
        exiting.call("GRTOBJAUT", *rights, "AUT(*ALL)")
        survivor.call(*remove)
        exiting.call("CRTSRCPF", "FILE(HIDDENPF/SOURCE)")
        exiting.call("GRTOBJAUT", *rights, "AUT(*ALL)")
        stale = survivor.call(*remove, succeeds=False)
        check("a previously authorized delete cannot target a replacement source file",
              "identity changed" in stale["message"] and not stale.get("tables")
              and survivor.call("DSPOBJD", *source)["tables"][0]["rows"][0][selected["columns"].index("ID")] != file_id)
        inventory = bootstrap_admin.call("WRKSAVF")
        check("only the interactive service owner can enumerate private saves",
              inventory["tables"][0]["rows"] == []
              and all(not other.call("WRKSAVF", succeeds=False).get("tables")
                      for other in (exiting, survivor)))
        menu = "MENU(QGPL/MYTOOLS)"
        option = json.dumps([dict(number=1, label="My jobs", command="WRKUSRJOB")])
        exiting.call("CRTMNU", menu, "TEXT('My tools')", f"OPTIONS('{option}')")
        exiting.call("CHGUSRPRF", "USRPRF(*CURRENT)", "UID(1001)", "INLMNU(QGPL/MYTOOLS)", "CONFIRM(*YES)")
        check("initial menu belongs to its selected kernel profile",
              exiting.call("GO", "MENU(*INL)")["tables"][0]["rows"][0][0] == "QGPL/MYTOOLS"
              and survivor.call("GO", "MENU(*INL)")["tables"][0]["rows"][0][0] == "MAIN")
        survivor.call("GO", menu, succeeds=False)
        survivor.call("CHGUSRPRF", "USRPRF(PROBEOWNER)", "UID(1001)", "INLMNU(MAIN)", "CONFIRM(*YES)", succeeds=False)
        target = ["OBJ(QGPL/MYTOOLS)", "OBJTYPE(*MENU)", "USER(NOBODY)"]
        exiting.call("GRTOBJAUT", *target, "AUT(*USE)")
        survivor.call("CHGUSRPRF", "USRPRF(*CURRENT)", "UID(65534)", "INLMNU(QGPL/MYTOOLS)", "CONFIRM(*YES)")
        selected = survivor.call("GO", menu)["tables"][0]["rows"][0][1]
        exiting.call("RVKOBJAUT", *target, "AUT(*ALL)")
        survivor.call("GO", menu, f"OBJID({selected})", succeeds=False)
        survivor.call("GO", "MENU(*INL)", succeeds=False)
        check("revoked initial menu reports unavailable without exposing its contents",
              survivor.call("SESSION")["tables"][0]["rows"], [["*UNAVAILABLE"]])
        for job in (exiting, survivor):
            job.call("CHGUSRPRF", "USRPRF(*CURRENT)", f"UID({job.uid})", "INLMNU(MAIN)", "CONFIRM(*YES)")
        exiting.call("DLTOBJ", "OBJ(QGPL/MYTOOLS)", "OBJTYPE(*MENU)", f"OBJID({selected})", "CONFIRM(*YES)")
        for job in (exiting, survivor):
            job.call("CRTPF", "FILE(QTEMP/PRIVATE)")
            job.write("QTEMP/PRIVATE", {"KEY": "A", "DATA": str(job.uid)})
        exiting.call("SIGNOFF", f"JOB({survivor.info['job_id']})", succeeds=False)
        exiting.call("SIGNOFF")
        check("explicit sign-off retires only the caller across independent kernel UIDs",
              admin("SELECT count(*) FROM l400_catalog.objects "
                    f"WHERE scope='{exiting.info['job_id']}'") == "0"
              and "65534" in survivor.call("DSPPFM", "FILE(QTEMP/PRIVATE)")["message"])
        survivor.call("SIGNOFF")
        exiting.close()
        survivor.close()
        owner = AuthorityJobs(1001)
        first_job = owner.info["job_id"]
        # All branches, including the third UID, are mandatory in this domain.
        exercise_authorities(owner, Peer, admin, check)
        if args.journal:
            from runtime_journal_probe import exercise_authorities as exercise_journal_authorities
            journal_rows = exercise_journal_authorities(owner, AuthorityJobs, check)
        if args.journal_receivers:
            from runtime_journal_receiver_probe import exercise_authorities as exercise_receiver_authorities
            receiver_state = exercise_receiver_authorities(owner, receiver_jobs, admin, check)
        if args.postgres_backup:
            from postgresql_backup_probe import exercise as exercise_postgres_backup
            evidence["postgres_backup"] = exercise_postgres_backup(owner, NativeSession, name, database_name, password, run, admin, check,
                args.evidence.parent / (args.evidence.stem + "-synthetic-package"))
        check("owner and both public peers retain distinct kernel identities",
              {p["observed_uid"] for p in evidence["peers"]}, {0, 1, 1001, 65534})
        for uid in [1, 1001, 65534]:
            result = subprocess.run(["docker", "exec", "--user", f"{uid}:{uid}", name,
                                     "cat", "/run/probe/database.conf"], capture_output=True)
            check(f"UID {uid} cannot read the private database credential", result.returncode != 0)
        for client in clients:
            client.close()
        stop()
        start()
        owner = AuthorityJobs(1001)
        check("same-domain runtime restart creates a fresh owner job", owner.info["job_id"] != first_job)
        exercise_authorities(owner, Peer, admin, check, restarted=True)
        if args.journal:
            from runtime_journal_probe import verify_authorities_reopened
            verify_authorities_reopened(owner, AuthorityJobs, journal_rows, check)
        if args.journal_receivers:
            from runtime_journal_receiver_probe import verify_authorities_reopened as verify_receiver_authorities
            verify_receiver_authorities(owner, receiver_jobs, receiver_state, check)

        def verify_revoked(peer):
            # Terminating a live backend alone does not prove the durable grant.
            peer.call("DSPPFM FILE(QGPL/SHARED)", False)
            uid = peer.session.uid
            fresh = Peer(uid)
            denial = fresh.call("DSPPFM FILE(QGPL/SHARED)", False)
            check(f"UID {uid} also lacks USE on a fresh authenticated job",
                  fresh.session.info["job_id"] != peer.session.info["job_id"]
                  and "SQLSTATE 42501 (Session/NotSent)" in denial)
            fresh.close()

        daemon_peer, nobody_peer = Peer(1), Peer(65534)
        daemon_peer.call("DSPPFM FILE(QGPL/SHARED)", False)
        nobody_peer.call("DSPPFM FILE(QGPL/SHARED)")
        check("restart preserves revoked PUBLIC versus explicit NOBODY USE", True)
        owner.call("GRTOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", "USER(*PUBLIC)", "AUT(*USE)")
        daemon_peer.call("DSPPFM FILE(QGPL/SHARED)")
        owner.call("GRTOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", "USER(NOBODY)", "AUT(*EXCLUDE)")
        verify_revoked(nobody_peer)
        daemon_peer.call("DSPPFM FILE(QGPL/SHARED)")
        check("UID1 PUBLIC grant never overrides UID65534 explicit exclusion", True)
        owner.call("RVKOBJAUT", "OBJ(QGPL/SHARED)", "OBJTYPE(*FILE)", "USER(*PUBLIC)", "AUT(*ALL)")
        verify_revoked(daemon_peer)
        check("current PUBLIC revocation reaches UID1 without reconnecting", True)

        # Reuse the installed test with real peer identities on a fresh library.
        from installed_catalog_probe import exercise_active_area
        area_owner = NativeSession(0)
        area_owner.call("CRTLIB", "LIB(MIDCAT)")
        area_owner.call("GRTOBJAUT", "OBJ(QSYS/MIDCAT)", "OBJTYPE(*LIB)", "USER(PROBEOWNER)", "AUT(*USE)")
        area_owner.call("CRTPF", "FILE(MIDCAT/DATAA)", "FIELDS(K:INT,V:INT)", "KEY(K)", "UNIQUE(*YES)")
        area_owner.call("STRSQL", "INSERT INTO midcat.dataa(k,v) VALUES (1,40)")
        area_owner.call("GRTOBJAUT", "OBJ(MIDCAT/DATAA)", "OBJTYPE(*FILE)", "USER(PROBEOWNER)", "AUT(*CHANGE)")
        writer = NativeSession(1001)
        exercise_active_area(area_owner, writer, "SELECT k,v FROM midcat.dataa ORDER BY k", check)
        for client in clients:
            client.close()
        stop()
        evidence["result"] = "passed"
    except Exception as error:
        evidence.update(error_type=type(error).__name__, error=str(error))
        if database_created:
            logs = subprocess.run(["docker", "logs", database_name], capture_output=True, text=True, timeout=10)
            evidence["postgres_logs"] = logs.stdout + logs.stderr
        raise
    finally:
        for client in clients:
            client.close()
        if created:
            subprocess.run(["docker", "rm", "-f", "-v", name], capture_output=True, timeout=30)
        if database_created:
            subprocess.run(["docker", "rm", "-f", "-v", database_name], capture_output=True, timeout=30)
        if daemon is not None:
            stdout, stderr = daemon.communicate(timeout=15)
            exits.append({"returncode": daemon.returncode, "stdout": stdout, "stderr": stderr})
        if staged_owner is not None:
            staged_owner.cleanup()
        if temporary is not None:
            temporary.cleanup()
        evidence["daemon_exits"] = exits
        write_report(args.evidence, evidence)
    print(json.dumps({"result": evidence["result"], "checks": len(evidence["checks"])}))


if __name__ == "__main__":
    main()
