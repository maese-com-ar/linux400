"""Guest-only probes. Activated only by the private initramfs in test_installed_kernel."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import time

from installed_order_probe import CHECKS, SOCKET, SUPERVISOR, check, enroll, exercise, runtime
from installed_authority_probe import verify_direct_authority
from installed_toolchain_probe import source
from order_report_probe import records, rows, wait_job
from test_runtime_database import Session

BASE = Path("/sys/fs/cgroup/l400")
STATUS = Path("/run/l400/loader-status")
LIVE = STATUS.with_name("platform-live")
CATALOG = Path("/l400")
PROGRAM = r"""#include <stdio.h>
#include <unistd.h>
int main(void) {
    char line[256];
    FILE *group = fopen("/proc/self/cgroup", "r");
    if (!group || !fgets(line, sizeof(line), group)) return 1;
    fclose(group);
    printf("WORKER=%d %s", getpid(), line);
    fflush(stdout);
    sleep(2);
    return 0;
}
"""


def support():
    output = subprocess.check_output(["/bin/sh", "/opt/l400/scripts/runtime/l400-support-report.sh"],
                                     text=True, timeout=15)
    return dict(line.split("=", 1) for line in output.splitlines() if "=" in line)


def wait(read, seconds=15):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if value := read():
            return value
        time.sleep(.025)
    raise TimeoutError("Guest observation timed out")


def member(group):
    if group.exists():
        tasks = (group / "cgroup.procs").read_text().splitlines()
        if len(tasks) == 1 and tasks[0].isdecimal():
            return tasks[0]
    return None


def membership():
    with closing(Session(SOCKET)) as session, ThreadPoolExecutor(max_workers=1) as clients:
        job = session.info["job_id"]
        group = BASE / ("job-" + job)
        config = {row["SETTING"]: row["VALUE"] for row in records(session, "DSPPOLICY")}
        check("runtime reports its bound loader and measured per-job cgroup",
              config["KERNEL_GUARD"] == "BOUND_CURRENT" and config["WORKER_CGROUP"] == job
              and config["LOADER_HOOKS_MATCH_EXPECTED"] == "true"
              and config["WORKER_CPU_MAX"] == "100000 100000" and config["WORKER_MEMORY_MAX"] == "1073741824"
              and config["WORKER_PIDS_MAX"] == "512")
        report = support()
        check("support reports the software version confirmed at IPL",
              report.get("ptf_confirmed_version") == Path("/opt/l400/base-version").read_text().strip()
              and report.get("ptf_active_count") == "0")
        check("independent support report verifies the service and delegation",
              report.get("job_cgroup_enforcement") == "active"
              and report.get("phase3_enforcement_ready") == "yes"
              and report.get("zfs_xattr_sa") == "yes")
        check("full mode agrees across DSPPOLICY, supervisor and the actual kernel artifact",
              report.get("effective_mode") == "full" and report.get("required_for_full") == "yes"
              and config["LOADER_REPORTED_PROFILE"] == "full" and config["LOADER_REPORTED_GAPS"] == "none"
              and report["loader_bpf_sha256"] == hashlib.sha256(Path("/opt/l400/hooks/l400-ebpf").read_bytes()).hexdigest())
        session.call("CRTSRCPF", "FILE(QGPL/WORKSRC)")
        source(session, "WORKER", "C", PROGRAM, file="WORKSRC")
        future = clients.submit(session.call, "CRTPGM", "PGM(QGPL/WORKER)", "SRCFILE(QGPL/WORKSRC)",
                                "SRCMBR(WORKER)")
        def compiler():
            for pid in (group / "cgroup.procs").read_text().splitlines():
                try:
                    if Path("/proc", pid, "comm").read_text().strip() == "c400c":
                        return True
                except FileNotFoundError:
                    pass
            if future.done():
                future.result()
                raise AssertionError("Compiler not observed in its job")
        check("live compiler belongs to the requesting job", wait(compiler))
        future.result()
        active = clients.submit(session.call, "CALL", "PGM(QGPL/WORKER)")
        pid = wait(lambda: member(group))
        mapping = f"0::/l400/job-{job}"
        check("live C worker and its own procfs report the same interactive leaf",
              Path("/proc", pid, "cgroup").read_text().strip() == mapping
              and f"WORKER={pid} {mapping}" in active.result()["message"])
        (group / "pids.max").write_text("511")
        session.call("CALL", "PGM(QGPL/WORKER)", succeeds=False)
        check("controller drift prevents another native CALL", not member(group))
        (group / "pids.max").write_text("512")
        number = session.call("SBMJOB", "CMD(CALL PGM(QGPL/WORKER))", "JOB(CGMEMBER)")["message"].split()[1]
        batch = wait(lambda: next((p for p in BASE.glob("job-*") if p != group and member(p)), None))
        worker = member(batch)
        check("batch worker has a different bounded leaf",
              worker and (batch / "cpu.max").read_text().strip() == "10000 100000"
              and (batch / "pids.max").read_text().strip() == "2048"
              and (batch / "memory.max").read_text().strip().isdecimal())
        wait_job(session, number)
        log = session.call("DSPJOBLOG", f"JOB({number})")["message"]
        check("batch job log confirms matching native membership", f"WORKER={worker} 0::/l400/{batch.name}" in log)
    check("both worker cgroups retire when the jobs end", wait(lambda: not group.exists() and not batch.exists()))


def pause_supervisor(supervisor):
    # A real timeout, without forging or backdating any root-owned report.
    supervisor.send_signal(signal.SIGSTOP)
    try:
        wait(lambda: time.clock_gettime(time.CLOCK_BOOTTIME) - int(LIVE.read_text().split()[1]) > 20, 30)
        report = support()
        with closing(Session(SOCKET)) as session:
            config = {row["SETTING"]: row["VALUE"] for row in records(session, "DSPPOLICY")}
        check("unrenewed platform status expires even if all four processes still exist",
              report["effective_mode"] == config["LOADER_REPORTED_PROFILE"] == "degraded"
              and report["loader_full_permitted"] == "no" and report["phase3_enforcement_ready"] == "yes")
    finally:
        supervisor.send_signal(signal.SIGCONT)
    check("full mode recovers only after the supervisor rechecks its dependencies",
          wait(lambda: support()["effective_mode"] == "full"))


def loss():
    process = subprocess.Popen([SUPERVISOR])
    try:
        wait(lambda: SOCKET.is_socket() and LIVE.is_file() and (SOCKET.stat().st_mode & 0o777) == 0o660)
        with closing(Session(SOCKET)) as session:
            status = dict(line.split("=", 1) for line in STATUS.read_text().splitlines())
            loader = int(status["loader_instance"].rsplit(":", 2)[-2])
            # Only signal our own supervisor's loader, pinned against PID reuse.
            descriptor = os.pidfd_open(loader)
            try:
                parent = Path(f"/proc/{loader}/stat").read_text().rsplit(")", 1)[1].split()[1]
                if (int(parent) != process.pid or status["phase"] != "active"
                        or Path(f"/proc/{loader}/exe").resolve() != Path("/opt/l400/bin/l400-loader")):
                    raise RuntimeError("Unexpected guest loader identity")
                session.call("STRCMTCTL")
                session.call("STRSQL", "UPDATE qgpl.rcsql SET data='INTERRUPTED'")
                signal.pidfd_send_signal(descriptor, signal.SIGKILL)
            finally:
                os.close(descriptor)
            time.sleep(.2)
            try:
                session.call("COMMIT", succeeds=False)
            except (OSError, EOFError):
                pass
        check("lost loader stops protected runtime and exports the catalog",
              process.wait(timeout=60) != 0 and not SOCKET.exists() and not CATALOG.is_mount())
        report = support()
        check("stale runtime lease never attests worker controls",
              report["job_cgroup_enforcement"] == "unverified" and report["effective_mode"] != "full"
              and not LIVE.exists())
    finally:
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=60)


def main():
    identifier, pool = Path("/run/probe/environment").read_text().split()
    if (os.geteuid() != 0 or os.getppid() != 1
            or Path("/sys/class/dmi/id/product_uuid").read_text().strip().lower() != identifier
            or "rdinit=/probe/init" not in Path("/proc/cmdline").read_text().split()
            or set(os.listdir("/sys/class/net")) != {"lo"} or not re.fullmatch(r"[1-9][0-9]{0,19}", pool)
            or Path("/etc/l400/catalog.zfs").read_text().split()[2] != pool or CATALOG.is_mount()):
        raise RuntimeError("Expected an isolated Linux/400 snapshot")
    enroll()
    with runtime(), closing(Session(SOCKET)) as session:
        before = rows(session, "SELECT trim(data) FROM qgpl.rcsql")
        check("prior IPL data visible on the snapshot", len(before) == 1 and before[0][0] != "INTERRUPTED")
    loss()
    with runtime() as supervisor:
        with closing(Session(SOCKET)) as session:
            check("reloaded service rolled back the uncommitted update",
                  rows(session, "SELECT trim(data) FROM qgpl.rcsql") == before)
        membership()
        pause_supervisor(supervisor)
        verify_direct_authority()
    exercise(prior_review=Path('/run/probe/console-review').is_file())
    check("final shutdown exports ZFS and leaves no worker group", not CATALOG.is_mount() and not list(BASE.glob("job-*")))
    print("L400-TEST-PASS " + json.dumps({"environment": identifier, "pool": pool, "checks": CHECKS}))


if __name__ == "__main__":
    main()
