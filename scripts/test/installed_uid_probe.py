"""A09. Transfer only the private grants of a re-enrolled test operator.

Never imported by installed software. Runs only after the isolated guest
probe's own disk, machine and network checks. No host or preexisting account
may be used as the source or destination of this operation.
"""
from contextlib import closing
from hashlib import sha256
import grp
import json
import os
from pathlib import Path
import pwd
import secrets
import subprocess
import uuid

from order_report_probe import records, rows

USER = "rstrdemo"
OLD, NEW = 42010, 42011
BASE = Path("/l400/.save-files")
PAIR = ("IDENTITY(*MAPUID)", f"MAPUSER({USER.upper()}:{OLD}:{NEW})")
CONFIRM = "CONFIRM(*YES)"


def degraded_guest(token):
    # A missing ZFS file alone must never admit a UID change. Require the
    # private orders overlay and the exact throwaway disk named by its ticket.
    return (str(uuid.UUID(token)) == token
            and Path("/sys/class/dmi/id/product_uuid").read_text().strip().lower() == token
            and Path("/sys/class/block/vda/serial").read_text().strip() == "d03" + token[:10]
            and Path("/opt/l400/profile").read_text().strip() == "artifact_profile=degraded"
            and Path("/run/probe/console-review").is_file()
            and Path("/run/probe/installed_degraded_probe.py").is_file()
            and not os.path.lexists("/etc/l400/catalog.zfs")
            and not os.path.lexists("/run/l400/loader-status"))


def disposable():
    isolated = (Path("/.dockerenv").is_file() and os.environ.get("L400_DISPOSABLE") == "installed-orders"
                and Path("/mnt/l400-test").is_mount())
    if not isolated and os.getppid() == 1 and "rdinit=/probe/init" in Path("/proc/cmdline").read_text().split():
        token, pool = Path("/run/probe/environment").read_text().split()
        if pool == "-":
            isolated = degraded_guest(token)
        else:
            isolated = (Path("/sys/class/dmi/id/product_uuid").read_text().strip().lower() == token
                        and Path("/etc/l400/catalog.zfs").read_text().split()[2] == pool)
    if (os.geteuid() != 0 or not isolated or Path("/run/l400/runtime.sock").exists()
            or set(os.listdir("/sys/class/net")) != {"lo"}
            or Path("/run/l400/boot-mode").read_text() != "installed\n"):
        raise RuntimeError("UID transfer requires the offline throwaway guest")


def enroll(uid):
    disposable()
    if (any(a.pw_name == USER or a.pw_uid in (OLD, NEW) for a in pwd.getpwall())
            or any(g.gr_name == USER or g.gr_gid in (OLD, NEW) for g in grp.getgrall())):
        raise RuntimeError("Synthetic identity unavailable")
    subprocess.run(["adduser", "-D", "-H", "-s", "/usr/local/bin/l400-session",
                    "-u", str(uid), USER], check=True)
    account = pwd.getpwnam(USER)
    if account.pw_uid != uid or account.pw_gid != uid or grp.getgrgid(uid).gr_name != USER:
        raise RuntimeError("Expected a dedicated private group")
    subprocess.run(["addgroup", USER, "l400users"], check=True)
    return account


def activate(account):
    disposable()
    if account != pwd.getpwnam(USER) or account.pw_uid not in (OLD, NEW):
        raise RuntimeError("Synthetic account changed")
    subprocess.run(["/bin/busybox", "chpasswd", "-c", "sha512"],
                   input=f"{USER}:{secrets.token_hex(24)}\n".encode(), check=True)


