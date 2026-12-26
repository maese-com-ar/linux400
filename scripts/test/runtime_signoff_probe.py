"""Explicit service sign-off retires a single job. Disconnects retain evidence."""
from contextlib import closing
import os
import shutil


def exercise_compiled(connect, root, admin, check):
    """Use the real compiler and verify retirement of the exact published generation."""
    def program_count(job):
        return admin("SELECT count(*) FROM l400_catalog.objects WHERE library='QTEMP' "
                     f"AND name='PRIVATE' AND scope='{job.info['job_id']}'")

    source = "FILE(QTEMP/QCLSRC)"
    member = "MBR(MAIN.CLP)"
    inputs = "SRCFILE(QTEMP/QCLSRC)", "SRCMBR(MAIN.CLP)"
    module = "MODULE(QTEMP/MOD)", *inputs, "ENTRY(L400CL_TEMP)"
    program = "PGM(QTEMP/PRIVATE)", *inputs

    def prepare(job):
        job.call("CRTPF", "FILE(QTEMP/PRIVATE)")
        job.call("CRTSRCPF", source)
        job.call("ADDPFM", source, member, "SRCTYPE(CLP)")
        current = job.call("L400SRC", "OP(READ)", source, member, structured=True)
        revision = current["tables"][0]["rows"][0][1]
        job.call("L400SRC", "OP(WRITE)", source, member, "CONTENT('PGM\nENDPGM\n')", f"REVISION({revision})")
        job.call("CRTCLMOD", *module)
        return root / ".jobs" / job.info["job_id"]

    with closing(connect()) as owner, closing(connect()) as other:
        directory = prepare(owner)
        sibling = prepare(other)
        owner.call("CRTCLPGM", *program)
        target = directory / "QTEMP/PRIVATE"
        identity = target.stat()
        owner.call("CALL", program[0])
        owner.call("CRTCLPGM", *program, "REPLACE(*YES)")
        check("a new compiled generation coexists with its same-name private file",
              target.is_file() and target.stat().st_ino != identity.st_ino and program_count(owner) == "1")
        owner.call("SIGNOFF")
        check("sign-off retires the recompiled program, source, module and database file",
              not directory.exists() and program_count(owner) == "0")
        check("sign-off leaves the other job's same-name module, source and database file",
              (sibling / "QTEMP/MOD").is_file() and (sibling / "QTEMP/QCLSRC/MAIN.CLP").is_file()
              and program_count(other) == "1")
        other.call("SIGNOFF")
        check("each job retires only its own compiled objects", not sibling.exists())

    for variant, description in (
        ("changed", "changed bytes"), ("alias", "a hard link"),
        ("substitution", "a replacement inode"), ("manifest", "a missing manifest"),
    ):
        with closing(connect()) as job:
            directory = prepare(job)
            target = directory / "QTEMP/MOD"
            if variant == "changed":
                with target.open("r+b") as stream:
                    stream.write(b"EDIT")
            elif variant == "alias":
                os.link(target, root.parent / "private-module-alias")
            elif variant == "substitution":
                replacement = target.with_name("replacement")
                shutil.copy2(target, replacement)
                replacement.replace(target)
            else:
                os.removexattr(target, "user.l400.toolchain.manifest")
            before = target.stat()
            job.call("SIGNOFF", succeeds=False)
            check(f"a compiled module with {description} blocks all retirement",
                  target.stat().st_ino == before.st_ino and (directory / "QTEMP/QCLSRC/MAIN.CLP").is_file()
                  and program_count(job) == "1")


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
