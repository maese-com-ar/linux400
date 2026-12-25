#!/usr/bin/env python3
"""Recheck a saved N03–N05 run and show per-round variation alongside the original budgets."""
import argparse
import json
import os
from pathlib import Path
from statistics import median
import subprocess

from test_installed_capacity import BUDGET_MS, percentile, stability, verify


def breakdown(witness):
    """Describe verified measurements. The N04 decision uses all samples of each operation."""
    previous = 0
    rows = []
    for number, wave in enumerate(witness["rounds"], 1):
        last = wave["last"]
        rolled_back = last // 4 - previous // 4
        row = dict(round=number, jobs=len(wave["completed"]), transactions=last - previous,
                   committed=last - previous - rolled_back, rolled_back=rolled_back,
                   resource_samples=len(wave["trace"]), latency={})
        previous = last
        for key, limit in BUDGET_MS.items():
            samples = wave["samples"][key]
            p95 = percentile(samples)
            row["latency"][key] = dict(samples=len(samples), p95_ms=p95, max_ms=max(samples) / 1e6,
                                       over_limit=sum(ns > limit * 1_000_000 for ns in samples),
                                       p95_exceeded=p95 > limit)
        if trace := wave["trace"]:
            row["resources"] = dict(
                runtime_median_kib=median(item["runtime_kib"] for item in trace),
                available_low_kib=min(item["available_kib"] for item in trace),
                data_free_low_bytes=min(item["data_free"] for item in trace),
                catalog_free_low_bytes=min(item["catalog_free"] for item in trace),
            )
        rows.append(row)
    return rows


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--iso", required=True, type=Path)
    parser.add_argument("--install", required=True, type=Path)
    parser.add_argument("--evidence-dir", required=True, type=Path)
    parser.add_argument("--seconds", required=True, type=int, help="Original requested load duration")
    parser.add_argument("--quick", action="store_true", help="Original run used the reduced data set")
    args = parser.parse_args(argv)
    if not 0 <= args.seconds <= 86_400:
        parser.error("Expected 0..86400 seconds")
    plan = dict(seconds=args.seconds, records=4000 if args.quick else 1_000_000, spool=20 if args.quick else 1000)
    try:
        result = verify(args.iso.resolve(strict=True), args.install.resolve(strict=True),
                        args.evidence_dir.resolve(strict=True), plan)
        review = stability(result)
        witness = result["witness"]
        report = dict(source_commit=result["source_commit"], iso_sha256=result["iso_sha256"],
                      log_sha256=result["log_sha256"], plan=plan, elapsed_ns=witness["elapsed_ns"],
                      budget_ms=BUDGET_MS, assessment=result["assessment"], stability=review,
                      rounds=breakdown(witness))
    except (OSError, KeyError, TypeError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        parser.error(str(error))
    print(json.dumps(report, indent=2, sort_keys=True, allow_nan=False))
    # Match --verify-only. A short run can meet N04 and still lack N05 coverage.
    if result["assessment"]["exceeded"] or (args.seconds == 86_400 and review["review"]):
        return 1
    return 0


if __name__ == "__main__":
    os.umask(0o077)
    raise SystemExit(main())
