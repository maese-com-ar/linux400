"""Multi-account exercise inside a fresh, networkless installed-userland container."""
from contextlib import contextmanager, closing
import grp
import json
import os
from pathlib import Path
import pwd
import secrets
import select
import shutil
import signal
import stat
import subprocess
import time
import uuid

from order_report_probe import finish_close, plan_close, rows, snapshot
from installed_toolchain_probe import development, service_bindings
from installed_editor_probe import editing
from installed_jobs_probe import exercise_jobs
from installed_messages_probe import exercise_messages
from installed_order_display import submit_pair
from installed_order_faults import interruptions
from installed_daily_probe import daily
from installed_catalog_probe import exercise_catalog
from installed_save_probe import queue_saves, selective_save
from installed_file_save_probe import file_saves
from installed_export_probe import export
from installed_writer_probe import exercise as writer

BIN = Path("/opt/l400/bin")
STAGE = Path("/mnt/l400-test")
SOCKET = Path("/run/l400/runtime.sock")
SUPERVISOR = Path("/usr/local/sbin/l400-runtime-installed")
USERS = ("operone", "opertwo")
CHECKS = []


def check(label, condition):
    if not condition:
        raise AssertionError(label)
    CHECKS.append(label)
    print("PASS", label, flush=True)


def provision():
    if (os.getuid() != 0 or not Path("/.dockerenv").exists() or not STAGE.is_mount()
            or os.environ.get("L400_DISPOSABLE") != "installed-orders"
            or os.path.lexists("/etc/l400") or Path("/var/lib/l400").is_symlink()
            or any(Path("/var/lib/l400").iterdir())
            or os.path.lexists("/run/l400") or list(Path("/l400").iterdir())
            or any(STAGE.iterdir()) or set(os.listdir("/sys/class/net")) != {"lo"}):
        raise RuntimeError("Expected an empty disposable Linux/400 test image")
    Path("/run/l400").mkdir(mode=0o755)
    marker = SOCKET.parent / "boot-mode"
    marker.write_text("install\n")
    for name in ["var/lib", "etc", "opt/l400"]:
        (STAGE / name).mkdir(parents=True)
    for name in ["live-demo-toolchain.json", "rpg-toolchain.candidate.json", "base-version", "profile"]:
        source = Path("/opt/l400", name)
        shutil.copy2(source, STAGE / source.relative_to("/"))
    shutil.copytree(BIN, STAGE / 'opt/l400/bin', symlinks=True)
    subprocess.run(["python3", "-I", "/opt/l400/scripts/runtime/l400_installed_database.py",
                    "provision", STAGE], check=True, timeout=180)
    for name in ["etc/l400", "var/lib/l400"]:
        subprocess.run(["cp", "-a", str(STAGE / name) + "/.", "/" + name], check=True)
    Path("/etc/l400/installed").write_text("installed-pg19\n")
    marker.write_text("installed\n")
    Path("/l400").chmod(0o700)
    subprocess.run([BIN / "l400-bootstrap", "--root", "/l400", "--quiet"], check=True)
    enroll()


def enroll():
    existing = {item.pw_name: item for item in pwd.getpwall() if item.pw_name in USERS}
    if existing:
        terminals = grp.getgrnam("l400users").gr_mem
        if set(existing) != set(USERS) or not all(
            item.pw_uid >= 1000 and item.pw_gid != 0 and item.pw_shell == "/usr/local/bin/l400-session"
            and item.pw_name in terminals for item in existing.values()
        ):
            raise RuntimeError("Unexpected terminal enrollment")
        return
    for index, user in enumerate(USERS, start=1001):
        subprocess.run(["adduser", "-D", "-H", "-s", "/usr/local/bin/l400-session",
                        "-u", str(index), user], check=True)
        subprocess.run(["addgroup", user, "l400users"], check=True)
        # Direct socket tests also exercise the installed sign-on policy.
        # The fixture secret is discarded and never accepted over SSH.
        subprocess.run(["/bin/busybox", "chpasswd", "-c", "sha512"],
                       input=f"{user}:{secrets.token_hex(24)}\n".encode(), check=True)


def credentials(user):
    account = pwd.getpwnam(user)
    return dict(user=account.pw_uid, group=account.pw_gid,
                extra_groups=os.getgrouplist(user, account.pw_gid))


@contextmanager
def runtime():
    process = subprocess.Popen([SUPERVISOR])
    try:
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline and process.poll() is None:
            if SOCKET.is_socket():
                info = SOCKET.lstat()
                if (info.st_uid == 0 and info.st_gid == grp.getgrnam("l400users").gr_gid
                        and stat.S_IMODE(info.st_mode) == 0o660):
                    break
            time.sleep(.1)
        else:
            raise RuntimeError("Installed supervisor did not publish its socket")
        yield process
        if process.poll() is not None:
            raise RuntimeError("Installed database/runtime exited unexpectedly")
    finally:
        if process.poll() is None:
            process.send_signal(signal.SIGTERM)
        if process.wait(timeout=45) != 0:
            raise RuntimeError("Installed supervisor failed")


