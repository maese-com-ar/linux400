#!/usr/bin/env python3
"""Exercise l400-pg-backup against a new private Unix-only PostgreSQL cluster.

One snapshot during an open transaction, three restores across two independent clusters.
No existing cluster, filesystem checkpoint, UID remapping or replay.
"""
import argparse
from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import select
import shutil
import signal
import subprocess
import tempfile
import time

from installed_disaster_probe import JOURNAL_SQL, PAYLOAD, check_journal
from postgresql_backup_probe import check_restored_qtemp, create_backup_data, retained_private_file
from test_runtime_database import Session


@contextmanager
def running(args, env, log, stop=signal.SIGTERM):
    with log.open("ab") as output:
        child = subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL, stdout=output, stderr=output)
        try:
            yield child
        finally:
            if child.poll() is None:
                child.send_signal(stop)
            try:
                status = child.wait(timeout=40)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
                raise
            if status:
                raise RuntimeError(f"{args[0].name} exited {status}: {log.read_text(errors='replace')[-512:]}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--postgres-bin-dir", type=Path, required=True)
    parser.add_argument("--backup-bin", type=Path)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if os.geteuid() == 0 or args.evidence.exists():
        parser.error("Use an ordinary UID and a new evidence file")
    bins, pg = args.bin_dir.resolve(), args.postgres_bin_dir.resolve()
    backup = (args.backup_bin or bins / "l400-pg-backup").resolve(strict=True)
    tools = [bins / "l400-runtime", bins / "l400-bootstrap", backup, pg / "postgres",
             pg / "initdb", pg / "psql", pg / "pg_dump", pg / "pg_restore"]
    hashes = {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in tools}
    report = {"result": "FAIL", "scope": __doc__, "sha256": hashes, "checks": [], "databases": {}}

    def check(label, ok):
        report["checks"].append({"name": label, "passed": bool(ok)})
        if not ok:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def exercise(root):
        data, sockets, package = root / "data", root / "pg", root / "snapshot"
        sockets.mkdir(mode=0o700)
        env = {"PATH": os.defpath, "HOME": str(root), "TMPDIR": str(root), "LC_ALL": "C"}

        def run(*command, refused=None):
            result = subprocess.run(command, env=env, stdin=subprocess.DEVNULL, capture_output=True,
                                    text=True, timeout=120)
            if refused:
                check("refused " + refused, result.returncode == 1 and refused in result.stderr)
            elif result.returncode:
                raise RuntimeError(f"{command[0].name}: {result.stderr.strip()}")
            return result.stdout.strip()

        def sql(database, statement):
            return run(pg / "psql", "-XqAtw", "-h", sockets, "-U", "l400fixture", "-d", database,
                       "-v", "ON_ERROR_STOP=1", "-c", statement)

        def config(name):
            return root / (name + ".conf")

        @contextmanager
        def runtime(name):
            catalog, endpoint = root / name, root / (name + ".sock")
            catalog.mkdir(mode=0o700)
            run(bins / "l400-bootstrap", "--root", catalog, "--quiet")
            cmd = [bins / "l400-runtime", "--root", catalog, "--socket", endpoint,
                   "--database-config", config(name)]
            with running(cmd, env, root / (name + ".log")) as child:
                deadline = time.monotonic() + 20
                while True:
                    try:
                        session = Session(endpoint)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        if child.poll() is not None or time.monotonic() > deadline:
                            raise
                        time.sleep(.05)
                try:
                    yield session
                finally:
                    session.close()

        def restore(name, source=package, refused=None):
            run(backup, "restore", "--input", source, "--config", config(name),
                "--pg-restore", pg / "pg_restore", refused=refused)

        def pair(name):
            return sql(name, "SELECT a.value,b.value FROM qgpl.bka a CROSS JOIN qgpl.bkb b WHERE a.id=1 AND b.id=1")

        @contextmanager
        def fresh_cluster(label):
            run(pg / "initdb", "-D", data, "--no-locale", "--encoding=UTF8", "--username=l400fixture",
                "--auth-local=trust", "--auth-host=reject", "--no-instructions")
            report["postgres"] = run(pg / "postgres", "--version")
            cmd = [pg / "postgres", "-D", data, "-h", "", "-k", sockets, "-c", "unix_socket_permissions=0700"]
            with running(cmd, env, root / (label + ".log"), signal.SIGINT) as child:
                deadline = time.monotonic() + 30
                while True:
                    try:
                        sql("postgres", "SELECT 1")
                        break
                    except RuntimeError:
                        if child.poll() is not None or time.monotonic() > deadline:
                            raise
                        time.sleep(.05)
                check("owned cluster uses only its private Unix socket",
                      sql("postgres", "SHOW listen_addresses") == ""
                      and sql("postgres", "SHOW data_directory") == str(data))
                identity = sql("postgres", "SELECT system_identifier FROM pg_control_system()")
                report.setdefault("clusters", {})[label] = identity
                yield identity

        def create_list(owner):
            listing = ("AUTL(BKTEAM)", "DOMAIN(*DATABASE)")
            owner.call("CRTAUTL", *listing)
            owner.call("ADDAUTLE", *listing, "USER(NOBODY)", "AUT(*EXCLUDE)", "REV(1)")
            owner.call("GRTOBJAUT", *listing, "OBJ(QGPL/BKB)", "OBJTYPE(*FILE)", "REV(2)")

        def check_list(name, recovered):
            listing = recovered.call("DSPAUTL", "AUTL(BKTEAM)", "DOMAIN(*DATABASE)", structured=True)["tables"][0]
            rows = [dict(zip(listing["columns"], row, strict=True)) for row in listing["rows"]]
            check(name + " database authorization list retains revision, profile, target and audit",
                  rows[0]["REVISION"] == "3" and rows[1]["NAME"] == "NOBODY" and
                  rows[1]["AUTHORITY"] == "*EXCLUDE" and rows[2]["NAME"] == "QGPL/BKB" and
                  sql(name, "SELECT count(*) FROM l400_catalog.list_audit WHERE name='BKTEAM'") == "3")

        def verify_target(name, number):
            with runtime(name) as recovered:
                check_list(name, recovered)
                for obj in ("BKA", "BKB", "BKTYPES", "BKLF"):
                    recovered.call("CHKOBJINT", "OBJ(QGPL/" + obj + ")")
                rows = recovered.call("DSPPFM", "FILE(QGPL/BKTYPES)", structured=True)["tables"][0]["rows"]
                other = recovered.call("DSPPFM", "FILE(QGPL/BKTYPES)", "MBR(SECOND)", structured=True)["tables"][0]["rows"]
                check(name + " recovered exact decimal, temporal, secondary member and LF",
                      rows[0][2:] == list(typed.values())[1:] and other[0][2] == "-0.01"
                      and sql(name, "SELECT amt::text FROM qgpl.bklf") == typed["AMT"])
                recovered.write("QGPL/BKA", {"ID": str(number), "VALUE": str(number)})
                previous = int(sql(name, "SELECT max(id) FROM l400_catalog.objects"))
                recovered.call("CRTPF", "FILE(QGPL/BKNEW)")
                check(name + " allocates new identities beyond the snapshot",
                      int(sql(name, "SELECT id FROM l400_catalog.objects WHERE name='BKNEW'")) > previous)
                check_restored_qtemp(source, recovered, lambda query: sql(name, query), original_id,
                                     lambda label, ok: check(name + " " + label, ok))

        def exercise_journal():
            # Use a separate catalog. Even easily compressed values expand to
            # 96 MiB in the JSON scan, more than the 64 MiB temporary budget.
            name = "wide_images"
            records = 1536
            sql("postgres", "CREATE DATABASE wide_images")
            sql("postgres", "ALTER DATABASE wide_images SET work_mem = '256kB'")
            sql("postgres", "ALTER DATABASE wide_images SET temp_file_limit = '64MB'")
            config(name).write_text(f"host={sockets} user=l400fixture dbname={name}")
            config(name).chmod(0o600)
            with runtime(name) as job:
                job.call("CRTPF", "FILE(QGPL/DRFILES)", f"FIELDS(K:INT,PAYLOAD:CHAR:{PAYLOAD})",
                         "KEY(K)", "UNIQUE(*YES)")
                job.call("STRSQL", f"INSERT INTO qgpl.drfiles (k,payload) SELECT i, "
                         f"repeat(md5(i::text),{PAYLOAD // 32}) FROM generate_series(1,{records}) AS i")
            sql(name, "ANALYZE")
            count, size = check_journal(sql(name, JOURNAL_SQL), records)
            check("wide journal fits the temporary budget", count == records and size > 0)
            for label, keys, errors, change in [
                ("different content of identical length", records, 1,
                 f"after_image=jsonb_set(after_image,'{{payload}}',to_jsonb(repeat('x',{PAYLOAD})))"),
                ("missing PF key", records, 1, "after_image=jsonb_set(after_image,'{k}','0')"),
                ("absent image", records - 1, 1, "after_image=NULL"),
                ("duplicate valid image", records - 1, 0,
                 "(rrn,after_image)=(SELECT rrn,after_image FROM l400_catalog.journal WHERE rrn=2)"),
            ]:
                sql(name, f"UPDATE l400_catalog.journal SET {change} WHERE rrn=1")
                inventory = sql(name, JOURNAL_SQL)
                try:
                    check_journal(inventory, records)
                except RuntimeError:
                    check("wide journal rejects " + label,
                          inventory.split("|")[2:4] == [str(keys), str(errors)])
                else:
                    raise AssertionError("Accepted " + label)

        with fresh_cluster("original") as origin:
            targets = ("restore_one", "restore_two")
            for name in ("origin_db", *targets):
                sql("postgres", f"CREATE DATABASE {name}")
                config(name).write_text(f"host={sockets} user=l400fixture dbname={name}")
                config(name).chmod(0o600)
                report["databases"][name] = sql(name, "SELECT oid FROM pg_database WHERE datname=current_database()")
            check("three distinct database identities", len(set(report["databases"].values())) == 3)
            with runtime("origin_db") as source:
                typed = create_backup_data(source)
                with closing(Session(root / "origin_db.sock")) as admin:
                    create_list(admin)
                original_id = sql("origin_db", retained_private_file(source))
                source.call("STRCMTCTL")
                source.sql("UPDATE qgpl.bka SET value=1")
                capture = [backup, "capture", "--config", config("origin_db"), "--pg-dump", pg / "pg_dump",
                           "--output"]
                with subprocess.Popen([*capture, package], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                      stderr=subprocess.PIPE, text=True) as child:
                    try:
                        if not select.select([child.stdout], [], [], 30)[0]:
                            raise TimeoutError("Snapshot export")
                        if child.stdout.readline().strip() != "PostgreSQL snapshot captured":
                            raise RuntimeError(child.communicate(timeout=10)[1])
                        source.sql("UPDATE qgpl.bkb SET value=1")
                        source.call("COMMIT")
                        _, errors = child.communicate(timeout=120)
                        if child.returncode:
                            raise RuntimeError(errors)
                    finally:
                        if child.poll() is None:
                            child.kill()
                check("source accepted the later cross-file commit", pair("origin_db") == "1|1")
                run(backup, "verify", "--input", package)
                manifest = json.loads((package / "manifest.json").read_text())
                server_major = int(sql("origin_db", "SHOW server_version_num")) // 10000
                check("manifest identifies the actual PostgreSQL major",
                      manifest["server_major"] == server_major and server_major in (18, 19))
                for version, reason in [(19 if server_major == 18 else 18, "same PostgreSQL major"),
                                        (20, "Unsupported or oversized")]:
                    other = root / f"major-{version}"
                    shutil.copytree(package, other)
                    content = json.dumps(dict(manifest, server_major=version)).encode()
                    (other / "manifest.json").write_bytes(content)
                    (other / "manifest.sha256").write_text(hashlib.sha256(content).hexdigest() + "\n")
                    restore(targets[0], other, reason)
                check("rejected PostgreSQL versions leave the destination empty",
                      sql(targets[0], "SELECT count(*) FROM pg_namespace WHERE nspname='l400_catalog'") == "0")
                run(backup, "restore", "--input", package, "--config", config(targets[0]),
                    "--pg-restore", pg / "pg_dump", refused=f"Matching PostgreSQL {server_major} pg_restore")
                report.update(archive_sha256=manifest["archive_sha256"], tables=len(manifest["tables"]),
                              definitions=len(manifest["structure"]), archive_bytes=manifest["archive_bytes"])
                check("verified catalog 8 package and exact archive digest", manifest["catalog"] == 8 and
                      hashlib.sha256((package / "database.dump").read_bytes()).hexdigest() == manifest["archive_sha256"])
                run(*capture, package, refused="already exists")
                too_small = root / "too-small"
                run(*capture, too_small, "--max-bytes", "16", refused="byte limit")
                check("failed capture does not publish a partial package", not too_small.exists())
                restore("origin_db", refused="leased")
                for file, reason in [("manifest.json", "Manifest checksum mismatch"),
                                     ("database.dump", "PostgreSQL archive checksum/length/format mismatch")]:
                    broken = root / ("broken-" + file)
                    shutil.copytree(package, broken)
                    # Change a byte outside the archive header, keeping the original length.
                    payload = bytearray((broken / file).read_bytes())
                    payload[-1] ^= 1
                    (broken / file).write_bytes(payload)
                    restore(targets[0], broken, reason)
                    check(file + " corruption leaves target empty", sql(targets[0],
                          "SELECT count(*) FROM pg_namespace WHERE nspname='l400_catalog'") == "0")
                substituted = root / "substituted"
                shutil.copytree(package, substituted)
                edited = (substituted / "manifest.json").read_bytes().replace(
                    manifest["identity"]["boot"].strip().encode(), b"00000000-0000-0000-0000-000000000000")
                (substituted / "manifest.json").write_bytes(edited)
                (substituted / "manifest.sha256").write_text(hashlib.sha256(edited).hexdigest() + "\n")
                restore(targets[0], substituted, "identity domain")
                check("resealed foreign identity leaves target empty", sql(targets[0],
                      "SELECT count(*) FROM pg_namespace WHERE nspname='l400_catalog'") == "0")
                for name in targets:
                    restore(name)
                    check(name + " has the earlier complete snapshot", pair(name) == "0|0")
                    restore(name, refused="empty isolated")
                    check(name + " restored the original private file identity before startup",
                          bool(original_id) and sql(name, retained_private_file(source)) == original_id)
                for number, name in enumerate(targets, 2):
                    verify_target(name, number)
                    check(name + " accepts independent writes", sql(name, "SELECT id FROM qgpl.bka ORDER BY id")
                          == f"1\n{number}")
                check("restored mutations do not leak across databases",
                      sql(targets[0], "SELECT id FROM qgpl.bka ORDER BY id") == "1\n2"
                      and sql("origin_db", "SELECT count(*) FROM qgpl.bka") == "1" and pair("origin_db") == "1|1")
                run(backup, "verify", "--input", package)
                check("both restores used the original archive", hashlib.sha256(
                      (package / "database.dump").read_bytes()).hexdigest() == report["archive_sha256"])

        # The source postmaster and runtime have stopped. Transfer only the
        # package to a newly initialized cluster within this identity domain.
        data, sockets = root / "fresh-data", root / "fresh-pg"
        sockets.mkdir(mode=0o700)
        copied = root / "transferred"
        shutil.copytree(package, copied)
        with fresh_cluster("destination") as destination:
            check("distinct cluster without access to the original postmaster",
                  bool(origin) and bool(destination) and destination != origin
                  and not (root / "pg" / ".s.PGSQL.5432").exists())
            name = "fresh_db"
            sql("postgres", f"CREATE DATABASE {name}")
            config(name).write_text(f"host={sockets} user=l400fixture dbname={name}")
            config(name).chmod(0o600)
            report["databases"][name] = sql(name, "SELECT oid FROM pg_database WHERE datname=current_database()")
            run(backup, "verify", "--input", copied)
            restore(name, copied)
            check("fresh cluster restores pre-commit pair from the transferred archive",
                  pair(name) == "0|0" and hashlib.sha256((copied / "database.dump").read_bytes()).hexdigest()
                  == report["archive_sha256"])
            verify_target(name, 4)
            check("new cluster accepts independent work after restore",
                  sql(name, "SELECT id FROM qgpl.bka ORDER BY id") == "1\n4")
            exercise_journal()

    args.evidence.parent.mkdir(parents=True, exist_ok=True)
    with args.evidence.open("x") as stream:
        try:
            with tempfile.TemporaryDirectory(prefix="l400-pg-restore-") as directory:
                exercise(Path(directory))
            check("owned processes stopped and temporary cluster removed", not Path(directory).exists())
            check("binaries unchanged", all(hashlib.sha256(Path(p).read_bytes()).hexdigest() == digest
                                             for p, digest in hashes.items()))
            report["result"] = "PASS"
        except Exception as error:
            report["error"] = repr(error)
            raise
        finally:
            json.dump(report, stream, indent=2)
            stream.write("\n")


if __name__ == "__main__":
    main()
