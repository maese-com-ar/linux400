"""Reproduce live login and optional batch results beside the verified UEFI installation."""

import os
from pathlib import Path

from test_ci_iso_boot import digest, guest_arguments, replay
from workday_review import read


def check(work, iso, info, install, demo):
    path = work / "summary.json"
    if (work.is_symlink() or not work.is_dir() or path.is_symlink()
            or not path.is_file() or path.stat().st_size > 65536):
        raise ValueError("Expected original live evidence")
    report = read(path)
    argv = install["install_argv"]
    prefix = "if=pflash,format=raw,readonly=on,file="
    firmware, = (Path(item[len(prefix):]) for item in argv if item.startswith(prefix))
    accel = argv[argv.index("-accel") + 1]
    command = guest_arguments(iso, firmware, work / "OVMF_VARS.fd", accel=accel)
    if (not firmware.is_absolute() or firmware.name != "OVMF_CODE_4M.fd"
            or report["status"] != "passed" or report["pinned"] is not True
            or report["postgres_demo"] is not demo or report["accel"] != accel
            or report["source_commit"] != info["source_commit"]
            or report["iso_sha256"] != info["iso_sha256"]
            or report["arguments"] != command):
        raise ValueError("Live boot differs from the installed candidate")
    tools = info["host_tools"]
    if not tools:
        raise ValueError("Missing live tool inventory")
    qemu = tools["commands"]["qemu-system-x86_64"]
    if (report["qemu_version"] != qemu["banner"] or report["qemu_sha256"] != qemu["sha256"]
            or report["firmware_sha256"] != tools["firmware_sha256"]["OVMF_CODE_4M.fd"]
            or report["vars_template_sha256"] != tools["firmware_sha256"]["OVMF_VARS_4M.fd"]):
        raise ValueError("Live tools differ from media inventory")
    facts = replay(work, report)
    return dict(summary_sha256=digest(path), log_sha256=report["log_sha256"],
                checks=len(report["checks"]), accel=accel, **facts)


def review(directory, profile, iso, info, install):
    live, postgres = directory / "live", directory / "live-postgres"
    if not os.path.lexists(live) and not os.path.lexists(postgres):
        return None  # Pre-live receipts still supply installation evidence.
    if profile == "full" and os.path.lexists(postgres):
        raise ValueError("PostgreSQL demo unavailable in full")
    result = {"login": check(live, iso, info, install, False)}
    if profile == "degraded":
        result["postgres"] = check(postgres, iso, info, install, True)
        if result["login"]["log_sha256"] == result["postgres"]["log_sha256"]:
            raise ValueError("Expected independent live boots")
    return result
