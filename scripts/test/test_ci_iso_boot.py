#!/usr/bin/env python3
"""Verify default live boot and real QSECOFR sign-on in an offline TCG guest.

Uses a newly built local ISO, ordinary firmware and disposable EFI variables.
No KVM/host disks, artifact downloads, credential changes or full certification.
This does not certify installation or persistence. The historical install test
expects a root shell, while current images enter QSECOFR's TUI instead.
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


CSI = re.compile(r"\x1b\[([0-?]*)([ -/]*)([@-~])")
ESC = re.compile(r"\x1b(?:\](?:[^\x07\x1b]|\x1b(?!\\))*(?:\x07|\x1b\\)|[()][A-Z0-9]|[=>78])")


class ScreenBuffer:
    """Keep the terminal state across PTY reads, including a split escape."""
    def __init__(self):
        self.cells = [[" "] * 240 for _ in range(100)]
        self.row = self.column = 0
        self.saved = (0, 0)
        self.pending = ""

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
                elif operation == "s":
                    saved=(row,column)
                elif operation == "u":
                    row,column=saved
                elif operation == "h" and raw == "?1049":
                    cells = [[" "] * columns for _ in range(rows)]
                    row=column=0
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
            cells[row][column]=char
            column=min(columns-1,column+1)
        index += 1
    state.cells, state.row, state.column, state.saved = cells, row, column, saved
    state.pending = serial[index:]
    if len(state.pending) > 8192:
        raise ValueError("Oversized incomplete terminal control sequence")
    return state.text()


def stage_visible(serial, stage):
    text = visible_text(serial)
    required = {"sign-on": ("Sign On", "Password", "Enter=Sign on"),
                "menu": ("Linux/400 Main Menu", "Selection or command")}[stage]
    return all(part in text for part in required)


def guest_arguments(iso, firmware, variables, qemu_data_dir=None):
    arguments = ["qemu-system-x86_64", "-accel", "tcg", "-m", "2048", "-smp", "2",
                 "-machine", "q35", "-nic", "none", "-monitor", "none",
                 "-drive", f"if=pflash,format=raw,readonly=on,file={firmware}",
                 "-drive", f"if=pflash,format=raw,file={variables}",
                 "-drive", f"if=ide,media=cdrom,format=raw,readonly=on,file={iso.resolve()}",
                 "-boot", "order=d", "-serial", "stdio", "-display", "none", "-no-reboot"]
    if qemu_data_dir is not None:
        arguments += ["-L", str(qemu_data_dir.resolve())]
    return arguments


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--postgres-demo", action="store_true", help="Select explicit ephemeral live demo and verify actual batch/SQL UI")
    parser.add_argument("--firmware-dir", type=Path, default=Path(os.environ.get("L400_OVMF_DIR", "/usr/share/OVMF")), help="Directory of ordinary OVMF_CODE_4M.fd and OVMF_VARS_4M.fd")
    parser.add_argument("--qemu-data-dir", type=Path, help="Optional user-extracted QEMU/SeaBIOS ROM directory")
    args = parser.parse_args()
    if not shutil.which("qemu-system-x86_64"):
        raise RuntimeError("qemu-system-x86_64 is required")
    firmware = args.firmware_dir.resolve() / "OVMF_CODE_4M.fd"
    template = args.firmware_dir.resolve() / "OVMF_VARS_4M.fd"
    if not firmware.is_file() or not template.is_file() or not args.iso.is_file():
        raise RuntimeError("Built ISO and ordinary OVMF firmware must exist")
    if args.qemu_data_dir is not None and not args.qemu_data_dir.is_dir():
        raise RuntimeError("QEMU data directory must exist")
    # No removal/reuse of someone else's evidence, guest state or disk.
    args.work_dir.mkdir(parents=True, exist_ok=False)
    work = args.work_dir.resolve()
    variables = work / "OVMF_VARS.fd"
    shutil.copyfile(template, variables)
    with args.iso.open("rb") as iso_stream:
        iso_digest = hashlib.file_digest(iso_stream, "sha256").hexdigest()
    arguments = guest_arguments(args.iso, firmware, variables, args.qemu_data_dir)
    evidence = {"scope": "actual default live TUI and sign-on only; no installation/persistence/full/gate acceptance",
                "iso_sha256": iso_digest, "source_commit": os.environ.get("GITHUB_SHA", "local"),
                "qemu_version": subprocess.check_output(["qemu-system-x86_64", "--version"], text=True).splitlines()[0],
                "arguments": arguments, "checks": [], "status": "in_progress"}
    evidence['postgres_demo'] = args.postgres_demo
    process = None
    serial = ""

    try:
        process = subprocess.Popen(arguments, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, bufsize=0)
        with (work / "live.log").open("wb") as log:
            def wait_for(label, predicate, timeout=360, refresh=False):
                nonlocal serial
                deadline = time.monotonic()+timeout
                next_refresh = time.monotonic()+1
                while not predicate(serial):
                    if args.postgres_demo and 'RuntimeError: Demo startup failed' in serial:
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
                        serial += data.decode("utf-8", errors="replace")
                        if len(serial) > 2 * 1024 * 1024:
                            raise RuntimeError("Serial evidence exceeds 2MiB bound")
                evidence["checks"].append("observed actual guest " + label)
                (work/(label+'.txt')).write_text(visible_text(serial))
                print(f"::notice title=Offline ISO live boot::{label} observed in offline TCG guest", flush=True)

            def send(data):
                process.stdin.write(data)
                process.stdin.flush()

            if args.postgres_demo:
                evidence['scope'] = 'actual ISO opt-in live authenticated PostgreSQL batch; ephemeral dev/degraded; no installation/reboot/full/gate acceptance'
                wait_for('demo-menu', lambda output: 'Live PostgreSQL demo' in output, 60)
                send(b'd')  # GRUB's explicit demo hotkey, while default remains ordinary live.
            wait_for('sign-on', lambda output: stage_visible(output, 'sign-on'), 600 if args.postgres_demo else 360)
            send(b"QSECOFR\tl400\r")  # Existing public image defaults; no private credentials.
            wait_for('menu', lambda output: stage_visible(output, 'menu'))
            if args.postgres_demo:
                send(b'SBMJOB CMD(CALL PGM(QGPL/BATCHPG)) JOB(DBDEMO)\r')
                wait_for('submitted', lambda output: bool(re.search(r'CPF0000 Job [0-9]+ submitted durably', visible_text(output))), 60)
                number = int(re.search(r'CPF0000 Job ([0-9]+) submitted durably', visible_text(serial)).group(1))
                evidence['job_number'] = number
                send(b'\x1b[24~')  # F12 back to main menu.
                wait_for('menu-after-submit', lambda output: stage_visible(output, 'menu'), 15)
                send(b'WRKACTJOB\r')
                wait_for('active-job', lambda output: 'Work with Durable Jobs' in visible_text(output)
                         and bool(re.search(r'DBDEMO\s+QSECOFR\s+ACTIVE', visible_text(output))), 15, refresh=True)
                # Allow the unchanged 30s CALL budget to finish; never resubmit on uncertainty.
                finish = time.monotonic()+12
                while time.monotonic()<finish:
                    if select.select([process.stdout], [], [], .2)[0]:
                        data=os.read(process.stdout.fileno(),65536)
                        if not data:
                            raise RuntimeError('Guest exited during batch')
                        log.write(data); log.flush()
                        serial += data.decode('utf-8', errors='replace')
                send(b'\x1b[24~')
                wait_for('menu-after-job', lambda output: stage_visible(output, 'menu'), 15)
                send(f'WRKJOB JOB({number})\r'.encode())
                wait_for('completed-job', lambda output: 'Completed' in visible_text(output)
                         and 'DBDEMO' in visible_text(output), 30, refresh=True)
                pid = re.search(r'Worker PID\s*:\s*([0-9]+)', visible_text(serial))
                if pid is None or int(pid.group(1)) <= 0:
                    raise RuntimeError('Completed guest job lacks real worker PID')
                evidence['worker_pid'] = int(pid.group(1))
                send(b'\x1b[24~')
                wait_for('menu-before-log', lambda output: stage_visible(output, 'menu'), 15)
                send(f'DSPJOBLOG JOB({number})\r'.encode())
                wait_for('native-postgres-log', lambda output: bool(re.search(r'LIVE-DEMO-NATIVE uid=[1-9][0-9]* pid=[1-9][0-9]* nnp=1 groups=0', visible_text(output)))
                         and 'LIVE-DEMO-POSTGRES-OK' in visible_text(output), 30)
                evidence['native_worker_uid'] = int(re.search(r'LIVE-DEMO-NATIVE uid=([0-9]+)', visible_text(serial)).group(1))
                evidence['native_no_new_privs'] = True
                evidence['native_supplementary_groups'] = 0
                send(b'\x1b[24~')
                wait_for('menu-before-data', lambda output: stage_visible(output, 'menu'), 15)
                send(b'DSPPFM FILE(QGPL/BATCHDB)\r')
                wait_for('postgres-result', lambda output: 'DSPPFM' in visible_text(output)
                         and 'QGPL/BATCHDB' in visible_text(output) and 'VALUE' in visible_text(output)
                         and bool(re.search(r'\b42\b', visible_text(output))), 30)
        evidence["status"] = "passed"
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = str(error)
        tail = serial[-4000:].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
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
