"""Actual pg_dump/pg_restore under load; no simulated engine or credentials."""
import json
import hashlib
import os
from pathlib import Path
import select
import shlex
import subprocess
import uuid


def create_backup_data(owner):
    for name in ["BKA", "BKB"]:
        owner.call("CRTPF", f"FILE(QGPL/{name})", "FIELDS(ID:INT,VALUE:INT)", "KEY(ID)", "UNIQUE(*YES)")
        owner.write("QGPL/" + name, {"ID": "1", "VALUE": "0"})
    owner.call("CRTPF", "FILE(QGPL/BKTYPES)", "FIELDS(ID:INT,AMT:DEC:20:2,DAY:DATE,TM:TIME,STAMP:TIMESTAMP)")
    typed = {"ID": "1", "AMT": "9007199254740992.03", "DAY": "2024-02-29", "TM": "23:59:59", "STAMP": "2024-02-29 23:59:59.000001"}
    owner.write("QGPL/BKTYPES", typed)
    owner.call("ADDPFM", "FILE(QGPL/BKTYPES)", "MBR(SECOND)")
    owner.call("WRTPFM", "FILE(QGPL/BKTYPES)", "MBR(SECOND)", "VALUES('" + json.dumps({**typed, "ID": "2", "AMT": "-0.01"}) + "')")
    owner.call("CRTLF", "FILE(QGPL/BKLF)", "SRCFILE(QGPL/BKTYPES)", "KEY(AMT)")
    owner.call("CRTPF", "FILE(QTEMP/BKPRIVATE)")
    owner.write("QTEMP/BKPRIVATE", {"KEY": "PRIVATE", "DATA": "not a recoverable session"})
    return typed


def retained_private_file(owner):
    scope = uuid.UUID(hex=owner.info["job_id"]).hex
    return ("SELECT id FROM l400_catalog.objects WHERE library='QTEMP' AND name='BKPRIVATE' "
            f"AND attribute='PF' AND scope='{scope}'")


def check_restored_qtemp(owner, recovered, target_sql, original_id, check):
    # RetainOnly keeps the prior job's catalog identity, but neither record I/O
    # nor a qualified SQL reference may adopt it in the new job.
    scope = uuid.UUID(hex=owner.info["job_id"]).hex
    check("prior QTEMP identity retained outside the current job",
          bool(original_id) and target_sql(retained_private_file(owner)) == original_id
          and recovered.info["job_id"] != owner.info["job_id"])
    missing = recovered.call("DSPPFM", "FILE(QTEMP/BKPRIVATE)", succeeds=False)
    check("fresh record namespace cannot adopt a retained QTEMP file",
          "42P01 (Session/NotSent)" in missing["message"])
    denied = recovered.call("STRSQL", f'SELECT * FROM l400_temp_{scope}."bkprivate"', succeeds=False)
    check("qualified SQL cannot read a prior job's QTEMP file", "42501" in denied["message"])
    recovered.call("STRSQL", "SELECT value FROM qgpl.bka")


def stage_tools(container, directory):
    """Run real cached musl PostgreSQL 19 tools via their own copied ELF loader.

    No host loader/library/security changes or package installation are needed.
    Wrappers exec the real binary in place, preserving process/timeout semantics.
    """
    directory.mkdir(mode=0o700)
    dependencies = set()
    for binary in ["pg_dump", "pg_restore"]:
        result = subprocess.run(["docker", "exec", container, "ldd", "/usr/local/bin/" + binary], text=True, capture_output=True, check=True)
        for line in result.stdout.splitlines():
            for item in line.split():
                if item.startswith("/"):
                    dependencies.add(item)
        dependencies.add("/usr/local/bin/" + binary)
    loader = next(path for path in dependencies if "/ld-musl-" in path)
    for path in sorted(dependencies):
        target = directory / path.lstrip("/")
        target.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(["docker", "cp", "-L", container + ":" + path, str(target)], check=True, capture_output=True)
    for binary in ["pg_dump", "pg_restore"]:
        wrapper = directory / binary
        wrapper.write_text('#!/bin/sh\nset -eu\nunset LD_PRELOAD LD_LIBRARY_PATH\n'
                           'base=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)\n'
                           'exec "$base' + loader + '" --library-path "$base/lib:$base/usr/lib:$base/usr/local/lib" "$base/usr/local/bin/' + binary + '" "$@"\n')
        wrapper.chmod(0o700)
    return directory


