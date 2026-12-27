#!/usr/bin/env python3
"""Cross-check local RCs, load, disaster recovery and independent workday evidence."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sys

import candidate_live
from test_ci_iso_install import verify_digest, verify_receipt
from test_installed_capacity import percentile, stability, verify as verify_capacity
from test_installed_kernel import digest, verify as verify_kernel
from test_installed_orders import verify as verify_orders
from workday_review import PROFILES, check_workday, read, template, unique_keys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "build"))
import media_inventory


def archive(evidence, name, sha256):
    return media_inventory.read_archive(evidence, name, sha256)[2]


def ssh_timings(report):
    """The verified terminal pairing runs without N03 load, on a separate private link."""
    result = {}
    for stage in ("create", "retrieve"):
        metrics = report["terminal_sessions"][stage].get("latency_ns")
        if not isinstance(metrics, dict) or set(metrics) != {"operone", "opertwo"}:
            raise ValueError("Missing remote terminal measurements")
        result[stage] = {}
        for operator, geometry in [("operone", "80x24"), ("opertwo", "132x27")]:
            series = metrics[operator]
            if set(series) != {"echo", "navigation"} or any(len(values) != 20 for values in series.values()):
                raise ValueError("Incomplete remote terminal measurements")
            result[stage][geometry] = {metric: percentile(samples) for metric, samples in series.items()}
    return result


def verify_platform(tools, report):
    expected = tools["commands"]["qemu-system-x86_64"]
    if (report["platform_inputs"] != {"emulator_sha256": expected["sha256"],
                                      "firmware_sha256": tools["firmware_sha256"]}
            or report["qemu_version"] != expected["banner"]):
        raise ValueError("Test firmware or QEMU differs from the recorded toolchain")


def receipt(directory, profile):
    directory = directory.resolve(strict=True)
    info = unique_keys(line.split("=", 1) for line in (directory / "rc-manifest.env").read_text().splitlines())
    root = directory.parent.parent
    if (info["artifact_profile"] != profile or info["version"] != directory.name
            or directory.parent.name != "rc-evidence" or info["evidence_dir"] != str(directory)
            or info["output_dir"] != str(root) or info["qualification"] != "full-rc-gates-passed"
            or info["run_rc_gate"] != "1" or info["run_e2e_install"] != "1"
            or not re.fullmatch("[a-f0-9]{40}", info["source_commit"])
            or not re.fullmatch("[a-f0-9]{64}", info["iso_sha256"])
            or not re.fullmatch("[a-zA-Z0-9][a-zA-Z0-9._+-]*", info["iso_name"])):
        raise ValueError(f"Invalid {profile} RC record")
    iso = root / (info["iso_name"] + ".iso")
    if iso.is_symlink():
        raise ValueError("Expected original media")
    verify_digest(iso, info["iso_sha256"])
    archive_digest = archive(directory, iso.name, info["iso_sha256"])
    inventory = directory / "artifacts/components.json"
    components = None
    info["inventory"] = None
    if inventory.exists():
        data = read(inventory)
        components = media_inventory.review(data, profile, info["version"], info["source_commit"], info["iso_sha256"])
        components["archive_manifest_sha256"] = archive_digest
        info["inventory"] = data
    install = directory / "install-qemu"
    verify_receipt(install, iso, info["iso_sha256"], info["source_commit"],
                   require_kernel=profile == "full", require_terminals=True,
                   require_recovery=True, require_maintenance=True, require_console=True)
    report = read(install / "summary.json")
    info["host_tools"] = None
    if components is not None and data["schema"] != media_inventory.LEGACY_SCHEMA:
        verify_platform(data["host_tools"], report)
        info["host_tools"] = data["host_tools"]
    info["live"] = candidate_live.review(directory, profile, iso, info, report)
    info["application_snapshot"] = None
    if profile == "full":
        policy = verify_kernel(directory / "installed-kernel", report, install / "guest.qcow2")
        if policy["kernel_sha256"] != digest(directory / "artifacts/vmlinuz"):
            raise ValueError("Diskless policy test used a different kernel")
    else:
        if report.get("catalog_pool_guid"):
            raise ValueError("Kernel profile mismatch")
        verify_orders(directory / "installed-orders", info["iso_sha256"])
        installed = directory / "installed-degraded"
        if os.path.lexists(installed):
            if installed.is_symlink() or not installed.is_dir():
                raise ValueError("Expected the original degraded application evidence")
            observation = verify_capacity(iso, install, installed, None)
            info["application_snapshot"] = dict(observation["assessment"])
            for key in ("disk_sha256", "layer_sha256", "log_sha256"):
                info["application_snapshot"][key] = observation[key]
    return info, iso, ssh_timings(report), components


def identify(records):
    candidate = {}
    for key in ("version", "source_commit"):
        values = {records[profile][key] for profile in PROFILES}
        if len(values) != 1:
            raise ValueError("Cannot combine revisions or releases")
        candidate[key] = values.pop()
    hashes = {p: records[p]["iso_sha256"] for p in PROFILES}
    if len(set(hashes.values())) != len(PROFILES):
        raise ValueError("Expected separate profiles")
    candidate["media_sha256"] = hashes
    return candidate


def transition(supplied, profile, candidate):
    # The earlier image, digest and revision come from the reviewer, never
    # from a path or digest chosen by the evidence being assessed.
    work, old_media, pin, commit = supplied
    work = Path(work).resolve(strict=True)
    old_media = Path(old_media)
    if (not re.fullmatch("[a-f0-9]{40}", commit) or not re.fullmatch("[a-f0-9]{64}", pin)
            or commit == candidate["source_commit"] or pin == candidate["iso_sha256"]
            or old_media.is_symlink()):
        raise ValueError("Expected a prior source revision and independent installation image")
    old_media = old_media.resolve(strict=True)
    verify_digest(old_media, pin)
    report = read(work / "summary.json")
    if candidate.get("host_tools") is not None:
        verify_platform(candidate["host_tools"], report)
    if bool(report.get("catalog_pool_guid")) != (profile == "full"):
        raise ValueError("Upgrade profile mismatch")
    target = candidate["source_commit"], candidate["iso_sha256"]
    verify_receipt(work, old_media, pin, commit, require_kernel=profile == "full",
                   require_recovery=True, upgrade=target)
    transfer = report["recovery"]
    return {"source_commit": commit, "iso_sha256": pin,
            "before": transfer["prepare"]["levels"], "after": transfer["recheck"]["levels"],
            "rollback": transfer["compare"]["levels"], "application": transfer["prepare"]["digest"]}


def load_evidence(directory, iso, capacity, baseline):
    """A partial load can supply N03/N04 observations, never the N05 duration."""
    if capacity is not None and baseline is not None:
        raise ValueError("Use only one capacity measurement for this profile")
    duration = 86400
    location = capacity
    if baseline is not None:
        location, seconds = baseline
        if not re.fullmatch(r"0|[1-9][0-9]{0,4}", seconds) or int(seconds) >= 86400:
            raise ValueError("A baseline requires 0..86399 seconds")
        duration = int(seconds)
    if location is None:
        return {}, ["N03-N05"]
    plan = {"records": 1_000_000, "spool": 1000, "seconds": duration}
    verified = verify_capacity(iso, directory / "install-qemu", Path(location), plan)
    load = verified["assessment"]
    status = stability(verified)
    issues = status["review"]
    pending = []
    if not load["reference_dataset"] or "ssd-unconfirmed" in issues:
        pending.append("N03")
    if pending or load["exceeded"]:
        pending.append("N04")
    if baseline is not None or issues or pending or not load["full_duration"]:
        pending.append("N05")
    return {"load": load, "stability": status, "requested_seconds": duration}, pending


def review(args):
    evidence = getattr(args, "workday_files", None)
    if evidence is not None and not args.workday:
        raise ValueError("--workday-files requires --workday")
    result = {"pending": [], "profiles": {}}
    records = {}
    for profile in PROFILES:
        directory = getattr(args, profile)
        info, iso, ssh, components = receipt(directory, profile)
        records[profile] = info
        outcome = result["profiles"][profile] = {"ssh_p95_ms": ssh, "components": components}
        if info.get("live"):
            outcome["live"] = info["live"]
        else:
            result["pending"].append(f"{profile}/A01-live")
        if info.get("application_snapshot"):
            outcome["application_snapshot"] = info["application_snapshot"]
        if components is None:
            result["pending"].append(f"{profile}/N08-inventory")
        elif components["licenses_to_review"]:
            result["pending"].append(f"{profile}/F13-licenses")
        if components is not None and components["tools_to_review"]:
            result["pending"].append(f"{profile}/N08-tools")
        upgrade = getattr(args, f"upgrade_{profile}")
        if upgrade:
            outcome["upgrade"] = transition(upgrade, profile, info)
        else:
            result["pending"].append(f"{profile}/A10-upgrade")
        load, pending = load_evidence(directory, iso, getattr(args, f"capacity_{profile}"),
                                      getattr(args, f"baseline_{profile}", None))
        outcome.update(load)
        result["pending"].extend(f"{profile}/{item}" for item in pending)
        reference = getattr(args, f"reference_{profile}")
        if reference:
            verify_receipt(reference, iso, info["iso_sha256"], info["source_commit"],
                           require_kernel=profile == "full", require_reference=True)
            report = read(reference / "summary.json")
            if info.get("host_tools") is not None:
                verify_platform(info["host_tools"], report)
            if bool(report.get("catalog_pool_guid")) != (profile == "full"):
                raise ValueError("Recovery profile mismatch")
            outcome["disaster"] = report["recovery"]["reference"]
        else:
            result["pending"].append(f"{profile}/N06")
    candidate = result["candidate"] = identify(records)
    if supplied := getattr(args, "dependency_audit", None):
        import candidate_dependencies

        inventories = {p: records[p]["inventory"] for p in PROFILES}
        audit = candidate_dependencies.review(*supplied, candidate, inventories)
        result["dependency_audit"] = audit
        if audit["requires_adaptation"]:
            result["pending"].append("N08-dependencies")
    else:
        result["pending"].append("N08-dependencies")
    if args.workday:
        result["workday"] = check_workday(args.workday, candidate, evidence)
        if result["workday"]["review"]:
            result["pending"].append("N07")
    else:
        if args.template:
            with args.template.open("x", encoding="utf-8") as output:
                json.dump(template(candidate), output, indent=2)
                output.write("\n")
        result["pending"].append("N07")
    result["scope"] = "Evidence consistency only. Independent review and release authorization required."
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for profile in PROFILES:
        parser.add_argument(f"--{profile}", required=True, type=Path, help="RC evidence directory for this version")
        parser.add_argument(f"--upgrade-{profile}", nargs=4,
                            metavar=("WORK", "PREVIOUS_ISO", "PREVIOUS_SHA256", "PREVIOUS_COMMIT"),
                            help="Evidence of a catalog upgrade on a spare and an independent rollback")
        load = parser.add_mutually_exclusive_group()
        load.add_argument(f"--capacity-{profile}", type=Path, help="Reference capacity evidence with 86400 seconds")
        load.add_argument(f"--baseline-{profile}", nargs=2, metavar=("DIRECTORY", "SECONDS"),
                          help="Full dataset for N03/N04 and 0..86399 seconds of load. Leaves N05 pending.")
        parser.add_argument(f"--reference-{profile}", type=Path, help="10 GiB disaster recovery evidence")
    parser.add_argument("--workday-files", type=Path, help="Check all 32 de-identified profile-task files offline")
    parser.add_argument("--dependency-audit", nargs=2, metavar=("REPORT", "SHA256"),
                        help="Verify the complete pinned version audit against Git and both media, offline")
    parser.add_argument("--report", type=Path, help="Write the JSON report to a new file instead of stdout")
    parser.add_argument("--operator-notes", type=Path,
                        help="Write a private operator draft for this exact pair of media")
    parser.add_argument("--worksheet", type=Path, help="Create a blank offline F12 worksheet for this pair of media")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--workday", type=Path, help="Inspect an independent F12 record")
    group.add_argument("--template", type=Path, help="Create an empty F12 form specific to these media")
    os.umask(0o077)
    try:
        args = parser.parse_args()
        if args.worksheet and args.workday:
            raise ValueError("Choose a blank worksheet or an observed workday")
        destinations = [p for p in (args.report, args.operator_notes, args.template, args.worksheet) if p is not None]
        if (any(os.path.lexists(p) or not p.parent.is_dir() for p in destinations)
                or len({p.resolve() for p in destinations}) != len(destinations)):
            raise ValueError("Choose distinct new files in existing directories")
        result = review(args)
        report = (json.dumps(result, sort_keys=True, indent=2) + "\n").encode("utf-8")
        if args.worksheet:
            from workday_sheet import worksheet
            content = worksheet(result["candidate"])
            with args.worksheet.open("x", encoding="utf-8", newline="\n") as output:
                output.write(content)
        if args.operator_notes:
            from operator_notes import draft
            notes = draft(result, hashlib.sha256(report).hexdigest())
            with args.operator_notes.open("x", encoding="utf-8") as output:
                output.write(notes)
        if args.report:
            with args.report.open("xb") as output:
                output.write(report)
    except (KeyError, TypeError, ValueError, OSError, RuntimeError) as error:
        parser.error(f"Invalid or incomplete evidence ({type(error).__name__}) {error}")
    if not args.report:
        sys.stdout.buffer.write(report)
    return int(bool(result["pending"]))


if __name__ == "__main__":
    raise SystemExit(main())
