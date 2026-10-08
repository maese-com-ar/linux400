#!/usr/bin/env python3
"""Verify the D04 engine candidate in an isolated, disposable PostgreSQL instance.

No host database, published port, source bind mount, or privileged container is
used. This qualifies engine primitives; Linux/400 integration remains separate.
"""

import argparse
import json
from pathlib import Path
import subprocess
import time
import uuid

IMAGE = "postgres@sha256:77f585114c32fbca283dc835b0596f4e52b51b4c6662d7810b2f4084f60a1873"
FIXTURE = Path(__file__).parent / "fixtures" / "postgresql_contract.sql"


def run(*args, **kwargs):
    return subprocess.run(args, text=True, capture_output=True, timeout=60, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image", default=IMAGE)
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    name = "linux400-db-probe-" + uuid.uuid4().hex
    created = False
    children = []
    evidence = {"scope": "D04 engine primitives; not G06 acceptance", "checks": []}

    def psql_args():
        return ["docker", "exec", "-i", name, "psql", "-X", "-qAt", "-v", "ON_ERROR_STOP=1", "-U", "postgres"]

    def sql(statement, expected_error=False):
        result = run(*psql_args(), input=statement)
        if expected_error:
            if result.returncode == 0:
                raise AssertionError("Expected SQL failure")
        elif result.returncode != 0:
            raise RuntimeError(result.stderr)
        return result

    def scalar(statement):
        return sql(statement).stdout.strip()

    def check(label, actual, expected):
        if actual != expected:
            raise AssertionError(f"{label}: expected {expected!r}, got {actual!r}")
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def wait_until(predicate, label, seconds=30):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if predicate():
                return
            time.sleep(0.1)
        raise TimeoutError(label)

    def ready():
        result = run("docker", "exec", name, "sh", "-c",
                     'test "$(cat /proc/1/comm)" = postgres && pg_isready -U postgres')
        return result.returncode == 0

    def transaction(label, statement):
        child = subprocess.Popen(psql_args(), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, text=True)
        children.append(child)
        child.stdin.write(f"SET application_name = '{label}'; BEGIN; {statement}; SELECT pg_sleep(300);\n")
        child.stdin.close()
        child.stdin = None
        def at_barrier():
            if child.poll() is not None:
                stdout, stderr = child.communicate()
                raise RuntimeError(f"Transaction exited before barrier: {stdout} {stderr}")
            return scalar("SELECT count(*) FROM pg_stat_activity "
                          f"WHERE application_name = '{label}' AND state = 'active' "
                          "AND query LIKE '%SELECT pg_sleep(300)%'") == "1"

        try:
            wait_until(at_barrier, "transaction did not reach barrier")
        except TimeoutError as error:
            detail = scalar("SELECT application_name || ':' || state || ':' || COALESCE(wait_event,'') || ':' || query "
                            f"FROM pg_stat_activity WHERE application_name='{label}'")
            raise TimeoutError(f"{error}: {detail}") from error
        return child

    try:
        create = run("docker", "create", "--name", name, "--network", "none",
                     "--label", "linux400.purpose=architecture-probe",
                     "-e", "POSTGRES_HOST_AUTH_METHOD=trust", args.image)
        if create.returncode:
            raise RuntimeError(create.stderr)
        created = True
        run("docker", "start", name, check=True)
        wait_until(ready, "PostgreSQL startup")
        evidence["image"] = run("docker", "inspect", "--format", "{{.Image}}", name, check=True).stdout.strip()
        evidence["version"] = scalar("SELECT version()")
        sql(FIXTURE.read_text())
        check("exact decimal aggregation", scalar("SELECT sum(total) FROM l400_probe.first_orders"), "30.30")
        check("duplicate access-path keys", scalar("SELECT count(*) FROM l400_probe.first_orders WHERE customer='C001'"), "2")
        check("member isolation", scalar("SELECT quantity FROM l400_probe.stock WHERE member='SECOND'"), "200.000")
        check("large exact decimal arithmetic", scalar("SELECT (99999999999999999999999999999.99::numeric + 0.01)::text"),
              "100000000000000000000000000000.00")
        before = scalar("SELECT count(*) FROM l400_probe.journal")
        invalid = sql("BEGIN; UPDATE l400_probe.stock SET quantity=50 WHERE member='FIRST'; "
            "INSERT INTO l400_probe.orders(member,customer,sku,total) VALUES('FIRST','C002','MISSING',1); COMMIT;",
            expected_error=True)
        check("referential integrity rejects invalid write", "foreign key constraint" in invalid.stderr, True)
        check("multi-file rollback", scalar("SELECT quantity FROM l400_probe.stock WHERE member='FIRST'"), "100.000")
        check("journal rolls back with data", scalar("SELECT count(*) FROM l400_probe.journal"), before)

        holder = transaction("l400_probe_lock", "UPDATE l400_probe.stock SET quantity=50 WHERE member='FIRST'")
        check("uncommitted record hidden", scalar("SELECT quantity FROM l400_probe.stock WHERE member='FIRST'"), "100.000")
        error = sql("SET lock_timeout='150ms'; UPDATE l400_probe.stock SET quantity=60 WHERE member='FIRST'", expected_error=True)
        check("record lock timeout", "lock timeout" in error.stderr, True)
        sql("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE application_name='l400_probe_lock'")
        holder.communicate(timeout=10)
        check("job termination rolls back", scalar("SELECT quantity FROM l400_probe.stock WHERE member='FIRST'"), "100.000")

        sql("BEGIN; UPDATE l400_probe.stock SET quantity=90 WHERE member='FIRST'; "
            "INSERT INTO l400_probe.orders(member,customer,sku,total) VALUES('FIRST','C003','ITEM',1.01); COMMIT;")
        journal_committed = scalar("SELECT count(*) FROM l400_probe.journal")
        active = transaction("l400_probe_crash", "UPDATE l400_probe.stock SET quantity=1 WHERE member='FIRST'; "
                             "INSERT INTO l400_probe.orders(member,customer,sku,total) VALUES('FIRST','UNCOMMIT','ITEM',100)")
        run("docker", "kill", "--signal", "KILL", name, check=True)
        active.communicate(timeout=10)
        run("docker", "start", name, check=True)
        wait_until(ready, "PostgreSQL crash recovery")
        check("confirmed commit survives crash", scalar("SELECT quantity FROM l400_probe.stock WHERE member='FIRST'"), "90.000")
        check("uncommitted insert absent after crash", scalar("SELECT count(*) FROM l400_probe.orders WHERE customer='UNCOMMIT'"), "0")
        check("data and journal recover together", scalar("SELECT count(*) FROM l400_probe.journal"), journal_committed)
        check("index agrees after recovery", scalar("SET enable_seqscan=off; SELECT count(*) FROM l400_probe.orders WHERE member='FIRST' AND customer='C001'"), "2")
        evidence["result"] = "passed"
    finally:
        if created:
            run("docker", "rm", "-f", "-v", name, check=True)
        for child in children:
            if child.poll() is None:
                child.terminate()
                child.communicate(timeout=10)
    if args.evidence:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))


if __name__ == "__main__":
    main()
