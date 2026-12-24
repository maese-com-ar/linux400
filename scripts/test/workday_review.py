"""Generate and assess de-identified F12 workday records. Never grants approval."""
import json
import re
from pathlib import Path

PROFILES = ("degraded", "full")
# Normal operation and the five separate incident exercises required by F12.
TASKS = {
    "A01": "operacion", "A02": "seguridad", "A03": "programacion",
    "A04": "programacion", "A05": "operacion", "A06": "programacion",
    "A07": "operacion", "A08": "seguridad", "A09": "operacion",
    "A10": "seguridad", "A11": "operacion",
    "A05-bloqueo": "operacion", "A08-denegacion": "seguridad",
    "A06-error": "programacion", "A09-perdida": "operacion", "A10-corte": "seguridad",
}
FLAGS = ("completed", "developer_help", "shell", "recognized")
COUNTS = ("steps", "seconds", "built_in_help", "unexpected_steps", "errors")


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("Duplicate field")
        result[key] = value
    return result


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"), object_pairs_hook=unique_keys)


def template(candidate):
    participant = {"code": None, "roles": [], "experienced": None, "independent": None}
    return {
        "format": 1, "candidate": candidate,
        "participants": [dict(participant, roles=[role]) for role in sorted(set(TASKS.values()))],
        "observations": [
            dict(profile=profile, task=task, code=None, evidence_sha256=None,
                 **dict.fromkeys(FLAGS + COUNTS))
            for profile in PROFILES for task in TASKS
        ],
    }


def assess(record, candidate):
    """Check statements and count actual observations. Evidence contents require human review."""
    blank = template(candidate)
    if (set(record) != set(blank) or type(record["format"]) is not int or record["format"] != 1
            or record["candidate"] != candidate or not isinstance(record["participants"], list)
            or not isinstance(record["observations"], list)):
        raise ValueError("Wrong workday format or candidate")
    operators = {}
    for row in record["participants"]:
        if (set(row) != set(blank["participants"][0]) or not isinstance(row["code"], str)
                or not re.fullmatch(r"P[0-9]{3,6}", row["code"]) or row["code"] in operators
                or not isinstance(row["roles"], list) or not row["roles"]
                or not set(row["roles"]) <= set(TASKS.values()) or len(set(row["roles"])) != len(row["roles"])
                or row["independent"] is not True or row["experienced"] is not True):
            raise ValueError("Expected unique codes and independent, experienced participants")
        operators[row["code"]] = row["roles"]
    remaining = {(profile, task) for profile in PROFILES for task in TASKS}
    people = {p: set() for p in PROFILES}
    defects = []
    metrics = {p: dict.fromkeys(COUNTS + ("autonomous", "tasks"), 0) for p in PROFILES}
    for row in record["observations"]:
        if set(row) != set(blank["observations"][0]):
            raise ValueError("Incomplete workday observation")
        key = profile, task = row["profile"], row["task"]
        if (key not in remaining or TASKS[task] not in operators.get(row["code"], [])
                or any(type(row[field]) is not bool for field in FLAGS)
                or any(type(row[field]) is not int or row[field] < 0 for field in COUNTS)
                or min(row["steps"], row["seconds"]) == 0 or row["unexpected_steps"] > row["steps"]
                or not isinstance(row["evidence_sha256"], str)
                or not re.fullmatch("[0-9a-f]{64}", row["evidence_sha256"])):
            raise ValueError("Duplicate, unassigned or invalid task observation")
        remaining.remove(key)
        people[profile].add(row["code"])
        for field in COUNTS:
            metrics[profile][field] += row[field]
        metrics[profile]["tasks"] += 1
        metrics[profile]["autonomous"] += int(row["completed"] and not row["developer_help"])
        for field, expected in (("completed", True), ("shell", False), ("recognized", True)):
            if row[field] != expected:
                defects.append(f"{profile}/{task}/{field}")
    if remaining or any(len(codes) < 3 for codes in people.values()):
        raise ValueError("Each profile requires every exercise and at least three actual participants")
    for profile, stats in metrics.items():
        if 10 * stats["autonomous"] < 9 * stats["tasks"]:
            defects.append(f"{profile}/autonomy")
        stats["participants"] = len(people[profile])
    return {"metrics": metrics, "review": sorted(defects), "eligible_for_independent_review": not defects}
