"""Generate and assess de-identified F12 workday records. Never grants approval."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
import re
import stat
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


@contextmanager
def evidence_file(path):
    """Use only ordinary files, never follow a final link or wait on a FIFO."""
    before = path.lstat()
    if not stat.S_ISREG(before.st_mode) or not before.st_size:
        raise ValueError(f"Missing regular evidence for {path.name}")
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW), "rb") as stream:
        start = os.fstat(stream.fileno())
        if not os.path.samestat(before, start) or not stat.S_ISREG(start.st_mode):
            raise ValueError("Evidence changed before reading")
        yield stream
        after = path.lstat()
        if (not os.path.samestat(after, start) or before.st_ctime_ns != after.st_ctime_ns
                or after.st_size != start.st_size):
            raise ValueError("Evidence changed during reading")


def record_snapshot(path):
    with evidence_file(path) as stream:
        raw = stream.read(1024 * 1024 + 1)
        if len(raw) > 1024 * 1024:
            raise ValueError("Oversized workday form")
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_keys), hashlib.sha256(raw).hexdigest()


def evidence_index(folder):
    if folder.is_symlink() or not folder.is_dir():
        raise ValueError("Use an independent workday evidence directory")
    # The form never controls file paths. Do not index unreferenced notes or raw recordings.
    files = {}
    for profile in PROFILES:
        for task in TASKS:
            with evidence_file(folder / f"{profile}-{task}") as stream:
                files[profile, task] = hashlib.file_digest(stream, "sha256").hexdigest()
    return files


def check_workday(path, candidate, folder):
    record, record_hash = record_snapshot(path)
    result = assess(record, candidate)
    result["record_sha256"] = record_hash
    if folder is None:
        result["review"].append("evidence-unchecked")
        result["eligible_for_independent_review"] = False
        return result
    files = evidence_index(folder)
    for row in record["observations"]:
        if row["evidence_sha256"] != files[row["profile"], row["task"]]:
            raise ValueError(f"Workday evidence mismatch for {row['profile']}/{row['task']}")
    result["evidence"] = dict(checked=len(files), distinct=len(set(files.values())))
    return result


def validate_candidate(candidate):
    hashes = candidate["media_sha256"]
    if (set(candidate) != {"version", "source_commit", "media_sha256"}
            or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+-]{0,127}", candidate["version"])
            or not re.fullmatch("[0-9a-f]{40}", candidate["source_commit"])
            or set(hashes) != set(PROFILES) or hashes["full"] == hashes["degraded"]
            or not all(re.fullmatch("[0-9a-f]{64}", item) for item in hashes.values())):
        raise ValueError("Expected a form from the review of two distinct media")


def bind(form, folder, output):
    """Fill only empty digests on a copy. QA must supply every human observation."""
    record, _ = record_snapshot(form)
    validate_candidate(record["candidate"])
    files = evidence_index(folder)
    for row in record["observations"]:
        value = files[row["profile"], row["task"]]
        if row["evidence_sha256"] not in (None, value):
            raise ValueError("Existing evidence hash disagrees with the observation")
        row["evidence_sha256"] = value
    assess(record, record["candidate"])
    with output.open("x", encoding="utf-8") as stream:
        json.dump(record, stream, indent=2)
        stream.write("\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--form", required=True, type=Path)
    parser.add_argument("--files", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    try:
        bind(args.form, args.files, args.output)
    except (OSError, KeyError, ValueError, TypeError) as error:
        parser.error(f"Invalid workday evidence ({type(error).__name__}): {error}")
