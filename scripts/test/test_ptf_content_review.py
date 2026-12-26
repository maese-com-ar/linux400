#!/usr/bin/env python3
"""Run only the existing read-only inspection branch on a canonical own fixture."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    fixture = Path(__file__).resolve().parents[2] / "os400-tui/tests/fixtures/ptf-content-review.tgz.hex"
    data = bytes.fromhex(fixture.read_text())
    report = {"scope": "Actual readonly CLI, own synthetic archive; no writer/extraction/scripts/trust/key/install", "binary_sha256": hashlib.sha256(args.binary.read_bytes()).hexdigest(), "commands": [], "checks": []}

    def check(name, passed):
        report["checks"].append({"name": name, "PASS": bool(passed)})
        if not passed:
            raise AssertionError(name)

    def run(path, status, extra=()):
        command = [str(args.binary.resolve()), "--verify-staging", str(path), *extra]
        result = subprocess.run(command, capture_output=True, text=True)
        report["commands"].append({"argv": command, "rc": result.returncode, "stdout": result.stdout, "stderr": result.stderr})
        check("expected CLI status", result.returncode == status)
        return result

    try:
        with tempfile.TemporaryDirectory(prefix="l400-ptf-content-") as directory:
            root = Path(directory)
            path = root / "review.tgz"
            path.write_bytes(data)
            sentinel = root / "sentinel"
            sentinel.write_bytes(b"keep synthetic private bytes")
            before = (path.stat().st_mtime_ns, path.stat().st_ctime_ns, path.stat().st_mode)
            done = run(path, 0)
            check("unsigned/not-authorized summary retained", "signature=UNVERIFIED application=NOT_AUTHORIZED" in done.stdout)
            rows = []
            for line in done.stdout.splitlines()[1:]:
                match = re.fullmatch(r'Payload name=(".*") destination=(".*") mode=([0-7]{4}) bytes=(\d+) sha256=([a-f0-9]{64})', line)
                check("complete escaped payload row", match is not None)
                rows.append((json.loads(match[1]), json.loads(match[2]), match[3], int(match[4]), match[5]))
            expected = [
                ("alpha", "/l400/QGPL/A file", "0755", b"review-only\x00binary\xff"),
                ("empty", "/l400/QGPL/EMPTY", "0000", b""),
                ("z" * 128, "/l400/" + "界" * 1000 + "/END", "0640", b"never execute this payload"),
            ]
            check("all actual names/destinations/modes/sizes/hashes exact", rows == [(n, d, m, len(b), hashlib.sha256(b).hexdigest()) for n, d, m, b in expected])
            check("archive digest exact", "archive_sha256=" + hashlib.sha256(data).hexdigest() in done.stdout)
            check("readonly archive and private sentinel", path.read_bytes() == data and before == (path.stat().st_mtime_ns, path.stat().st_ctime_ns, path.stat().st_mode) and sentinel.read_bytes() == b"keep synthetic private bytes")
            corrupt = bytearray(data)
            corrupt[-8] ^= 1
            bad = root / "bad.tgz"
            bad.write_bytes(corrupt)
            refused = run(bad, 1)
            check("late CRC failure exposes no partial summary/payloads", not refused.stdout and "integrity failed" in refused.stderr)
            refused = run(path, 2, ("--unexpected",))
            check("ambiguous argv never enters writer", not refused.stdout and "usage error" in refused.stderr)
            report["result"] = "PASS"
    finally:
        args.evidence.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(json.dumps({"result": report["result"], "checks": len(report["checks"])}))


if __name__ == "__main__":
    main()