class CommandSession:
    def __init__(self, binaries, endpoint, user, identity):
        self.user = user
        self.child = subprocess.Popen([binaries / "l400-session", "--socket", endpoint, "--json", "--structured"],
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                                      bufsize=1, **identity)
        try:
            self.info = self.receive()["session"]
            if (self.info["profile"] != user.upper() or self.info["uid"] != pwd.getpwnam(user).pw_uid):
                raise AssertionError("Unexpected SO_PEERCRED identity")
        except Exception:
            self.close()
            raise

    def close(self):
        self.child.stdin.close()
        try:
            self.child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.child.kill()
            self.child.wait()
            raise
        finally:
            self.child.stdout.close()

    def receive(self):
        if not select.select([self.child.stdout], [], [], 60)[0]:
            raise TimeoutError("Terminal response")
        line = self.child.stdout.readline()
        if not line:
            raise RuntimeError(f"Client {self.user} disconnected")
        return json.loads(line)

    def call(self, command, *arguments, succeeds=True, structured=True):
        self.child.stdin.write(" ".join([command, *arguments]) + "\n")
        self.child.stdin.flush()
        reply = self.receive()
        if (reply["code"] == "CPF0000") != succeeds:
            raise AssertionError(f"{self.user} {command} {arguments}: {str(reply)[:900]}")
        return reply


class Terminal(CommandSession):
    def __init__(self, user="qsecofr"):
        super().__init__(BIN, SOCKET, user, credentials(user))


def grant(admin, item, user, level, kind="*FILE"):
    spec = f"QSYS/{item}" if kind == "*LIB" else f"ORDAPP/{item}"
    admin.call("GRTOBJAUT", f"OBJ({spec})", f"OBJTYPE({kind})", f"USER({user.upper()})", f"AUT({level})")