def exercise(owner, factory, runtime, database, password, run, admin, check, artifacts):
    cli = "/opt/l400-pg-backup"
    parent = "/run/probe/backups"
    package = parent + "/snapshot"
    def value(session, sql):
        return session.call("STRSQL", sql)["tables"][0]["rows"][0][0]
    run("docker", "exec", runtime, "mkdir", "-m", "700", parent)
    typed = create_backup_data(owner)
    writer = factory(1001)
    writer.call("STRCMTCTL")
    writer.sql("UPDATE qgpl.bka SET value=1")
    # A real transaction is half-written when the exported snapshot is taken.
    child = subprocess.Popen(["docker", "exec", runtime, cli, "capture", "--config", "/run/probe/database.conf", "--output", package, "--pg-dump", "/opt/pgtools/pg_dump"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        if not select.select([child.stdout], [], [], 30)[0] or "snapshot captured" not in child.stdout.readline():
            out, error = child.communicate(timeout=10)
            raise RuntimeError("Snapshot export failed: " + out + error)
        writer.sql("UPDATE qgpl.bkb SET value=1")
        writer.call("COMMIT")
        out, error = child.communicate(timeout=120)
        if child.returncode:
            raise RuntimeError(out + error)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=10)
        writer.close()
    check("PostgreSQL backup completes with a real late cross-file commit and active runtime", value(owner, "SELECT value FROM qgpl.bka") == "1" and value(owner, "SELECT value FROM qgpl.bkb") == "1")
    run("docker", "exec", runtime, cli, "verify", "--input", package)
    manifest = json.loads(run("docker", "exec", runtime, "cat", package + "/manifest.json"))
    artifacts.mkdir(mode=0o700)
    # Write byte-identical new private files as the local controller. Never
    # translate foreign directory owners across the Cloud user namespace.
    for filename in ["database.dump", "manifest.json", "manifest.sha256"]:
        fd = os.open(artifacts / filename, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "wb") as stream:
            subprocess.run(["docker", "exec", runtime, "cat", package + "/" + filename], stdout=stream, stderr=subprocess.PIPE, check=True)
    assert hashlib.sha256((artifacts / "database.dump").read_bytes()).hexdigest() == manifest["archive_sha256"]
    check("PostgreSQL backup records one snapshot catalog8 structure and all table digests", manifest["catalog"] == 8 and len(manifest["archive_sha256"]) == 64 and len(manifest["tables"]) > 10)

    def failure(*args, contains):
        result = subprocess.run(["docker", "exec", runtime, cli, *args], capture_output=True, text=True, timeout=120)
        if not result.returncode or contains.lower() not in result.stderr.lower():
            raise AssertionError((args, result.returncode, result.stdout, result.stderr))

    failure("capture", "--config", "/run/probe/database.conf", "--output", package, "--pg-dump", "/opt/pgtools/pg_dump", contains="already exists")
    failure("capture", "--config", "/run/probe/database.conf", "--output", parent + "/too-small", "--pg-dump", "/opt/pgtools/pg_dump", "--max-bytes", "16", contains="byte limit")
    check("PostgreSQL backup never replaces a package or publishes an over-budget capture", subprocess.run(["docker", "exec", runtime, "test", "-e", parent + "/too-small"]).returncode != 0)
    run("docker", "exec", runtime, cli, "verify", "--input", package)
    def reseal(path):
        digest = run("docker", "exec", runtime, "sha256sum", path + "/manifest.json").split()[0]
        run("docker", "exec", "-i", runtime, "sh", "-c", "cat > " + shlex.quote(path + "/manifest.sha256"), input=digest + "\n")
    run("docker", "exec", runtime, "cp", "-a", package, parent + "/future-format")
    run("docker", "exec", runtime, "sed", "-i", 's/"format": 1/"format": 99/', parent + "/future-format/manifest.json")
    reseal(parent + "/future-format")
    failure("verify", "--input", parent + "/future-format", contains="unsupported")
    check("PostgreSQL backup refuses unknown package versions", True)
    for uid in [1001, 65534]:
        result = subprocess.run(["docker", "exec", "--user", str(uid), runtime, "cat", package + "/database.dump"], capture_output=True)
        check(f"PostgreSQL backup archive is private from UID{uid}", result.returncode != 0)
    admin("CREATE DATABASE linux400_restore")
    admin("CREATE DATABASE linux400_badrestore")

    def config(name):
        path = "/run/probe/" + name + ".conf"
        run("docker", "exec", "-i", runtime, "sh", "-c", "umask 077; cat > " + shlex.quote(path),
            input=f"host=/probe user=postgres dbname={name} password={password}")
        return path

    target_config, bad_config = config("linux400_restore"), config("linux400_badrestore")

    def target_sql(sql, db="linux400_restore"):
        return run("docker", "exec", "-e", f"PGPASSWORD={password}", database,
                   "psql", "-h", "/probe", "-U", "postgres", "-d", db, "-XqAt", "-v", "ON_ERROR_STOP=1", "-c", sql)

    run("docker", "exec", runtime, "cp", "-a", package, parent + "/bad-manifest")
    run("docker", "exec", runtime, "sh", "-c", "printf ' ' >> " + parent + "/bad-manifest/manifest.json")
    failure("restore", "--config", bad_config, "--input", parent + "/bad-manifest", "--pg-restore", "/opt/pgtools/pg_restore", contains="manifest checksum")
    check("PostgreSQL restore rejects altered manifest bytes before any target data", target_sql("SELECT count(*) FROM pg_namespace WHERE nspname='l400_catalog'", "linux400_badrestore"), "0")

    run("docker", "exec", runtime, "cp", "-a", package, parent + "/corrupt")
    run("docker", "exec", runtime, "sh", "-c", "printf X >> " + parent + "/corrupt/database.dump")
    failure("restore", "--config", bad_config, "--input", parent + "/corrupt", "--pg-restore", "/opt/pgtools/pg_restore", contains="mismatch")
    check("PostgreSQL restore detects corruption before changing its empty target", target_sql("SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname !~ '^pg_' AND n.nspname<>'information_schema'", "linux400_badrestore"), "0")
    run("docker", "exec", runtime, "cp", "-a", package, parent + "/identity")
    boot = manifest["identity"]["boot"].strip()
    run("docker", "exec", runtime, "sed", "-i", "s/" + boot + "/00000000-0000-0000-0000-000000000000/", parent + "/identity/manifest.json")
    reseal(parent + "/identity")
    failure("restore", "--config", bad_config, "--input", parent + "/identity", "--pg-restore", "/opt/pgtools/pg_restore", contains="identity domain")
    check("PostgreSQL restore refuses identity substitution before target changes", target_sql("SELECT count(*) FROM pg_namespace WHERE nspname='l400_catalog'", "linux400_badrestore"), "0")
    target_sql("CREATE TABLE public.marker(value text); INSERT INTO public.marker VALUES('preserve')", "linux400_badrestore")
    failure("restore", "--config", bad_config, "--input", package, "--pg-restore", "/opt/pgtools/pg_restore", contains="empty isolated")
    check("PostgreSQL restore preserves unrelated existing target data", target_sql("SELECT value FROM public.marker", "linux400_badrestore"), "preserve")
    failure("restore", "--config", "/run/probe/database.conf", "--input", package, "--pg-restore", "/opt/pgtools/pg_restore", contains="leased")
    check("PostgreSQL restore cannot replace the source live runtime database", value(owner, "SELECT value FROM qgpl.bka"), "1")
    run("docker", "exec", runtime, cli, "restore", "--config", target_config, "--input", package, "--pg-restore", "/opt/pgtools/pg_restore")
    check("PostgreSQL restore recovers the exported cross-file snapshot instead of the later commit", target_sql("SELECT a.value=b.value AND a.value=0 FROM qgpl.bka a CROSS JOIN qgpl.bkb b"), "t")
    check("PostgreSQL restore retains receivers and images inside the independent database", int(target_sql("SELECT count(*) FROM l400_catalog.journal_receiver_entries")) > 0)
    original_id = admin(retained_private_file(owner))
    check("PostgreSQL restore retains the specific private QTEMP file before startup",
          bool(original_id) and target_sql(retained_private_file(owner)) == original_id)
    source_oid = admin("SELECT oid FROM pg_database WHERE datname=current_database()")
    target_oid = target_sql("SELECT oid FROM pg_database WHERE datname=current_database()")
    check("PostgreSQL restore has an independent database role namespace", source_oid != target_oid)
    run("docker", "exec", runtime, "mkdir", "-m", "700", "/l400-restore")
    run("docker", "exec", runtime, "/opt/l400-bootstrap", "--root", "/l400-restore", "--quiet")
    restored = None
    sessions = []
    try:
        restored = subprocess.Popen(["docker", "exec", runtime, "sh", "-c",
            "echo $$ > /run/probe/restore.pid; exec /opt/l400-runtime --root /l400-restore --socket /run/probe/restore.sock --database-config " + target_config], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if not select.select([restored.stdout], [], [], 20)[0] or "runtime ready" not in restored.stdout.readline():
            out, error = restored.communicate(timeout=5)
            raise RuntimeError("Restored runtime not ready: " + out + error)
        run("docker", "exec", runtime, "chmod", "666", "/run/probe/restore.sock")
        own = factory(1001, socket="/run/probe/restore.sock")
        peer = factory(65534, socket="/run/probe/restore.sock")
        daemon = factory(1, socket="/run/probe/restore.sock")
        sessions.extend([own, peer, daemon])
        check("PostgreSQL restored runtime admits fresh actual identities", own.info["uid"] == 1001 and peer.info["uid"] == 65534 and daemon.info["uid"] == 1 and own.info["job_id"] != owner.info["job_id"])
        check_restored_qtemp(owner, own, target_sql, original_id, check)
        check("PostgreSQL restored authority projects NOBODY USE from catalog", "committed" in str(peer.call("DSPPFM", "FILE(QGPL/SHARED)")["tables"]))
        peer.call("WRTPFM", "FILE(QGPL/SHARED)", "KEY(DENIED)", "DATA(no)", succeeds=False)
        daemon.call("DSPPFM", "FILE(QGPL/SHARED)", succeeds=False)
        check("PostgreSQL restored exclusion and write denial remain effective across UIDs", True)
        own.call("CHKOBJINT", "OBJ(QGPL/BKA)")
        own.call("CHKOBJINT", "OBJ(QGPL/SHARED)")
        own.call("CHKOBJINT", "OBJ(QGPL/BKTYPES)")
        own.call("CHKOBJINT", "OBJ(QGPL/BKLF)")
        check("PostgreSQL restored tables views indices triggers and members pass runtime integrity", True)
        check("PostgreSQL restored decimal and temporal data remain exact beyond binary float precision",
              own.call("DSPPFM", "FILE(QGPL/BKTYPES)")["tables"][0]["rows"][0][2:],
              [typed["AMT"], typed["DAY"], typed["TM"], typed["STAMP"]])
        check("PostgreSQL restored secondary member and logical access path remain bound to the same PF",
              own.call("DSPPFM", "FILE(QGPL/BKTYPES)", "MBR(SECOND)")["tables"][0]["rows"][0][2] == "-0.01" and
              value(own, "SELECT amt::text FROM qgpl.bklf") == typed["AMT"])
        for name in ["BKA", "BKB"]:
            own.write("QGPL/" + name, {"ID": "2", "VALUE": "2"})
        check("PostgreSQL restored record RRN allocation continues without reuse", len(own.call("DSPPFM", "FILE(QGPL/BKA)")["tables"][0]["rows"]), 2)
        administrator = factory(0, socket="/run/probe/restore.sock")
        sessions.append(administrator)
        prior = int(target_sql("SELECT max(id) FROM l400_catalog.objects"))
        administrator.call("CRTPF", "FILE(QGPL/BKNEW)")
        check("PostgreSQL restored object identity sequence advances safely under unchanged library authority", int(target_sql("SELECT id FROM l400_catalog.objects WHERE name='BKNEW'")) > prior)
        for table in ["journal_receiver_entries", "authorities"]:
            peer.call("STRSQL", "SELECT * FROM l400_catalog." + table, succeeds=False)
        check("PostgreSQL restored private catalog grants are not broadened by ACL omission", True)
    finally:
        for session in sessions:
            session.close()
        if restored is not None:
            if restored.poll() is None:
                run("docker", "exec", runtime, "sh", "-c", "kill -TERM $(cat /run/probe/restore.pid)")
                out, error = restored.communicate(timeout=40)
                if restored.returncode:
                    raise RuntimeError(out + error)
    check("PostgreSQL original runtime remains usable after independent restore", value(owner, "SELECT value FROM qgpl.bka"), "1")
    return {"archive_bytes": manifest["archive_bytes"], "archive_sha256": manifest["archive_sha256"],
            "tables": len(manifest["tables"]), "definitions": len(manifest["structure"]),
            "source_database_oid": source_oid, "target_database_oid": target_oid,
            "scope": "same live identity domain; PostgreSQL component only, no filesystem checkpoint or replay"}
