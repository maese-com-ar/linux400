"""Real GnuCOBOL/C integration with the runtime; invoked by the database suite."""
import hashlib
import os
from pathlib import Path
import re
import subprocess


COBWORK = """SELECT o.scope, o.id, t.oid, r.oid
FROM l400_catalog.objects o
JOIN pg_class t ON t.oid=to_regclass('l400_data.pf_' || o.id)
JOIN pg_roles r ON r.rolname='l400_' || (SELECT oid FROM pg_database WHERE datname=current_database()) || '_j_' || o.scope
WHERE o.library='QTEMP' AND o.name='COBWORK' AND o.attribute='PF'"""


def verify_retention(identity, admin, check, check_isolation, phase):
    # A completed client cannot confer deletion authority or transfer its scope.
    check(f'{phase} retains the original PF, namespace and job role', admin(COBWORK), identity)
    scope, identifier, _, role = identity.split('|')
    check(f'{phase} has no live backend for the prior role',
          admin(f'SELECT count(*) FROM pg_stat_activity WHERE usesysid={role}'), '0')
    check(f'{phase} preserves the exact C-written temporary record',
          admin(f'SELECT trim(id),amount FROM l400_data.pf_{identifier}'), 'COMMIT|9007199254740992.03')
    check_isolation(scope, 'COBWORK')


def exercise(session, directory, toolchain, env, run, check, admin, wait_until):
    repository = Path(__file__).resolve().parents[2]
    fixtures = Path(__file__).parent / "fixtures"
    include = repository / "libl400/include"
    compiler = toolchain / "cob400c"
    helper = directory / "cobol-helper.o"
    program = directory / "cobol-client"
    run("cc", "-Wall", "-Wextra", "-Werror", "-I", str(include), "-c",
        str(fixtures / "runtime_cobol_helper.c"), "-o", str(helper))
    run(str(compiler), "--input", str(fixtures / "runtime_client.cob"),
        "--output", str(program), "--include", str(include), "--link", str(helper), env=env)
    session.call("CRTPF", "FILE(QGPL/COBRESULT)", "FIELDS(ID:CHAR:12,AMOUNT:DEC:20:2)")
    check("isolated COBOL fixture starts without COBWORK",
          admin("SELECT count(*) FROM l400_catalog.objects WHERE library='QTEMP' AND name='COBWORK'"), "0")
    result = run(str(program), env=env)
    check("compiled COBOL and C share QTEMP, transaction and exact decimals",
          "PASS COBOL" in result.stdout)
    check("compiled COBOL reads its C-written record through a keyed cursor",
          "PASS COBOL native record cursor" in result.stdout)
    check("compiled COBOL opens a C-written file through a job override",
          "PASS COBOL job file override" in result.stdout)
    identity = admin(COBWORK)
    if not re.fullmatch(r"[0-9a-f]{32}\|[1-9][0-9]*\|[1-9][0-9]*\|[1-9][0-9]*", identity):
        raise AssertionError("Expected one COBOL QTEMP file with a persistent role and physical table")
    role = identity.split('|')[-1]
    wait_until(lambda: admin(f"SELECT count(*) FROM pg_stat_activity WHERE usesysid={role}") == '0',
               "COBOL database connection exit")
    check("COBOL commit persists and error rollback restores the value",
          session.sql("SELECT id,amount FROM qgpl.cobresult"),
          "id\tamount\nCOMMIT\t9007199254740992.03\n1 row(s)\n")
    check("COBOL exit rolls back the unfinished transaction",
          "EXIT" not in session.sql("SELECT id FROM qgpl.cobresult"))
    # CBL is the catalog language attribute; ELF is the actual binary format.
    # Check both, rather than accepting the obsolete generic ELF attribute.
    check("COBOL executable is cataloged with toolchain provenance",
          os.getxattr(program, "user.l400.objtype") == b"*PGM"
          and os.getxattr(program, "user.l400.objattr") == b"CBL"
          and os.getxattr(program, "user.l400.toolchain") == b"cob400c"
          and program.read_bytes().startswith(b"\x7fELF"))
    before = hashlib.sha256(program.read_bytes()).hexdigest()
    bad = directory / "invalid.cob"
    bad.write_text("identification division.\nprogram-id. invalid.\nprocedure division.\nthis is invalid.\n")
    failed = subprocess.run([str(compiler), "-i", str(bad), "-o", str(program)],
                            env=env, capture_output=True, text=True, timeout=30)
    check("COBOL compile cannot replace an existing object",
          failed.returncode != 0 and hashlib.sha256(program.read_bytes()).hexdigest() == before)
    missing = directory / "failed-cobol"
    failed = subprocess.run([str(compiler), "-i", str(bad), "-o", str(missing)],
                            env=env, capture_output=True, text=True, timeout=30)
    check("COBOL syntax error has location and leaves no program",
          failed.returncode != 0 and not missing.exists() and "invalid.cob:" in failed.stderr)
    fixed = directory / "fixed.cob"
    fixed.write_text("       identification division.\n       program-id. fixed-test.\n"
                     "       procedure division.\n           display 'PASS FIXED'.\n           stop run.\n")
    fixed_program = directory / "fixed-cobol"
    run(str(compiler), "-i", str(fixed), "-o", str(fixed_program), "--source-format", "fixed", env=env)
    check("COBOL fixed source format compiles and executes",
          "PASS FIXED" in run(str(fixed_program), env=env).stdout)
    return identity
