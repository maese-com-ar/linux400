"""Installed capacity witness. Invoked by PID 1 on the isolated test snapshot."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import time

from installed_order_display import console
from installed_order_probe import SOCKET, USERS, credentials, enroll, runtime
from installed_toolchain_probe import source
from order_report_probe import job, records, rows, wait_job
from test_runtime_database import Session

PROBE = Path("/run/probe")
# Each worker commits exactly twelve keyed updates while the terminals run.
WORKER = r'''#include <l400_runtime.h>
#include <time.h>
#include <stdio.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2 || strlen(argv[1]) != 1 || argv[1][0]<'0' || argv[1][0]>'9') return 1;
    char sql[160];
    int n=snprintf(sql,sizeof sql,
        "RUNSQL SQL('UPDATE qgpl.n03clock SET ticks=ticks+1 WHERE k=%c')",argv[1][0]);
    if (n<1 || (size_t)n>=sizeof sql) return 2;
    for (int i=0;i<12;i++) {
        if (l400_command_buffer((const unsigned char *)sql,n)) return 3;
        struct timespec pause={1,400000000};
        if (nanosleep(&pause,NULL)) return 4;
    }
    return l400_finish_program();
}
'''


def require(value, label):
    if not value:
        raise RuntimeError(label)


def snapshot():
    memory = dict(re.findall(r"^(\w+):\s+(\d+) kB", Path("/proc/meminfo").read_text(), re.M))
    runtime_kib = []
    for comm in Path("/proc").glob("[0-9]*/comm"):
        try:
            if comm.read_text().strip() == "l400-runtime":
                status = comm.with_name("status").read_text()
                if match := re.search(r"^VmRSS:\s+(\d+) kB", status, re.M):
                    runtime_kib.append(int(match.group(1)))
        except FileNotFoundError:
            continue
    return dict(uptime=int(time.clock_gettime(time.CLOCK_BOOTTIME)), available_kib=int(memory["MemAvailable"]),
                runtime_kib=sum(runtime_kib), runtime_processes=len(runtime_kib),
                data_free=shutil.disk_usage("/var/lib/l400").free, catalog_free=shutil.disk_usage("/l400").free)


def setup(plan):
    with closing(Session(SOCKET)) as owner:
        owner.socket.settimeout(120)
        owner.call("CRTSRCPF", "FILE(QGPL/N03SRC)")
        source(owner, "N03BATCH", "C", WORKER, file="N03SRC")
        owner.call("CRTPGM", "PGM(QGPL/N03BATCH)", "SRCFILE(QGPL/N03SRC)", "SRCMBR(N03BATCH)")
        owner.call("CHGSBSD", "SBS(QBATCHSBS)", "MAXACT(10)")
        owner.call("CHGJOBQ", "JOBQ(QBATCH)", "MAXACT(10)")
        for i in range(20):
            owner.call("CRTOUTQ", f"OUTQ(QGPL/N03Q{i:02})")
        for i in range(plan["spool"]):
            text = f"CAPACITY {i:06} / test output"
            output, = records(owner, "L400SPOOL", f"OUTQ(QGPL/N03Q{i%20:02})", f"KEY(W{i:06})",
                              f"NAME(N{i:06})", f"TEXT('{text}')")
            require(output["SHA256"] == hashlib.sha256(text.encode()).hexdigest(), "Wrong spool receipt")
            if (i+1) % 100 == 0:
                print("SPOOL", i+1, snapshot())
    with closing(Session(SOCKET)) as data:
        data.socket.settimeout(120)
        data.call("CRTPF", "FILE(QGPL/N03CLOCK)", "FIELDS(K:INT,TICKS:INT)", "KEY(K)", "UNIQUE(*YES)")
        data.call("CRTPF", "FILE(QGPL/N03MIX)", "FIELDS(K:INT,QTY:INT)", "KEY(K)", "UNIQUE(*YES)")
        data.call("STRSQL", "INSERT INTO qgpl.n03clock(k,ticks) SELECT i,0 FROM generate_series(0,9) i")
        size = plan["records"] // 4
        for shard in range(4):
            data.call("CRTPF", f"FILE(QGPL/N03D{shard})", "FIELDS(K:INT,QTY:INT)", "KEY(K)", "UNIQUE(*YES)")
            for start in range(1, size+1, 2500):
                end = min(size, start+2499)
                data.call("STRSQL", f"INSERT INTO qgpl.n03d{shard}(k,qty) SELECT i,i+{shard} "
                          f"FROM generate_series({start},{end}) i")
                if end % 50_000 == 0 or end == size:
                    print("RECORDS", shard * size + end, snapshot())


def inventory(plan):
    with closing(Session(SOCKET)) as user:
        user.socket.settimeout(120)
        size = plan["records"] // 4
        counts, files = [], []
        for shard in range(4):
            row, = rows(user, f"SELECT count(*),sum(k),sum(qty),sum(k*qty) FROM qgpl.n03d{shard}")
            total = size*(size+1)//2
            require(list(map(int, row)) == [size, total, total+shard*size,
                    size*(size+1)*(2*size+1)//6+shard*total], f"Unexpected PF contents for shard {shard}")
            counts.append(row)
        for i in range(20):
            group = records(user, "WRKSPLF", f"OUTQ(QGPL/N03Q{i:02})")
            require(len(group) == plan["spool"] // 20, "Missing spooled file")
            for output in group:
                idx = int(output["NAME"][1:])
                text = f"CAPACITY {idx:06} / test output"
                require(idx % 20 == i and output["SHA256"] == hashlib.sha256(text.encode()).hexdigest(),
                        "Spool digest or queue changed")
                files.append((idx, output["NUMBER"], output["SHA256"]))
        require(sorted(i for i, _, _ in files) == list(range(plan["spool"])), "Spool identities changed")
        return hashlib.sha256(json.dumps([counts, sorted(files)]).encode()).hexdigest()


def display(screen, width, samples):
    for metric, measurements in screen.timings().items():
        samples[f"{metric}{width}"].extend(measurements)


def queries(user, idx, size, spool):
    shard = idx % 4
    key = 1 + (331 * idx) % size
    t = time.monotonic_ns()
    result = rows(user, f"SELECT qty FROM qgpl.n03d{shard} WHERE k={key}")
    t2 = time.monotonic_ns()
    listing = records(user, "WRKSPLF", f"OUTQ(QGPL/N03Q{idx:02})")
    t3 = time.monotonic_ns()
    require(result == [[str(key + shard)]] and len(listing) == spool // 20, "Wrong read under load")
    return t2-t, t3-t2


def ticks(user):
    return [int(n) for n, in rows(user, "SELECT ticks FROM qgpl.n03clock ORDER BY k")]


def steady(plan, admin, users, terminals, until, first):
    """Keep the same users connected between hourly batch waves.

    A separate observer verifies every commit or rollback. Bound the per-job
    history by rotating the terminals at the next wave, without restarting
    the supervisor, the scheduler, PostgreSQL or the kernel.
    """
    events = []
    step = first
    sample_at = time.monotonic()
    interact_at = time.monotonic()
    with ThreadPoolExecutor(max_workers=16) as workers:
        while time.monotonic() < until:
            start = time.monotonic()
            step += 1
            readers = [workers.submit(queries, user, i, plan["records"] // 4, plan["spool"])
                       for i, user in enumerate(users[2:], 2)]
            writer, observer = users[:2]
            writer.call("STRCMTCTL")
            writer.call("STRSQL", f"INSERT INTO qgpl.n03mix (k,qty) VALUES ({step},{step*2})")
            query = f"SELECT qty FROM qgpl.n03mix WHERE k={step}"
            require(not rows(observer, query), "Uncommitted record leaked")
            keep = step % 4 != 0
            writer.call("COMMIT" if keep else "ROLLBACK")
            expected = [[str(step*2)]] if keep else []
            require(rows(observer, query) == expected, "Incorrect transaction effect")
            for reader in readers:
                reader.result()
            if time.monotonic() >= interact_at:
                require(admin.call("SESSION")["session"]["job_id"] == admin.info["job_id"], "Changed operator job")
                for screen, _ in terminals:
                    screen.execute("SESSION", "CPF0000 Session context")
                interact_at += 120
            if time.monotonic() >= sample_at:
                event = dict(step=step, **snapshot())
                events.append(event)
                print("MIX", event)
                sample_at += 300
            remaining = min(until, start + 15) - time.monotonic()
            if remaining > 0:
                time.sleep(remaining)
    return events, step


def exercise(plan, deadline, first):
    wave_end = min(deadline, time.monotonic() + 3600)
    samples = {key: [] for key in ("echo80", "echo132", "navigation80", "navigation132", "indexed", "listing")}
    with ExitStack() as stack:
        clients = [stack.enter_context(closing(Session(SOCKET))) for _ in range(18)]
        terminals = []
        sessions = [c.info["job_id"][:8] for c in clients]
        for name, width, height in zip(USERS, [80, 132], [24, 27], strict=True):
            screen = stack.enter_context(console(name, width, height, credentials))
            marker = name.upper() + "/QGPL "
            text = screen.see("menu", lambda s: "Waimanu Linux Main Menu" in s and marker in s)
            status = text.splitlines()[height-1]
            require(len(status) == width, "Wrong local geometry")
            sessions.append(re.search(marker+r"([0-9a-fA-F]{8}) ", status).group(1))
            terminals.append((screen, width))
        require(len(set(sessions)) == 20, "Expected twenty independent jobs")
        admin = clients[0]
        before = ticks(clients[1])
        admin.call("HLDJOBQ", "JOBQ(QBATCH)")
        batch = []
        for i in range(10):
            receipt = admin.call("SBMJOB", f"CMD(CALL PGM(QGPL/N03BATCH) PARM({i}))",
                                 f"JOB(TEST{i})", "JOBQ(QBATCH)")
            batch.append(receipt["message"].split()[1])
        admin.call("RLSJOBQ", "JOBQ(QBATCH)")
        active = [wait_job(admin, n, "Running", seconds=23) for n in batch]
        require(len(set(r["PID"] for r in active)) == 10, "Expected ten live batch workers")
        print("ACTIVE", len(sessions), len(active), snapshot())
        # Keep a dedicated control session. Never send simultaneous requests
        # on one socket or ask for a second SQL context in the operator job.
        with ThreadPoolExecutor(max_workers=20) as transport:
            ui = [transport.submit(display, s, w, samples) for s, w in terminals]
            jobs = [transport.submit(queries, conn, i, plan["records"] // 4, plan["spool"])
                    for i, conn in enumerate(clients[1:], 1)]
            for future in jobs:
                indexed, listing = future.result()
                samples["indexed"].append(indexed)
                samples["listing"].append(listing)
            indexed, listing = queries(clients[1], 0, plan["records"] // 4, plan["spool"])
            samples["indexed"].append(indexed)
            samples["listing"].append(listing)
            for future in ui:
                future.result()
        for previous, n in zip(active, batch, strict=True):
            current = job(admin, n)
            require(current["STATE"] == "Running" and previous["PID"] == current["PID"],
                    "Batch concurrency ended before sampling finished")
        complete = [wait_job(admin, n, seconds=40)["NUMBER"] for n in batch]
        effects = [end-start for start, end in zip(before, ticks(clients[1]), strict=True)]
        require(effects == [12]*10, "A batch update was lost or duplicated")
        trace, last = steady(plan, admin, clients[1:], terminals, wave_end, first)
        require(all(s.proc.poll() is None for s, _ in terminals), "Lost an interactive terminal")
        return dict(sessions=sessions, batch=batch, pids=[int(r["PID"]) for r in active], completed=complete,
                    effects=effects, samples=samples, resources=snapshot(), trace=trace, last=last)


def main():
    ticket, pool = (PROBE / "environment").read_text().split()
    plan = json.loads((PROBE / "capacity.json").read_text())
    require(os.geteuid() == 0 and os.getppid() == 1 and "rdinit=/probe/init" in Path("/proc/cmdline").read_text().split()
            and set(os.listdir("/sys/class/net")) == {"lo"} and Path("/sys/class/dmi/id/product_uuid").read_text().strip().lower() == ticket
            and Path("/sys/class/block/vda/serial").read_text().strip() == "n03" + ticket[:10]
            and (pool == "-" or Path("/etc/l400/catalog.zfs").read_text().split()[2] == pool),
            "Capacity tests require an isolated guest snapshot")
    enroll()
    memory = int(re.search(r"^MemTotal:\s+(\d+)", Path("/proc/meminfo").read_text(), re.M).group(1))
    result = dict(id=ticket, pool=pool, plan=plan, cpu=os.cpu_count(), memory_kib=memory,
                  kernel=os.uname().release, rounds=[], **plan)
    with runtime():
        with closing(Session(SOCKET)) as s:
            result["postgres"] = rows(s, "SHOW server_version")[0][0]
        print("PREPARE", plan, snapshot())
        setup(plan)
        result["before"] = inventory(plan)
        start = time.monotonic_ns()
        deadline = time.monotonic() + plan["seconds"]
        last = 0
        while True:
            wave = exercise(plan, deadline, last)
            last = wave["last"]
            result["rounds"].append(wave)
            print("ROUND", len(result["rounds"]), wave["resources"])
            result["elapsed_ns"] = time.monotonic_ns()-start
            if result["elapsed_ns"] >= plan["seconds"] * 10**9:
                break
    with runtime():
        result["after"] = inventory(plan)
        with closing(Session(SOCKET)) as session:
            for wave in result["rounds"]:
                for n in wave["batch"]:
                    require(job(session, n)["STATE"] == "Completed", "Lost durable batch history")
            require(ticks(session) == [12*len(result["rounds"])] * 10, "Batch effects changed after restart")
            # Every fourth step was rolled back. Verify each expected key,
            # value and absence, including the last incomplete group.
            for start_key in range(1, last+1, 500):
                end_key = min(last, start_key+499)
                observed = rows(session, f"SELECT k,qty FROM qgpl.n03mix WHERE k BETWEEN {start_key} AND {end_key} ORDER BY k")
                expected = [[str(k), str(2*k)] for k in range(start_key, end_key+1) if k % 4 != 0]
                require(observed == expected, "Mixed workload changed after restart")
            result["committed"] = int(rows(session, "SELECT count(*) FROM qgpl.n03mix")[0][0])
            require(result["committed"] == last-last//4, "Unexpected mixed-workload record count")
    print("L400-CAPACITY " + json.dumps(result, sort_keys=True, separators=(",", ":")))


if __name__ == "__main__":
    os.umask(0o077)
    main()
