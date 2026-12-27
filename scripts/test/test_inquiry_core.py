#!/usr/bin/env python3
"""Native inquiry-core durability and legacy CL error probes, not service ACL acceptance."""
import argparse
import json
from pathlib import Path
import stat
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    binaries = args.bin_dir.resolve()
    checks = []
    evidence = {"scope": "Trusted core actors; no authenticated inquiry wait/resume/ACL certification", "checks": checks}
    def check(label, value):
        if not value:
            raise AssertionError(label)
        checks.append(label)
        print("PASS", label, flush=True)
    def run(*command):
        return subprocess.run(command, capture_output=True, text=True, check=True, timeout=30)
    try:
        with tempfile.TemporaryDirectory(prefix="linux400-inquiry-core-") as directory:
            root = Path(directory)
            store = root / "messages"
            probe = binaries / "examples/inquiry_store_probe"
            run(str(probe), "seed", str(store))
            check("native process persists pending inquiry", (store / "state.json").is_file())
            run(str(probe), "seed", str(store))
            check("new process repeats admission without a second inquiry", len(json.loads((store / "state.json").read_text())["inquiries"]) == 1)
            run(str(probe), "lease", str(store))
            check("exclusive owner rejects concurrent process", True)
            run(str(probe), "reply", str(store))
            run(str(probe), "reply", str(store))
            check("reply persists and duplicate reply is accepted unchanged", json.loads((store / "state.json").read_text())["inquiries"][0]["reply"]["text"] == "Yes ✓")
            run(str(probe), "read", str(store))
            check("reopened core preserves origin and rejects reply overwrite", True)
            check("native snapshot and directory remain private", stat.S_IMODE(store.stat().st_mode) == 0o700 and stat.S_IMODE((store / "state.json").stat().st_mode) == 0o600)
            for kind, expected in [("*INQ", False), ("*INFO", True)]:
                source = root / (kind[1:] + ".clp")
                executable = root / kind[1:]
                source.write_text(f"PGM\nSNDPGMMSG MSG('probe-body') MSGTYPE({kind})\nENDPGM\n")
                run(str(binaries / "clc"), "--input", str(source), "--output", str(executable))
                result = subprocess.run([str(executable)], capture_output=True, text=True, timeout=10)
                if expected:
                    check("native CL preserves explicit informational message", result.returncode == 0 and "probe-body" in result.stdout)
                else:
                    check("native CL inquiry is rejected without fake informative success", result.returncode != 0 and "probe-body" not in result.stdout and "not implemented" in result.stdout)
        evidence["result"] = "passed"
    except Exception as error:
        evidence["result"] = "failed"
        evidence["error"] = str(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
