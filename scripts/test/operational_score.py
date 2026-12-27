"""Measure observed Linux/400 operator tasks, separately from release approval."""
import argparse
from fractions import Fraction
import json
from pathlib import Path

from workday_review import PROFILES, TASKS, check_workday, read, record_snapshot, validate_candidate

# Freeze this partition before the first session. Each task belongs to exactly
# one category. Changing the assignment requires a new method version.
METHOD = "linux400-operator-tasks-v1"
AREAS = {
    "terminal": ("A01", "A11"),
    "libraries": ("A02",),
    "jobs": ("A05", "A05-blocked"),
    "commands_and_messages": ("A06",),
    "spool": ("A07",),
    "authority": ("A08", "A08-denied"),
    "data": ("A04", "A06-error"),
    "programming": ("A03",),
    "recovery": ("A09", "A09-loss", "A10", "A10-interruption"),
}


def score(path, candidate, folder):
    validate_candidate(candidate)
    assignments = [task for group in AREAS.values() for task in group]
    if len(AREAS) != 9 or not all(AREAS.values()) or sorted(assignments) != sorted(TASKS):
        raise ValueError("Operator exercises changed. Review the frozen assessment method.")
    if folder is None:
        raise ValueError("Operator evidence required")
    record, digest = record_snapshot(path)
    checked = check_workday(path, candidate, folder)
    if checked["record_sha256"] != digest:
        raise ValueError("Operator record changed during verification")
    if checked["evidence"]["distinct"] != len(PROFILES) * len(TASKS):
        raise ValueError("Review duplicate evidence before reporting an operator score")
    results = {}
    for profile in PROFILES:
        observations = {row["task"]: row for row in record["observations"] if row["profile"] == profile}
        categories = {}
        total = Fraction()
        for area, tasks in AREAS.items():
            missed = []
            for task in tasks:
                row = observations[task]
                if not row["recognized"] or not row["completed"] or row["developer_help"] or row["shell"]:
                    missed.append(task)
            count = len(tasks) - len(missed)
            total += Fraction(count, len(tasks))
            categories[area] = dict(successful=count, tasks=len(tasks), missed=missed)
        exact = total / len(AREAS)
        results[profile] = dict(categories=categories, successful=sum(c["successful"] for c in categories.values()),
                                tasks=len(TASKS), fraction=str(exact), percent=round(float(exact * 100), 2),
                                participants=checked["metrics"][profile]["participants"])
    return dict(method=METHOD, candidate=candidate, record_sha256=digest, profiles=results,
                workday_review=checked["review"], scope="Observed operator tasks only. No release approval.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, required=True, help="Independent version, revision and ISO hashes")
    parser.add_argument("--workday", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    try:
        report = score(args.workday, read(args.candidate), args.evidence)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.error(str(error))
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
