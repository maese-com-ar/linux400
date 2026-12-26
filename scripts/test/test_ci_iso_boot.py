#!/usr/bin/env python3
"""Verify default live boot and real QSECOFR sign-on in an offline guest.

Uses a newly built local ISO, ordinary firmware and disposable EFI variables.
TCG is the default, KVM is opt-in. No host disk or network is attached.
Use test_ci_iso_install.py separately to verify installation and persistence.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shutil
import subprocess
import time


BRAND = "Waimanu Linux"
LEGACY_BRAND = "Linux/400"
RC18 = "0be8d35fa85ec0d3b7a2bfa0f52511b8db216c21"
# Only these reviewed revisions produced qualification records with the old titles.
LEGACY_MEDIA = frozenset((
    RC18,
    "1697668249c3d2f59d1e8682626c324e5a2b8f88",  # private preview
    "42d5eb1eb1038e1e7faa6001a343846d652bedb2",  # published alpha
    "79d83a813c88b03a46d2903e59a1a8c920cb2f07",  # identical source snapshot
))
CSI = re.compile(r"\x1b\[([0-?]*)([ -/]*)([@-~])")
ESC = re.compile(r"\x1b(?:\](?:[^\x07\x1b]|\x1b(?!\\))*(?:\x07|\x1b\\)|[()][A-Z0-9]|[=>78])")


class ScreenBuffer:
    """Keep the terminal state across PTY reads, including a split escape."""
    def __init__(self):
        self.cells = [[" "] * 240 for _ in range(100)]
        self.row = self.column = 0
        self.saved = (0, 0)
        self.pending = ""
        self.last_graphic = None
        self.insert = False

    def text(self):
        return "\n".join("".join(line).rstrip() for line in self.cells)


def visible_text(serial, state=None):
    """Reconstruct positioned character cells, including incremental TUI redraws.

    Removing ANSI alone loses characters deliberately reused from the previous
    frame. This bounded screen is for the observed 80/132-column CI consoles;
    colors/cursor visibility have no effect on the evidence being checked.
    """
    if state is None:
        state = ScreenBuffer()
    serial = state.pending + serial
    cells, row, column, saved = state.cells, state.row, state.column, state.saved
    rows, columns = len(cells), len(cells[0])
    index = 0
    while index < len(serial):
        char = serial[index]
        if char == "\x1b":
            match = CSI.match(serial, index)
            if match:
                raw, _, operation = match.groups()
                numbers = [int(v) if v.isdigit() else 0 for v in raw.lstrip("?").split(";")]
                number = numbers[0] or 1
                if operation in "Hf":
                    row = min(rows-1, number-1)
                    column = min(columns-1, (numbers[1] or 1)-1 if len(numbers)>1 else 0)
                elif operation == "G":
                    column = min(columns-1, number-1)
                elif operation == "d":
                    row = min(rows-1, number-1)
                elif operation in "ABCD":
                    row = max(0,min(rows-1,row + (number if operation=="B" else -number if operation=="A" else 0)))
                    column = max(0,min(columns-1,column + (number if operation=="C" else -number if operation=="D" else 0)))
                elif operation == "J":
                    mode = numbers[0]
                    if mode in (2,3):
                        cells = [[" "] * columns for _ in range(rows)]
                    elif mode == 0:
                        cells[row][column:] = [" "]*(columns-column)
                        for line in range(row+1,rows):
                            cells[line] = [" "]*columns
                    elif mode == 1:
                        for line in range(row):
                            cells[line] = [" "]*columns
                        cells[row][:column+1] = [" "]*(column+1)
                elif operation == "K":
                    mode = numbers[0]
                    begin,end = (0,columns) if mode==2 else (0,column+1) if mode==1 else (column,columns)
                    cells[row][begin:end] = [" "]*(end-begin)
                elif operation in ("X", "P", "@", "b"):
                    # A curses client can update a label by inserting,
                    # deleting, erasing or repeating just a few cells.
                    # Bound even a large repeat count to the current row.
                    count = min(number, columns-column)
                    if operation == "P":
                        cells[row][column:] = cells[row][column+count:] + [" "]*count
                    elif operation == "@":
                        cells[row][column:] = [" "]*count + cells[row][column:columns-count]
                    elif operation == "X":
                        cells[row][column:column+count] = [" "]*count
                    elif state.last_graphic is not None:
                        if state.insert:
                            cells[row][column+count:] = cells[row][column:columns-count]
                        cells[row][column:column+count] = [state.last_graphic]*count
                        column = min(columns-1, column+count)
                elif operation in "hl" and raw == "4":
                    state.insert = operation == "h"
                elif operation == "s":
                    saved=(row,column)
                elif operation == "u":
                    row,column=saved
                elif operation == "h" and raw == "?1049":
                    cells = [[" "] * columns for _ in range(rows)]
                    row=column=0
                    state.insert, state.last_graphic = False, None
                index = match.end()
                continue
            match = ESC.match(serial, index)
            if match:
                if match.group()=="\x1b7":
                    saved=(row,column)
                elif match.group()=="\x1b8":
                    row,column=saved
                index = match.end()
                continue
            # A split escape sequence will be parsed on the next serial read.
            if index+1==len(serial) or serial[index+1] in "[]()":
                break
        elif char == "\r":
            column=0
        elif char == "\n":
            row=min(rows-1,row+1)
        elif char == "\b":
            column=max(0,column-1)
        elif char == "\t":
            column=min(columns-1,((column//8)+1)*8)
        elif char.isprintable():
            if state.insert:
                cells[row][column+1:] = cells[row][column:columns-1]
            cells[row][column]=char
            state.last_graphic = char
            column=min(columns-1,column+1)
        index += 1
    state.cells, state.row, state.column, state.saved = cells, row, column, saved
    state.pending = serial[index:]
    if len(state.pending) > 8192:
        raise ValueError("Oversized incomplete terminal control sequence")
    return state.text()


def release_brand(commit):
    return LEGACY_BRAND if commit in LEGACY_MEDIA else BRAND


def stage_visible(serial, stage, *, brand=BRAND):
    return form_visible(visible_text(serial), stage, brand=brand)


def form_visible(text, stage, *, brand=BRAND):
    # The earlier sign-on title was unbranded. It is also a substring of the new title.
    title = f"{BRAND} Sign On"
    if stage == "sign-on" and brand == LEGACY_BRAND:
        if title in text:
            return False
        title = "Sign On"
    required = {"sign-on": (title, "Password", "Enter=Sign on"),
                "menu": (f"{brand} Main Menu", "Selection or command")}[stage]
    return all(part in text for part in required)


def guest_arguments(iso, firmware, variables, qemu_data_dir=None, *, accel="tcg"):
    if accel not in ("tcg", "kvm") or any("," in str(p) for p in (iso.resolve(), firmware, variables)):
        raise ValueError("Unexpected accelerator or ambiguous guest disk path")
    arguments = ["qemu-system-x86_64", "-accel", accel, "-m", "2048", "-smp", "2",
                 "-machine", "q35", "-nic", "none", "-monitor", "none",
                 "-drive", f"if=pflash,format=raw,readonly=on,file={firmware}",
                 "-drive", f"if=pflash,format=raw,file={variables}",
                 "-drive", f"if=ide,media=cdrom,format=raw,readonly=on,file={iso.resolve()}",
                 "-boot", "order=d", "-serial", "stdio", "-display", "none", "-no-reboot"]
    if accel == "kvm":
        arguments += ["-cpu", "host"]
    if qemu_data_dir is not None:
        arguments += ["-L", str(qemu_data_dir.resolve())]
    return arguments


MAX_SERIAL = 2 * 1024 * 1024
LOGIN = ("sign-on", "menu")
DEMO_SUBMIT = "SBMJOB CMD(CALL PGM(QGPL/BATCHPG)) JOB(DBDEMO)"
DEMO = ("demo-menu", *LOGIN, "submitted", "menu-after-submit", "active-job",
        "completed-job", "native-postgres-log", "list-after-log", "menu-before-data", "postgres-result")


def observes(label, screen, facts, *, brand=BRAND):
    """Match only visible cells. Bind the detail and log to the single submitted job."""
    if label == "demo-menu":
        return f"{brand} Live PostgreSQL demo" in screen
    if label in LOGIN or label in ("menu-after-submit", "menu-before-data"):
        return form_visible(screen, "sign-on" if label == "sign-on" else "menu", brand=brand)
    if label == "submitted":
        # The status bar can repeat the same submission confirmation.
        numbers = set(re.findall(r"\bCPF0000 Job ([1-9][0-9]*) submitted durably\b", screen))
        if len(numbers) != 1 or f"CMD: {DEMO_SUBMIT}" not in screen:
            return False
        facts["job_number"] = int(numbers.pop())
        return True
    number = facts["job_number"]
    if label == "active-job":
        # The active list uses six columns for the number. Keep accepting
        # earlier unpadded receipts, but reject partial or excessive padding.
        identifier = rf"(?:{number}|{number:06d})"
        return ("Work with Active Jobs" in screen
                and re.search(rf"(?<!\S){identifier}[ \t]+DBDEMO[ \t]+QSECOFR[ \t]+ACTIVE[ \t]+QBATCH\b", screen) is not None)
    if label in ("completed-job", "native-postgres-log"):
        if not re.search(rf"\bWRKJOB Number {number}\b", screen):
            return False
        if label == "completed-job":
            fields = {"Number": number, "Name": "DBDEMO", "User": "QSECOFR", "State": "Completed"}
            if "Tab: Detail" not in screen or screen.count("Worker PID") != 1 or not all(
                    re.search(rf"\b{key}[ \t]*:[ \t]*{value}\b", screen) for key, value in fields.items()):
                return False
            match = re.search(r"\bWorker PID[ \t]*:[ \t]*([1-9][0-9]*)\b", screen)
            if match:
                facts["worker_pid"] = int(match[1])
            return bool(match)
        match = re.search(r"\bLIVE-DEMO-NATIVE uid=([1-9][0-9]*) pid=([1-9][0-9]*) nnp=1 groups=0\b", screen)
        # This job calls BATCHPG directly. Its getpid() must agree with
        # the primary process retained by the scheduler for this job number.
        if (not match or int(match[2]) != facts.get("worker_pid") or "Tab: Log" not in screen
                or screen.count("LIVE-DEMO-NATIVE") != 1
                or not re.search(r"\bCPF0000 Program completed: QGPL/BATCHPG(?=[\s│]|$)", screen)
                or not re.search(r"\bLIVE-DEMO-POSTGRES-OK\b", screen)):
            return False
        facts.update(native_worker_uid=int(match[1]), native_worker_pid=int(match[2]),
                     native_no_new_privs=True, native_supplementary_groups=0)
        return True
    if label == "list-after-log":
        return "Work with Active Jobs" in screen
    if label == "postgres-result":
        return ("DSPPFM" in screen and "File: QGPL/BATCHDB MBR(PF_MEMBER) Count(1)" in screen
                and re.search(r"\bRRN +ID +VALUE\b[^\n]*\n[│ ]*1 +1 +42\b", screen) is not None)
    raise ValueError(f"Unknown live observation {label}")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def replay(work, evidence):
    """Recompute every screen and observed identifier from ordered serial byte offsets."""
    brand = release_brand(evidence.get("source_commit"))
    labels = DEMO if evidence["postgres_demo"] else LOGIN
    serial = work / "live.log"
    offsets = evidence["offsets"]
    if (serial.is_symlink() or not serial.is_file() or serial.stat().st_size > MAX_SERIAL
            or digest(serial) != evidence["log_sha256"]
            or len(offsets) != len(labels) or offsets[-1] != serial.stat().st_size
            or evidence["checks"] != ["observed actual guest " + label for label in labels]):
        raise ValueError("Inconsistent live serial evidence")
    data = serial.read_bytes()
    facts, start = {}, 0
    for label, offset in zip(labels, offsets, strict=True):
        if type(offset) is not int or not start < offset <= len(data):
            raise ValueError("Invalid live serial offset")
        screen = visible_text(data[:offset].decode("utf-8", errors="replace"))
        snapshot = work / (label + ".txt")
        if (snapshot.is_symlink() or not snapshot.is_file() or snapshot.stat().st_size > MAX_SERIAL
                or snapshot.read_bytes() != screen.encode("utf-8") or not observes(label, screen, facts, brand=brand)):
            raise ValueError(f"Cannot reproduce live observation {label}")
        start = offset
    for key, value in facts.items():
        if type(evidence[key]) is not type(value) or evidence[key] != value:
            raise ValueError(f"Inconsistent observed {key}")
    return facts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--accel", choices=("kvm", "tcg"), default="tcg")
    parser.add_argument("--iso-sha256", help="Expected digest from the build")
    parser.add_argument("--source-commit", help="Full revision from the same media record")
    parser.add_argument("--postgres-demo", action="store_true", help="Select explicit ephemeral live demo and verify actual batch/SQL UI")
    parser.add_argument("--firmware-dir", type=Path, default=Path(os.environ.get("L400_OVMF_DIR", "/usr/share/OVMF")), help="Directory of ordinary OVMF_CODE_4M.fd and OVMF_VARS_4M.fd")
    parser.add_argument("--qemu-data-dir", type=Path, help="Optional user-extracted QEMU/SeaBIOS ROM directory")
    args = parser.parse_args()
    if (args.iso_sha256 is None) != (args.source_commit is None):
        parser.error("Provide the ISO SHA-256 and source commit together")
    if args.source_commit is not None and not re.fullmatch("[0-9a-f]{40}", args.source_commit):
        parser.error("Expected the full commit hash")
    qemu = shutil.which("qemu-system-x86_64")
    if not qemu:
        raise RuntimeError("qemu-system-x86_64 is required")
    firmware = args.firmware_dir.resolve() / "OVMF_CODE_4M.fd"
    template = args.firmware_dir.resolve() / "OVMF_VARS_4M.fd"
    if not firmware.is_file() or not template.is_file() or not args.iso.is_file():
        raise RuntimeError("Built ISO and ordinary OVMF firmware must exist")
    if args.qemu_data_dir is not None and not args.qemu_data_dir.is_dir():
        raise RuntimeError("QEMU data directory must exist")
    iso_digest = digest(args.iso)
    if args.iso_sha256 is not None and iso_digest != args.iso_sha256:
        parser.error("ISO SHA-256 differs from the expected digest")
    if args.iso.is_symlink():
        parser.error("Expected an ordinary ISO")
    # No removal/reuse of someone else's evidence, guest state or disk.
    args.work_dir.mkdir(parents=True, exist_ok=False)
    work = args.work_dir.resolve()
    variables = work / "OVMF_VARS.fd"
    shutil.copyfile(template, variables)
    arguments = guest_arguments(args.iso, firmware, variables, args.qemu_data_dir, accel=args.accel)
    evidence = {"scope": "actual default live TUI and sign-on only; no installation/persistence/full/gate acceptance",
                "iso_sha256": iso_digest, "source_commit": args.source_commit or os.environ.get("GITHUB_SHA", "local"),
                "pinned": args.iso_sha256 is not None, "accel": args.accel,
                "qemu_sha256": digest(Path(qemu)), "firmware_sha256": digest(firmware),
                "vars_template_sha256": digest(template),
                "qemu_version": subprocess.check_output(["qemu-system-x86_64", "--version"], text=True).splitlines()[0],
                "arguments": arguments, "checks": [], "offsets": [], "status": "in_progress"}
    evidence['postgres_demo'] = args.postgres_demo
    process = None
    serial = bytearray()
    screen, facts = "", {}

    try:
        process = subprocess.Popen(arguments, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, bufsize=0)
        with (work / "live.log").open("wb") as log:
            def wait_for(label, timeout=360, refresh=False):
                nonlocal screen
                deadline = time.monotonic()+timeout
                next_refresh = time.monotonic()+1
                while not observes(label, screen, facts):
                    if args.postgres_demo and b'RuntimeError: Demo startup failed' in serial:
                        raise RuntimeError('Guest demo startup failed; first cause preserved in serial evidence')
                    if refresh and time.monotonic() >= next_refresh:
                        send(b"\x1b[15~")  # F5: query actual observed state; never resubmit.
                        next_refresh = time.monotonic()+1
                    if time.monotonic() >= deadline:
                        raise TimeoutError(f"Actual guest {label} did not appear before deadline")
                    if select.select([process.stdout], [], [], .2)[0]:
                        data = os.read(process.stdout.fileno(), 65536)
                        if not data:
                            raise RuntimeError(f"Guest exited before {label}: {process.poll()}")
                        log.write(data)
                        log.flush()
                        serial.extend(data)
                        if len(serial) > MAX_SERIAL:
                            raise RuntimeError("Serial evidence exceeds 2MiB bound")
                        screen = visible_text(serial.decode("utf-8", errors="replace"))
                evidence["offsets"].append(len(serial))
                evidence["checks"].append("observed actual guest " + label)
                (work / (label + ".txt")).write_bytes(screen.encode("utf-8"))
                print(f"::notice title=Offline ISO live boot::{label} observed in offline {args.accel.upper()} guest", flush=True)

            def send(data):
                process.stdin.write(data)
                process.stdin.flush()

            if args.postgres_demo:
                evidence['scope'] = 'actual ISO opt-in live authenticated PostgreSQL batch; ephemeral dev/degraded; no installation/reboot/full/gate acceptance'
                wait_for('demo-menu', 60)
                send(b'd')
            wait_for('sign-on', 600 if args.postgres_demo else 360)
            send(b"QSECOFR\tl400\r")  # Public live defaults only.
            wait_for('menu')
            if args.postgres_demo:
                send(DEMO_SUBMIT.encode("ascii") + b"\r")
                wait_for('submitted', 60)
                send(b'\x1b[24~')  # F12 back to main menu.
                wait_for('menu-after-submit', 15)
                send(b'WRKACTJOB\r')
                wait_for('active-job', 15, refresh=True)
                send(b'8\r')  # Select the only row. F5 refreshes that number without resubmitting.
                wait_for('completed-job', 45, refresh=True)
                send(b'\x1b[23~\x1b[23~')  # F11 twice: Detail -> Wait -> Log (DSPJOBLOG).
                wait_for('native-postgres-log', 30)
                send(b'\x1bOR')  # F3 returns to WRKACTJOB.
                wait_for('list-after-log', 15)
                send(b'\x1b[24~')
                wait_for('menu-before-data', 15)
                send(b'DSPPFM FILE(QGPL/BATCHDB)\r')
                wait_for('postgres-result', 30)
        if (digest(args.iso) != iso_digest or digest(firmware) != evidence["firmware_sha256"]
                or digest(template) != evidence["vars_template_sha256"] or digest(Path(qemu)) != evidence["qemu_sha256"]):
            raise RuntimeError("Changed live test inputs")
        evidence["log_sha256"] = digest(work / "live.log")
        evidence.update(facts)
        replay(work, evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = str(error)
        tail = serial[-4000:].decode("utf-8", errors="replace").replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::notice title=Offline guest serial tail::{tail}", flush=True)
        raise
    finally:
        if process is not None and process.poll() is None:
            # Terminate only this disposable VM; never signal host jobs/services.
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=10)
        (work / "summary.json").write_text(json.dumps(evidence, indent=2) + "\n")
        print(json.dumps(evidence, indent=2), flush=True)


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        detail = str(error).replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::error title=Offline ISO live boot failed::{detail[:2048]}", flush=True)
        raise
