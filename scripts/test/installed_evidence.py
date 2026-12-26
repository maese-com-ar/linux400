"""Required guest checks for a specific checkout, independent of submitted receipts."""
import json
from pathlib import Path

from workday_review import read, unique_keys


def expected(*sections):
    inventory = read(Path(__file__).with_name("fixtures") / "installed_checks.json")
    labels = []
    for section in sections:
        values = inventory[section]
        if not isinstance(values, list) or not values or not all(
                isinstance(label, str) and label.strip() and label.splitlines() == [label] for label in values):
            raise ValueError(f"Invalid check inventory for {section}")
        labels.extend(values)
    return labels


def transcript(lines, marker, *sections):
    """Require every ordered PASS line before the one final guest statement."""
    positions = [index for index, line in enumerate(lines) if line.startswith(marker)]
    if len(positions) != 1:
        raise ValueError("Expected exactly one guest result")
    end = positions[0]
    if any(line.startswith(("PASS ", "FAIL ", "Traceback (most recent call last):"))
           for line in lines[end + 1:]):
        raise ValueError("Unexpected result after guest statement")
    observed = []
    for line in lines[:end]:
        if line.startswith(("FAIL ", "Traceback (most recent call last):")):
            raise ValueError("Guest failure in transcript")
        if line.startswith("PASS "):
            observed.append(line[5:])
    required = expected(*sections)
    if observed != required:
        for index, (got, want) in enumerate(zip(observed, required), 1):
            if got != want:
                raise ValueError(f"Unexpected guest check #{index}, expected {want!r}, got {got!r}")
        raise ValueError(f"Expected {len(required)} guest checks, found {len(observed)}")
    return lines[end], observed


def application(lines):
    line, checks = transcript(lines, '{"checks":', "application")
    witness = json.loads(line, object_pairs_hook=unique_keys)
    if witness != {"result": "PASS", "scope": "isolated installed userland with real local accounts",
                   "checks": checks}:
        raise ValueError("Mismatched guest application result")
    return witness
