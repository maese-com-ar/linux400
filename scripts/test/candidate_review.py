#!/usr/bin/env python3
"""Cross-check local RCs, load, disaster recovery and independent workday evidence."""
import argparse
import json
import os
from pathlib import Path
import re

from test_ci_iso_install import verify_digest, verify_receipt
from test_installed_capacity import stability, verify as verify_capacity
from test_installed_kernel import digest, verify as verify_kernel
from test_installed_orders import verify as verify_orders
from workday_review import PROFILES, assess, read, template, unique_keys


def archive(evidence, name, sha256):
    artifacts = evidence / "artifacts"
    rows = {}
    for line in (evidence / "SHA256SUMS").read_text().splitlines():
        match = re.fullmatch(r"([a-f0-9]{64})  ([A-Za-z0-9][A-Za-z0-9._+-]*)", line)
        if not match or match[2] in rows:
            raise ValueError("Malformed archive manifest")
        rows[match[2]] = match[1]
    if (artifacts.is_symlink() or rows.get(name) != sha256
            or not {"BOOTX64.EFI", "vmlinuz"} <= rows.keys()
            or not any(n.startswith("initramfs-") and n.endswith(".img") for n in rows)
            or {p.name for p in artifacts.iterdir()} != set(rows)):
        raise ValueError("Incomplete boot archive")
    for leaf, expected in rows.items():
        path = artifacts / leaf
        if path.is_symlink() or not path.is_file() or not path.stat().st_size or digest(path) != expected:
            raise ValueError(f"Changed boot artifact {leaf}")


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
    archive(directory, iso.name, info["iso_sha256"])
    install = directory / "install-qemu"
    verify_receipt(install, iso, info["iso_sha256"], info["source_commit"],
                   require_kernel=profile == "full", require_terminals=True,
                   require_recovery=True, require_maintenance=True, require_console=True)
    report = read(install / "summary.json")
    if profile == "full":
        policy = verify_kernel(directory / "installed-kernel", report, install / "guest.qcow2")
        if policy["kernel_sha256"] != digest(directory / "artifacts/vmlinuz"):
            raise ValueError("Diskless policy test used a different kernel")
    else:
        if report.get("catalog_pool_guid"):
            raise ValueError("Kernel profile mismatch")
        verify_orders(directory / "installed-orders", info["iso_sha256"])
    return info, iso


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
    if bool(report.get("catalog_pool_guid")) != (profile == "full"):
        raise ValueError("Upgrade profile mismatch")
    target = candidate["source_commit"], candidate["iso_sha256"]
    verify_receipt(work, old_media, pin, commit, require_kernel=profile == "full",
                   require_recovery=True, upgrade=target)
    transfer = report["recovery"]
    return {"source_commit": commit, "iso_sha256": pin,
            "before": transfer["prepare"]["levels"], "after": transfer["recheck"]["levels"],
            "rollback": transfer["compare"]["levels"], "application": transfer["prepare"]["digest"]}


def review(args):
    result = {"pending": [], "profiles": {}}
    records = {}
    for profile in PROFILES:
        directory = getattr(args, profile)
        info, iso = receipt(directory, profile)
        records[profile] = info
        outcome = result["profiles"][profile] = {}
        upgrade = getattr(args, f"upgrade_{profile}")
        if upgrade:
            outcome["upgrade"] = transition(upgrade, profile, info)
        else:
            result["pending"].append(f"{profile}/A10-upgrade")
        capacity = getattr(args, f"capacity_{profile}")
        reference = getattr(args, f"reference_{profile}")
        if capacity:
            plan = {"records": 1_000_000, "spool": 1000, "seconds": 86400}
            verified = verify_capacity(iso, directory / "install-qemu", capacity, plan)
            outcome["load"] = verified["assessment"]
            outcome["stability"] = stability(verified)
            if outcome["stability"]["review"]:
                result["pending"].append(f"{profile}/N03-N05")
        else:
            result["pending"].append(f"{profile}/N03-N05")
        if reference:
            verify_receipt(reference, iso, info["iso_sha256"], info["source_commit"],
                           require_kernel=profile == "full", require_reference=True)
            report = read(reference / "summary.json")
            if bool(report.get("catalog_pool_guid")) != (profile == "full"):
                raise ValueError("Recovery profile mismatch")
            outcome["disaster"] = report["recovery"]["reference"]
        else:
            result["pending"].append(f"{profile}/N06")
    candidate = result["candidate"] = identify(records)
    if args.workday:
        result["workday"] = assess(read(args.workday), candidate)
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
        parser.add_argument(f"--capacity-{profile}", type=Path, help="Reference capacity evidence with 86400 seconds")
        parser.add_argument(f"--reference-{profile}", type=Path, help="10 GiB disaster recovery evidence")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--workday", type=Path, help="Inspect an independent F12 record")
    group.add_argument("--template", type=Path, help="Create an empty F12 form specific to these media")
    os.umask(0o077)
    try:
        result = review(parser.parse_args())
    except (KeyError, TypeError, ValueError, OSError, RuntimeError) as error:
        parser.error(f"Invalid or incomplete evidence ({type(error).__name__}) {error}")
    print(json.dumps(result, sort_keys=True, indent=2))
    return int(bool(result["pending"]))


if __name__ == "__main__":
    raise SystemExit(main())
