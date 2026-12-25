"""Run ORDAPP and the public policy checks on a disposable degraded installation."""
from contextlib import closing
import json
import os
from pathlib import Path

from installed_kernel_probe import support
from installed_order_probe import CHECKS, SOCKET, check, enroll, exercise, runtime
from order_report_probe import records, rows
from test_runtime_database import Session


def main():
    identifier, pool = Path("/run/probe/environment").read_text().split()
    if (pool != "-" or os.geteuid() != 0 or os.getppid() != 1
            or set(os.listdir("/sys/class/net")) != {"lo"}
            or Path("/sys/class/dmi/id/product_uuid").read_text().strip().lower() != identifier
            or Path("/sys/class/block/vda/serial").read_text().strip() != "d03" + identifier[:10]
            or "rdinit=/probe/init" not in Path("/proc/cmdline").read_text().split()
            or Path("/opt/l400/profile").read_text().strip() != "artifact_profile=degraded"
            or os.path.lexists("/etc/l400/catalog.zfs") or os.path.lexists("/run/l400/loader-status")):
        raise RuntimeError("Expected a disposable degraded installation")
    enroll()
    with runtime(), closing(Session(SOCKET)) as session:
        before = rows(session, "SELECT trim(data) FROM qgpl.rcsql")
        check("degraded snapshot reads the original installed PostgreSQL record",
              len(before) == 1 and before[0][0] != "INTERRUPTED")
        policy = {row["SETTING"]: row["VALUE"] for row in records(session, "DSPPOLICY")}
        check("degraded jobs report no bound loader or worker cgroup",
              policy["KERNEL_GUARD"] == "NOT_CONFIGURED" and policy["LOADER_REPORTED_POLICY"] == "UNKNOWN"
              and policy["LOADER_HOOKS_MATCH_EXPECTED"] == "UNKNOWN" and "WORKER_CGROUP" not in policy)
        status = support()
        check("degraded support reports persistent ext4 without full enforcement",
              status["effective_mode"] == "degraded" and status["boot_mode"] == "installed"
              and status["l400_root_fstype"] == "ext4" and status["l400_root_persistent"] == "yes"
              and status["job_cgroup_enforcement"] == "unverified" and status["required_for_full"] == "no"
              and status["phase3_enforcement_ready"] == "no")
    exercise(prior_review=True)
    with runtime(), closing(Session(SOCKET)) as session:
        check("degraded restart preserves the original installed record",
              rows(session, "SELECT trim(data) FROM qgpl.rcsql") == before)
    check("degraded shutdown leaves no socket or loader",
          not os.path.lexists(SOCKET) and not os.path.lexists("/run/l400/loader-status"))
    print("L400-DEGRADED-PASS " + json.dumps(dict(checks=CHECKS, id=identifier, pool=pool)))


if __name__ == "__main__":
    main()
