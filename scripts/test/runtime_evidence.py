"""Preserve prior native integration evidence, including failed attempts."""
import argparse
import json
from pathlib import Path


def new_report(value):
    """Check declared outputs before starting any service. Publication is exclusive too."""
    path = Path(value)
    for parent in path.parents:
        if parent.is_symlink():
            raise argparse.ArgumentTypeError(f"Evidence directory is a link: {parent}")
    if path.is_symlink() or path.exists():
        raise argparse.ArgumentTypeError(f"Preserve existing evidence, choose a new path: {path}")
    return path


def check_order_outputs(report, *, entry=False, faults=False, races=False, close=False):
    """Reject stale receipts and side logs before running any stage of a multi-boot trial."""
    phases = ("initial", "orderly-reopen", "runtime-crash-reopen", "database-crash-reopen")
    suites = {}
    if close:
        suites["close"] = phases
    if races and faults:
        raise ValueError("Select one order-entry proof")
    if entry:
        suites["entry"] = ("initial",) if faults or races else phases
    if faults or races:
        new_report(report.with_name(f"{report.stem}-order-entry-candidate.json"))
        suites["entry-races" if races else "entry-faults"] = phases
    for name, labels in suites.items():
        for label in labels:
            path = new_report(report.with_name(f"{report.stem}-order-{name}-{label}.json"))
            new_report(path.with_suffix(".log"))


def write_report(path, data):
    new_report(path)
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8") as output:
        json.dump(data, output, indent=2)
        output.write("\n")