def configure():
    output = subprocess.check_output([BIN / "l400-order-entry-demo", "--source-dir",
                                      "/opt/l400/examples/order_entry", "--with-search",
                                      "--with-report", "--with-forms", "--with-daily", "--install"],
                                     env=dict(os.environ, L400_RUNTIME_SOCKET=str(SOCKET)),
                                     timeout=180)
    setup = json.loads(output)
    check("installed native importer built ORDAPP with DDS, RPG, search and reporting",
          setup["status"] == "INSTALLED" and setup["with_report"] and setup["with_search"]
          and setup["with_forms"] and setup["display"] == "ORDAPP/ORDDSP"
          and setup["daily_program"] == "ORDAPP/DAYRUN")
    with closing(Terminal()) as admin:
        for user in USERS:
            with closing(Terminal(user)) as terminal:
                terminal.call("CALL", "PGM(ORDAPP/ORDRUN)", "PARM(DENIED C1 0 'TAPE:1')", succeeds=False)
                terminal.call("STRSQL", "SELECT * FROM ordapp.stock", succeeds=False)
                terminal.call("DSPOUTQ", "OUTQ(ORDAPP/ORDOUT)", succeeds=False)
                terminal.call("L400DSPDSP", "DSPF(ORDAPP/ORDDSP)", succeeds=False)
            result = subprocess.run(["cat", "/l400/ORDAPP/ORDRUN"], **credentials(user),
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            check(user + " denied ungranted CALL, SQL, queue and direct Linux reads",
                  result.returncode != 0 and b"Permission denied" in result.stderr and not result.stdout)
            grant(admin, "ORDAPP", user, "*USE", "*LIB")
            grant(admin, "ORDDSP", user, "*USE")
            for name in ["ORDRUN", "ORDPUT", "ORDAMT"]:
                grant(admin, name, user, "*USE", "*PGM")
            for name in ["CUSTOMER", "ARTICLES", "ORDHDR", "ORDLINE", "ORDMOVE", "STOCK"]:
                # SELECT FOR SHARE requires the row-lock privilege on the two master files.
                grant(admin, name, user, "*CHANGE")


def concurrent_orders():
    with (closing(Terminal()) as owner, closing(Terminal(USERS[0])) as one,
          closing(Terminal(USERS[1])) as two):
        jobs = [uuid.UUID(t.info["job_id"]).hex for t in (one, two)]
        actors = [one.info["uid"], two.info["uid"]]
        check("different UID and job per operator", min(actors) >= 1000 and len(set(actors)) == len(set(jobs)) == 2)
        query = "SELECT qty FROM ordapp.stock WHERE sku='TAPE'"
        check("both operators see the starting stock", all(rows(t, query) == [["100"]] for t in (one, two)))
        one.call("STRCMTCTL")
        one.call("L400DSPDSP", "DSPF(ORDAPP/ORDDSP)", succeeds=False)
        one.call("ROLLBACK")
        one.call("L400DSPDSP", "DSPF(ORDAPP/ORDDSP)")
        check("display admission preserves SQL ownership and requires an idle job", True)
        submit_pair(USERS, credentials, owner, check)
        check("both exact totals and stock survive either serialization",
              rows(owner, "SELECT oid,cid,rev,net FROM ordapp.ordhdr ORDER BY oid") ==
              [["RCP01","C1","1","0.70"], ["RCP02","C2","1","0.50"]] and rows(owner, query) == [["88"]]
              and rows(owner, "SELECT oid,delta,balance FROM ordapp.ordmove ORDER BY oid") in
              [[["RCP01","-7","93"],["RCP02","-5","88"]], [["RCP01","-7","88"],["RCP02","-5","95"]]])
        two.call("CALL", "PGM(ORDAPP/ORDRUN)", "PARM(RCP01 C1 0 'TAPE:7')", succeeds=False)
        check("duplicate business key refused with no new effects", rows(owner, query) == [["88"]])
        with closing(Terminal()) as native:
            found = native.call("CALL", "PGM(ORDAPP/FINDRUN)", "PARM(O C1 '' 10)")["message"]
            result, = [json.loads(line.split("ORDSEARCH_ROW ", 1)[1])
                       for line in found.splitlines() if "ORDSEARCH_ROW " in line]
            check("READE through the customer LF sees the order entered from DDS and SQL",
                  result == {"type": "O", "id": "RCP01", "cid": "C1", "rev": "1",
                             "net": "0.70", "lines": "1", "state": "OPEN"})
        interruptions(Terminal, USERS[0], owner, check)
        two.call("STRCMTCTL")
        two.call("STRSQL", "UPDATE ordapp.stock SET qty=1 WHERE sku='TAPE'")
        with closing(Terminal()) as admin:
            grant(admin, "STOCK", USERS[1], "*EXCLUDE")
        two.call("COMMIT", succeeds=False)
        with closing(Terminal(USERS[1])) as fresh:
            fresh.call("STRSQL", query, succeeds=False)
            fresh.call("DSPPFM", "FILE(ORDAPP/STOCK)", succeeds=False)
            fresh.call("CALL", "PGM(ORDAPP/ORDRUN)", "PARM(RCP03 C1 0 'TAPE:1')", succeeds=False)
        check("revocation discards the open debit and denies SQL, records and program in a new job",
              rows(owner, query) == [["88"]] and rows(owner, "SELECT count(*) FROM ordapp.ordhdr") == [["2"]])


def exercise(*, prior_review=False):
    from installed_operations_probe import exercise_values
    from installed_profile_probe import retry_enrollment
    retry_enrollment(runtime, Terminal, check, prior_review=prior_review)
    selective_save(runtime, Terminal, check)
    queue_saves(runtime, Terminal, check)
    file_saves(runtime, Terminal, check)
    from installed_restore_decision_probe import decisions
    decisions(runtime, Terminal, check)
    exercise_values(runtime, Terminal, credentials, check)
    exercise_jobs(runtime, SOCKET, check)
    exercise_messages(runtime, SOCKET, Terminal, check)
    with runtime():
        exercise_catalog(Terminal, check)
        development(SOCKET, check)
        service_bindings(Terminal, check)
        editing(Terminal, credentials, check)
        configure()
        concurrent_orders()
        with closing(Terminal()) as admin, closing(Terminal()) as app:
            number = plan_close(admin, app, check, create=False)
    with runtime(), closing(Terminal()) as admin, closing(Terminal()) as app:
        expected = finish_close(admin, app, number, check)
        with closing(Terminal(USERS[0])) as peer:
            peer.call("DSPSPLF", "SPLF(" + expected["outputs"][0]["NUMBER"] + ")", succeeds=False)
            peer.call("STRSQL", "SELECT * FROM ordapp.ordprint", succeeds=False)
            check("report content and recovery ledger stay private", True)
        receipt = daily(Terminal, USERS[1], check)
        export(Terminal, USERS[1], check, receipt)
    with runtime(), closing(Terminal()) as app:
        check("third database and service start retains the exact ledger and spool", snapshot(app) == expected)
        with closing(Terminal(USERS[1])) as peer:
            peer.call("STRSQL", "SELECT * FROM ordapp.stock", succeeds=False)
            check("revocation survives database and service restart", True)
    from installed_uid_probe import exercise as uid_transfer
    uid_transfer(runtime, Terminal, check)
    writer(runtime, Terminal, check, USERS[1], receipt)
    from installed_application_probe import exercise as application_restore

    @contextmanager
    def online():
        with runtime():
            yield Terminal

    application_restore(online, check)


if __name__ == "__main__":
    provision()
    exercise()
    print(json.dumps({"scope": "isolated installed userland with real local accounts", "checks": CHECKS,
                      "result": "PASS"}, sort_keys=True))
