#!/usr/bin/env python3
"""Private native unsigned PTF construction; no extraction, apply, keys or containers."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import tarfile
import tempfile
import tomllib


def sha(value):
    return hashlib.sha256(value).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binary = args.bin_dir.resolve() / "l400-ptf-create"
    report = {"result": "FAIL", "scope": "Native creator in private TMPDIR/output directories with synthetic files, direct archive inspection only; no signature/key generation/trust/verification/application/rollback/HTTP/host destination or container qualification", "binary_sha256": sha(binary.read_bytes()), "checks": [], "commands": []}

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with tempfile.TemporaryDirectory(prefix="l400-ptf-native-") as directory:
            root = Path(directory)
            temporary = root / "tmp"
            temporary.mkdir(mode=0o700)
            fixed = temporary / "ptf-create"
            fixed.mkdir(mode=0o700)
            sentinel = fixed / "sentinel"
            sentinel.write_bytes(b"REGENERABLE-SYNTHETIC-SENTINEL")
            env = dict(os.environ, TMPDIR=str(temporary))
            alpha, beta = root / "alpha", root / "beta"
            alpha.write_bytes(b"synthetic\x00\xffpayload")
            beta.write_bytes(b"another synthetic file\n")
            alpha.chmod(0o400)
            source_state = lambda p: (sha(p.read_bytes()), p.stat().st_mode, p.stat().st_mtime_ns, p.stat().st_ctime_ns)
            original_sources = [source_state(alpha), source_state(beta)]
            target = root / "not-installed" / "explicit"
            specs = [f"{alpha}:{target}:640", f"{beta}:/l400/QGPL/BETA:000"]
            prefix = ["--id", "PTFNATIVE", "--name", 'Fix "read" \\ José', "--target-version", "0.2.1"]

            def command(output, files=specs, extra=()):
                return [*prefix, "--files", *files, "--output", str(output), *extra]

            def run(arguments, expected=0):
                done = subprocess.run([str(binary), *map(str, arguments)], env=env, capture_output=True, text=True, timeout=20)
                record = {"argv": [str(binary), *map(str, arguments)], "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr}
                report["commands"].append(record)
                if done.returncode != expected:
                    raise AssertionError(record)
                return done

            def inspect(path):
                result = {}
                with tarfile.open(path) as archive:
                    for member in archive.getmembers():
                        assert member.isfile() and not member.issym() and not member.islnk()
                        assert not member.name.startswith("/") and ".." not in member.name.split("/")
                        assert member.uid == member.gid == member.mtime == 0
                        result[member.name] = {"mode": member.mode, "data": archive.extractfile(member).read()}
                return result

            output = root / "first.tar.gz"
            done = run(command(output))
            entries = inspect(output)
            manifest = tomllib.loads(entries["manifest.toml"]["data"].decode())
            check("actual CLI creates only an explicitly unsigned staging artifact", "Unsigned staging archive" in done.stdout and "requires independent trusted signature" in manifest["package"]["description"])
            check("explicit destinations and UTF8 quoted metadata survive valid TOML", manifest["files"] == {"alpha": str(target), "beta": "/l400/QGPL/BETA"} and manifest["package"]["name"] == 'Fix "read" \\ José')
            check("absent release date remains empty instead of a fabricated historical date", manifest["package"]["release_date"] == "")
            check("payload bytes and declared0640/000 modes are exact without installation", entries["files/alpha"] == {"mode": 0o640, "data": alpha.read_bytes()} and entries["files/beta"] == {"mode": 0, "data": beta.read_bytes()} and not target.parent.exists())
            expected = {name: sha(value["data"]) for name, value in entries.items() if name != "checksum.sha256"}
            actual = {line.split("  ", 1)[1]: line.split("  ", 1)[0] for line in entries["checksum.sha256"]["data"].decode().splitlines()}
            check("checksum binds complete manifest and exact relative payload paths", actual == expected and entries["manifest.toml"]["mode"] == entries["checksum.sha256"]["mode"] == 0o644)
            check("source bytes, modes and mutation timestamps remain unchanged", original_sources == [source_state(alpha), source_state(beta)])
            check("owned fixed-name sentinel survives new unique staging and cleanup", sentinel.read_bytes() == b"REGENERABLE-SYNTHETIC-SENTINEL" and sorted(p.name for p in temporary.iterdir()) == ["ptf-create"])
            reverse = root / "reverse.tar.gz"
            run(command(reverse, list(reversed(specs))))
            check("archive bytes are reproducible across input order and private staging names", output.read_bytes() == reverse.read_bytes())
            dated = root / "dated.tar.gz"
            run(command(dated, extra=["--release-date", "2024-02-29", "--origin-version", "0.2.0"]))
            dated_manifest = tomllib.loads(inspect(dated)["manifest.toml"]["data"].decode())
            check("explicit valid release date and origin are preserved", dated_manifest["package"]["release_date"] == "2024-02-29" and dated_manifest["package"]["origin_version"] == "0.2.0")
            previous = root / "previous.tar.gz"
            previous.write_bytes(b"PREVIOUS-OUTPUT")
            run(command(previous), 1)
            check("preexisting output is never truncated or replaced", previous.read_bytes() == b"PREVIOUS-OUTPUT")
            linked = root / "output-link"
            linked.symlink_to(previous)
            run(command(linked), 1)
            check("output symlink and its target remain unchanged", linked.is_symlink() and previous.read_bytes() == b"PREVIOUS-OUTPUT")
            hard_output = root / "output-hard"
            os.link(previous, hard_output)
            run(command(hard_output), 1)
            check("output hardlink and original content remain unchanged", hard_output.read_bytes() == previous.read_bytes() == b"PREVIOUS-OUTPUT")

            missing, symbolic, fifo, directory_source, hard, sparse, sock_path = [root / name for name in ["missing", "symbolic", "pipe", "source-dir", "hard", "oversized", "socket"]]
            symbolic.symlink_to(alpha)
            os.mkfifo(fifo, 0o600)
            directory_source.mkdir(mode=0o700)
            hard.write_bytes(b"synthetic-hardlink")
            os.link(hard, root / "hard-alias")
            with sparse.open("wb") as stream:
                stream.truncate(256 * 1024 * 1024 + 1)
            endpoint = socket.socket(socket.AF_UNIX)
            try:
                endpoint.bind(str(sock_path))
                for i, source in enumerate([missing, symbolic, fifo, directory_source, hard, sparse, sock_path]):
                    refused = root / f"refused-{i}.tar.gz"
                    run(command(refused, [f"{source}:/never-installed"]), 1)
                    check("unsafe/missing source rejects promptly without output: " + source.name, not refused.exists() and sentinel.exists())
            finally:
                endpoint.close()

            shared = root / "shared"
            shared.mkdir(mode=0o755)
            shared.chmod(0o755)
            run(command(shared / "package"), 1)
            check("nonprivate output parent is rejected without generating an archive", not (shared / "package").exists())
            alias_parent = root / "parent-alias"
            alias_parent.symlink_to(root, target_is_directory=True)
            run(command(alias_parent / "alias-output"), 1)
            check("symlinked output parent cannot redirect package publication", not (root / "alias-output").exists())

            for i, altered in enumerate([
                command(root / "bad") + ["--id", "OTHER"],
                command(root / "bad", [f"{alpha}:/dest:4755"]),
                command(root / "bad", [f"{alpha}:relative"]),
                command(root / "bad", [f"{alpha}:/a/../b"]),
                command(root / "bad", [f"{alpha}:/same", f"{beta}:/same"]),
                command(root / "bad") + ["--release-date", "2026-02-29"],
                prefix + ["--files", *specs],
                [],
            ]):
                run(altered, 2)
                check("invalid or ambiguous CLI returns usage2 without output: " + str(i), not (root / "bad").exists())
            help_result = run(["--help"])
            check("explicit help returns0 and explains staging scope", "Does not sign, install or apply" in help_result.stdout)

            same = root / "concurrent-same.tar.gz"
            with ThreadPoolExecutor(max_workers=2) as pool:
                futures = [pool.submit(subprocess.run, [str(binary), *command(same)], env=env, capture_output=True, text=True, timeout=20) for _ in range(2)]
                outcomes = [f.result() for f in futures]
            report["concurrent_same"] = [{"exit": d.returncode, "stdout": d.stdout, "stderr": d.stderr} for d in outcomes]
            check("concurrent creators publish one complete package without clobber", sorted(d.returncode for d in outcomes) == [0, 1] and same.read_bytes() == output.read_bytes())
            with ThreadPoolExecutor(max_workers=2) as pool:
                outputs = [root / "parallel-a.tar.gz", root / "parallel-b.tar.gz"]
                outcomes = list(pool.map(lambda p: subprocess.run([str(binary), *command(p)], env=env, capture_output=True, text=True, timeout=20), outputs))
            check("independent concurrent staging never shares or deletes another workspace", all(d.returncode == 0 for d in outcomes) and all(p.read_bytes() == output.read_bytes() for p in outputs) and sentinel.exists())

            count_dir = root / "count"
            count_dir.mkdir(mode=0o700)
            many = []
            for i in range(128):
                path = count_dir / f"file{i:03}"
                path.write_bytes(bytes([i]))
                many.append(f"{path}:/l400/QGPL/F{i:03}")
            maximum = root / "128-files.tar.gz"
            run(command(maximum, many))
            check("128-file bound accepts a complete correctly mapped archive", len(inspect(maximum)) == 130)
            run(command(root / "129-files", many + [f"{alpha}:/extra"]), 2)
            check("129-file excess is rejected before publication", not (root / "129-files").exists())
            huge_specs = []
            for i in range(3):
                path = root / f"large{i}"
                with path.open("wb") as stream:
                    stream.truncate(256 * 1024 * 1024)
                huge_specs.append(f"{path}:/large/{i}")
            run(command(root / "total-excess", huge_specs), 1)
            check("512MiB aggregate limit rejects sparse metadata before payload copying", not (root / "total-excess").exists() and sorted(p.name for p in temporary.iterdir()) == ["ptf-create"])
            long_source = root / ("n" * 128)
            long_source.write_bytes(b"long-safe-name")
            long_output = root / "long.tar.gz"
            run(command(long_output, [f"{long_source}:/long-destination:600"]))
            check("maximum safe basename survives deterministic tar long-name handling", inspect(long_output)["files/" + long_source.name]["data"] == b"long-safe-name")
            check("all failures/concurrent runs preserve sentinel and leave no staging remnants", sorted(p.name for p in temporary.iterdir()) == ["ptf-create"] and not list(root.glob(".l400-ptf-output-*")) and not target.parent.exists())
            report["archive_sha256"] = sha(output.read_bytes())
            report["manifest"] = manifest
            report["archive_members"] = [{"name": name, "mode": value["mode"], "bytes": len(value["data"]), "sha256": sha(value["data"])} for name, value in entries.items()]
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")
    if report["result"] != "PASS":
        raise SystemExit(report.get("error", "FAIL"))


if __name__ == "__main__":
    main()