def exercise(runtime, terminal, check):
    previous = enroll(OLD)
    activate(previous)
    lib = "LIB(UIDLIB)"
    pf = ["OBJ(UIDLIB/DEBITS)", "OBJTYPE(*FILE)"]
    lf = ["OBJ(UIDLIB/BYPRICE)", "OBJTYPE(*FILE)"]
    area = ["OBJ(QGPL/UIDVALUE)", "OBJTYPE(*DTAARA)"]
    field = "DTAARA(QGPL/UIDVALUE)"
    queue = ["OBJ(QGPL/UIDQUEUE)", "OBJTYPE(*DTAQ)"]
    fifo = "DTAQ(QGPL/UIDQUEUE)"
    query = "SELECT k,price FROM uidlib.debits ORDER BY k"

    def save(admin, name, target):
        savf = f"SAVF({name})"
        item, = records(admin, "SAVLIB" if target == [lib] else "SAVOBJ", *target, savf)
        return [savf, f"SHA256({item['SHA256']})"]

    with runtime(), closing(terminal()) as admin:
        admin.call("CRTLIB", lib)
        admin.call("GRTOBJAUT", "OBJ(QSYS/UIDLIB)", "OBJTYPE(*LIB)", "USER(*PUBLIC)", "AUT(*USE)")
        check("the provisioned general library is private for selective saves",
              Path("/l400/QGPL").stat().st_mode & 0o777 == 0o700)
        admin.call("CRTDTAARA", field, "TYPE(*DEC)", "LEN(16 2)", "VALUE(31.40)")
        with closing(terminal()) as writer:
            writer.call("CRTPF", "FILE(UIDLIB/DEBITS)", "FIELDS(K:INT,PRICE:DEC:16:2)", "KEY(K)", "UNIQUE(*YES)")
            writer.call("STRSQL", "INSERT INTO uidlib.debits(k,price) VALUES(3,31.40)")
        admin.call("CRTDTAQ", fifo)
        admin.call("SNDDTAQ", fifo, "DATAHEX(00ff80)")
        for obj in [pf, area, queue]:
            admin.call("GRTOBJAUT", *obj, "USER(*PUBLIC)", "AUT(*EXCLUDE)")
            admin.call("GRTOBJAUT", *obj, "USER(RSTRDEMO)", "AUT(*USE)")
        area_save = save(admin, "UIDAREA", area)
        queue_save = save(admin, "UIDQUEUE", queue)
        one = save(admin, "UIDPF", pf)
        admin.call("GRTOBJAUT", *pf, "USER(RSTRDEMO)", "AUT(*ALL)")
        excessive = save(admin, "UIDALL", pf)
        admin.call("GRTOBJAUT", *pf, "USER(RSTRDEMO)", "AUT(*CHANGE)")
        admin.call("CRTLF", "FILE(UIDLIB/BYPRICE)", "SRCFILE(UIDLIB/DEBITS)", "KEY(PRICE)")
        admin.call("GRTOBJAUT", *lf, "USER(*PUBLIC)", "AUT(*EXCLUDE)")
        admin.call("GRTOBJAUT", *lf, "USER(RSTRDEMO)", "AUT(*USE)")
        library = save(admin, "UIDLIB", [lib])
        with closing(terminal(USER)) as peer:
            check("the old UID reads the original data area and physical file",
                  peer.info["uid"] == OLD and rows(peer, query) == [["3", "31.40"]]
                  and peer.call("RTVDTAARA", field)["message"] == "31.40")
        admin.call("DSPSAVF", *library, *PAIR, succeeds=False)
        for obj in (lf, pf, area, queue):
            admin.call("DLTOBJ", *obj, CONFIRM)

    # The guest has no runtime or active users. Remove only the no-home
    # fixture created above. Neither enrollment touches the operator profiles.
    disposable()
    if previous != pwd.getpwnam(USER) or pwd.getpwuid(OLD).pw_name != USER:
        raise RuntimeError("Synthetic account changed")
    subprocess.run(["/bin/busybox", "deluser", USER], check=True)
    current = enroll(NEW)
    with runtime(), closing(terminal()) as admin:
        admin.call("DSPSAVF", *library, *PAIR, succeeds=False)
        admin.call("RSTOBJ", *area, *area_save, *PAIR, CONFIRM, succeeds=False)
        admin.call("RSTOBJ", *queue, *queue_save, *PAIR, CONFIRM, succeeds=False)
        check("a locked replacement profile cannot receive even a private read grant",
              not list(BASE.glob(".mapuid-*")))
    activate(current)
    with runtime(), closing(terminal()) as admin, closing(terminal(USER)) as peer:
        peer.call("RSTOBJ", *area, *area_save, *PAIR, CONFIRM, succeeds=False)
        admin.call("DSPSAVF", *excessive, *PAIR, succeeds=False)
        admin.call("DSPSAVF", *library, PAIR[0], f"MAPUSER(OPERONE:{OLD}:{NEW})", succeeds=False)
        admin.call("RSTLIB", lib, *library, "IDENTITY(*REVALIDATE)", CONFIRM, succeeds=False)
        admin.call("RSTOBJ", *area, *area_save, *PAIR, succeeds=False)
        for archived in [one, library, area_save, queue_save]:
            admin.call("DSPSAVF", *archived, succeeds=False)
            preview = admin.call("DSPSAVF", *archived, *PAIR)
            assert preview["tables"][1]["rows"] == [[USER.upper(), str(OLD), str(NEW)]]
        check("preview rejects other users, administrative grants and implicit UID transfer",
              not list(BASE.glob(".mapuid-*")))
        admin.call("RSTOBJ", *area, *area_save, *PAIR, CONFIRM)
        admin.call("RSTOBJ", *pf, *one, *PAIR, CONFIRM)
        admin.call("RSTOBJ", *queue, *queue_save, *PAIR, CONFIRM)
        peer.call("SNDDTAQ", fifo, "DATAHEX(61)", succeeds=False)
        check("a mapped queue grant retains visibility without write authority",
              records(peer, "DSPDTAQ", fifo)[0]["COUNT"] == "1")
        peer.call("STRSQL", "UPDATE uidlib.debits SET price=0", succeeds=False)
        check("a mapped private read grant never gains SQL write authority",
              peer.info["uid"] == NEW and peer.call("RTVDTAARA", field)["message"] == "31.40"
              and rows(peer, query) == [["3", "31.40"]])
    with runtime(), closing(terminal()) as admin:
        admin.call("DLTOBJ", *pf, CONFIRM)
        admin.call("RSTLIB", lib, *library, *PAIR, CONFIRM)
        admin.call("CHKOBJINT", *pf)
        admin.call("CHKOBJINT", *lf)
        with closing(terminal(USER)) as peer, closing(terminal("opertwo")) as denied:
            peer.call("STRSQL", "UPDATE uidlib.debits SET price=31.41 WHERE k=3")
            denied.call("STRSQL", query, succeeds=False)
            denied.call("RTVDTAARA", field, succeeds=False)
            denied.call("DSPDTAQ", fifo, succeeds=False)
            refused = peer.call("RCVDTAQ", fifo, "RCVFMT(*HEX)", succeeds=False)
            check("the original binary queue entry survives a private UID transfer and restart",
                  refused["code"] == "CPF2204" and records(peer, "DSPDTAQ", fifo)[0]["COUNT"] == "1"
                  and records(admin, "RCVDTAQ", fifo, "RCVFMT(*HEX)")[0]["DATA_HEX"] == "00ff80")
            check("the mapped library retains PF and LF dependencies, change grants and public exclusion",
                  rows(peer, "SELECT price FROM uidlib.byprice") == [["31.41"]])
        events = []
        for p in BASE.glob(".mapuid-*"):
            before, after = map(json.loads, p.read_bytes().splitlines())
            assert after == {"event": "RESTORED"} and before["event"] == "AUTHORIZED"
            assert before["uid"] == 0 and before["actor"] == "QSECOFR" and before["job"]
            assert (before["profile"], before["from"], before["to"]) == (USER.upper(), OLD, NEW)
            assert p.stat().st_mode & 0o777 == 0o600
            assert sha256((BASE / (before["save"] + ".savf")).read_bytes()).hexdigest() == before["sha256"]
            events.append(before["save"])
        check("private UID transfer receipts bind the original archive, operator and resulting grant",
              sorted(events) == ["UIDAREA", "UIDLIB", "UIDPF", "UIDQUEUE"])
