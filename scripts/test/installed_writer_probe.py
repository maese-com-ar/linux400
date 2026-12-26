"""Exercise a private synthetic writer on the real daily spool in an isolated test guest."""
from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import stat

from order_report_probe import records

ROOT = Path("/l400")
OUTPUT = ROOT / ".spool/synthetic-output"
WRITER = "WTR(DAYPRINT)"
DEST = "DEST(TESTPRINT)"
QUEUE = "OUTQ(ORDAPP/DAYFILE)"


@contextmanager
def synthetic():
    # The kernel profile mounts its private ZFS catalog on each startup.
    # Never ship this marker, create it on the host or accept an existing one.
    container = os.environ.get("L400_DISPOSABLE") == "installed-orders" and Path("/.dockerenv").is_file()
    snapshot = os.getppid() == 1 and "rdinit=/probe/init" in Path("/proc/cmdline").read_text().split()
    if (os.geteuid() != 0 or not (container or snapshot) or set(os.listdir("/sys/class/net")) != {"lo"}
            or ROOT.is_symlink() or ROOT.stat().st_uid != 0 or not (ROOT / ".spool").is_dir()):
        raise RuntimeError("Requires isolated installed test catalog")
    marker = ROOT / ".synthetic-spool-fixture"
    fd = os.open(marker, os.O_CREAT | os.O_EXCL | os.O_WRONLY | os.O_NOFOLLOW, 0o600)
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(b"linux400-test-only")
        yield
    finally:
        marker.unlink()


def row(session, command, *fields):
    result, = records(session, command, *fields)
    return result


def spooled_file(session, number):
    return row(session, "DSPSPLF", f"SPLF({number})")


def exercise(runtime, terminal, check, other, number):
    with runtime(), closing(terminal()) as owner, closing(terminal(other)) as peer:
        report = spooled_file(owner, number)
        owner.call("L400CRTWTR", QUEUE, WRITER, DEST, succeeds=False)
        check("installed writer refuses dispatch configuration without a private test marker",
              report["STATE"] == "Ready" and not os.path.lexists(OUTPUT))
        with synthetic():
            peer.call("L400CRTWTR", QUEUE, WRITER, DEST, succeeds=False)
            definition = row(owner, "L400CRTWTR", QUEUE, WRITER, DEST)
            peer.call("L400RUNWTR", WRITER, succeeds=False)
            owner.call("HLDOUTQ", QUEUE)
            owner.call("L400RUNWTR", WRITER)
            check("held daily output queue and excluded operator cause no writer effect",
                  definition["STATE"] == "Stopped" and not os.path.lexists(OUTPUT)
                  and spooled_file(owner, number) == report)
            owner.call("RLSOUTQ", QUEUE)
            owner.call("L400RUNWTR", WRITER)
            effect, = OUTPUT.iterdir()
            info = effect.lstat()
            payload = effect.read_bytes()
            data = json.loads(payload)
            receipt = data["receipt"]
            claim = receipt["claim"]
            check("private writer receipt binds both PRTF pages to the exact spool and actor",
                  stat.S_ISREG(info.st_mode) and stat.S_IMODE(info.st_mode) == 0o600
                  and info.st_nlink == 1 and info.st_uid == 0 and receipt["writer"] == "DAYPRINT"
                  and data["actor"]["profile"] == owner.info["profile"]
                  and data["actor"]["uid"] == owner.info["uid"]
                  and data["content"] == report["CONTENT"] and claim["spool"] == int(number)
                  and claim["destination"] == {"Synthetic": {"name": "TESTPRINT"}}
                  and claim["digest"] == report["SHA256"] == hashlib.sha256(data["content"].encode()).hexdigest()
                  and effect.name == f"{claim['number']}.json" and spooled_file(owner, number)["STATE"] == "Delivered")
            owner.call("L400RUNWTR", WRITER)
            check("idle writer does not replay a delivered daily report",
                  list(OUTPUT.iterdir()) == [effect] and effect.read_bytes() == payload)
            extra = row(owner, "L400SPOOL", QUEUE, "KEY(uncertain)", "NAME(UNKNOWN)", "TEXT('test receipt')")
            pending = extra["NUMBER"]
            owner.call("CHGSPLFA", f"SPLF({pending})", "RTNDAYS(1)")
            # A reserved name with unrelated contents must never be overwritten
            # or accepted as a delivery receipt, even after a service restart.
            occupied = OUTPUT / f"{claim['number'] + 1}.json"
            with os.fdopen(os.open(occupied, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "wb") as stream:
                stream.write(payload)
            owner.call("L400RUNWTR", WRITER, succeeds=False)
            interrupted = row(owner, "L400DSPWTR", WRITER)
            check("conflicting receipt interrupts dispatch without overwriting earlier pages",
                  interrupted["STATE"] == "Interrupted" and interrupted["SPLF"] == pending
                  and spooled_file(owner, pending)["STATE"] == "Interrupted" and occupied.read_bytes() == payload)
    with runtime(), synthetic(), closing(terminal()) as owner, closing(terminal(other)) as peer:
        owner.call("L400RUNWTR", WRITER, succeeds=False)
        owner.call("L400RECONWTR", WRITER, "ACTION(DELIVERED)", "CONFIRM(*YES)", succeeds=False)
        peer.call("L400RECONWTR", WRITER, "ACTION(CANCEL)", "CONFIRM(*YES)", succeeds=False)
        owner.call("L400RECONWTR", WRITER, "ACTION(CANCEL)", succeeds=False)
        check("restart preserves interrupted claim and rejects a different delivery or unconfirmed action",
              row(owner, "L400DSPWTR", WRITER) == interrupted and spooled_file(owner, number)["STATE"] == "Delivered")
        owner.call("L400RECONWTR", WRITER, "ACTION(CANCEL)", "CONFIRM(*YES)")
        owner.call("L400RUNWTR", WRITER)
        owner.call("DLTSPLF", f"SPLF({pending})", "CONFIRM(*YES)", succeeds=False)
        retained = spooled_file(owner, pending)
        check("explicit reconciliation retains protected output without a second delivery",
              retained["STATE"] == "Retained" and retained["CONTENT"] == "test receipt"
              and row(owner, "L400DSPWTR", WRITER)["STATE"] == "Stopped"
              and set(OUTPUT.iterdir()) == {effect, occupied}
              and occupied.read_bytes() == effect.read_bytes() == payload)
