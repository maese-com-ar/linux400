"""Explicit service sign-off retires a single job. Disconnects retain evidence."""
from contextlib import closing


def exercise(connect, admin, check):
    def scope(job):
        return job.info["job_id"]

    def private(job):
        return admin("SELECT string_agg(name, ',' ORDER BY name) FROM l400_catalog.objects "
                     f"WHERE scope='{scope(job)}' AND library='QTEMP'")

    def role(job):
        return admin("SELECT count(*) FROM pg_roles WHERE rolname='l400_'||"
                     "(SELECT oid::text FROM pg_database WHERE datname=current_database())||"
                     f"'_j_{scope(job)}'")

    with closing(connect()) as owner, closing(connect()) as other:
        for job in [owner, other]:
            job.call("CRTPF", "FILE(QTEMP/ONE)")
            job.write("QTEMP/ONE", {"KEY": "A", "DATA": "private"})
            job.call("CRTDTAARA", "DTAARA(QTEMP/STATE)", "TYPE(*CHAR)", "LEN(8)", "VALUE(ORIGINAL)")
            job.call("CHGDTAARA", "DTAARA(QTEMP/STATE)", "VALUE(UPDATED)")
            job.call("CRTSRCPF", "FILE(QTEMP/SOURCES)")
            job.call("ADDPFM", "FILE(QTEMP/SOURCES)", "MBR(TEMP.CLP)")
        owner.call("CRTLF", "FILE(QTEMP/TWO)", "SRCFILE(QTEMP/ONE)", "KEY(KEY)")
        owner.call("CRTPF", "FILE(QGPL/PERSIST)")
        owner.write("QGPL/PERSIST", {"KEY": "B", "DATA": "permanent"})
        owner.call("CRTLF", "FILE(QTEMP/THREE)", "SRCFILE(QGPL/PERSIST)", "KEY(KEY)")
        owner.call("SIGNOFF", f"JOB({scope(other)})", succeeds=False)
        check("sign-off refuses a target job", private(owner) == "ONE,THREE,TWO" and role(owner) == "1")
        owner.call("SIGNOFF")
        check("sign-off removes only the private schema, views, files and role", not private(owner)
              and role(owner) == "0" and admin(f"SELECT count(*) FROM pg_namespace WHERE nspname='l400_temp_{scope(owner)}'") == "0")
        check("sign-off preserves another namespace and permanent LF base", private(other) == "ONE"
              and "private" in other.call("DSPPFM", "FILE(QTEMP/ONE)")["message"]
              and "permanent" in other.sql("SELECT * FROM qgpl.persist"))
        check("sign-off preserves the other job's filesystem objects alongside its private SQL schema",
              "UPDATED" in other.call("DSPDTAARA", "DTAARA(QTEMP/STATE)")["message"]
              and other.call("DSPOBJD", "OBJ(QTEMP/SOURCES)")["code"] == "CPF0000")
        check("private catalog retirement retains audited object identities", admin(
            f"SELECT count(*) FROM l400_catalog.object_audit WHERE operation='SIGNOFF' AND job_id='{scope(owner)}'"), "3")
        try:
            owner.call("SESSION")
        except (EOFError, BrokenPipeError, ConnectionResetError):
            pass
        else:
            raise AssertionError("sign-off accepted another command")
        other.call("SIGNOFF")

    with closing(connect()) as empty:
        empty.call("SIGNOFF")
        check("an empty job releases its database role", role(empty), "0")

    with closing(connect()) as blocked:
        blocked.call("CRTPF", "FILE(QTEMP/PROTECTED)")
        schema = "l400_temp_" + scope(blocked)
        admin(f"CREATE TABLE {schema}.unknown_payload(k int)")
        blocked.call("SIGNOFF", succeeds=False)
        check("a foreign dependency rolls back retirement of all private objects",
              private(blocked) == "PROTECTED" and role(blocked) == "1" and
              admin(f"SELECT count(*) FROM {schema}.protected") == "0" and
              admin(f"SELECT count(*) FROM {schema}.unknown_payload") == "0")

    with closing(connect()) as pending:
        pending.call("CRTPF", "FILE(QTEMP/PENDING)")
        pending.call("STRCMTCTL")
        pending.write("QGPL/PERSIST", {"KEY": "C", "DATA": "uncommitted"})
        pending.call("SIGNOFF", succeeds=False)
        check("active commitment control retains the scope and rolls back uncommitted work on close",
              private(pending) == "PENDING" and role(pending) == "1" and
              admin("SELECT count(*) FROM qgpl.persist") == "1")
