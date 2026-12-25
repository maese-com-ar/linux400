#!/usr/bin/env python3
"""Readonly native D13A unsigned staging inspection. No extraction, keys or host effects."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tarfile
import tempfile
import time
import tomllib


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binary = args.bin_dir.resolve() / "l400-ptf-create"
    report = {"result": "FAIL", "scope": "Strict canonical D13A unsigned staging integrity only, actual native creator/reader, private synthetic files and mutations; no extraction/scripts/host destination/key generation/trust/apply/rollback/server/container/installed acceptance", "binary_sha256": sha(binary.read_bytes()), "checks": [], "commands": []}

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with tempfile.TemporaryDirectory(prefix="l400-ptf-integrity-") as directory:
            root = Path(directory)
            temporary = root / "tmp"
            temporary.mkdir(mode=0o700)
            sentinel = temporary / "sentinel"
            sentinel.write_bytes(b"PRIVATE-SYNTHETIC-SENTINEL")
            env = dict(os.environ, TMPDIR=str(temporary))
            alpha, beta = root / "alpha", root / "beta"
            alpha.write_bytes(b"synthetic\x00\xff\x80payload")
            beta.write_bytes(b"")
            target = root / "not-installed" / "alpha"

            def run(arguments, expected=0):
                started = time.monotonic()
                done = subprocess.run([str(binary), *map(str, arguments)], env=env, capture_output=True, text=True, timeout=15)
                record = {"argv": [str(binary), *map(str, arguments)], "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr, "elapsed_seconds": time.monotonic() - started}
                report["commands"].append(record)
                if done.returncode != expected:
                    raise AssertionError(record)
                return done

            def create(path, files):
                run(["--id", "PTFREAD", "--name", 'Fix "read" \\ José', "--target-version", "0.2.1", "--origin-version", "0.2.0", "--release-date", "2024-02-29", "--files", *files, "--output", path])

            output = root / "native.tar.gz"
            create(output, [f"{alpha}:{target}:640", f"{beta}:/l400/QGPL/BETA:000"])
            compressed = output.read_bytes()
            raw = gzip.decompress(compressed)
            with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
                members = {m.name: m for m in archive.getmembers()}
                manifest = archive.extractfile("manifest.toml").read()
                checksum = archive.extractfile("checksum.sha256").read()
            parsed = tomllib.loads(manifest.decode())
            expected = {"manifest.toml": sha(manifest), "files/alpha": sha(alpha.read_bytes()), "files/beta": sha(b"")}
            actual = {line.split("  ", 1)[1]: line.split("  ", 1)[0] for line in checksum.decode().splitlines()}
            check("Python TOML/bytes/hash oracle confirms actual creator inventory", parsed["files"] == {"alpha": str(target), "beta": "/l400/QGPL/BETA"} and actual == expected)
            before = (sha(compressed), output.stat().st_mtime_ns, output.stat().st_ctime_ns, output.stat().st_mode)
            done = run(["--verify-staging", output])
            fields = dict(re.findall(r"([a-z_][a-z_0-9]*)=([^;\s]+)", done.stdout))
            check("native canonical binary/empty payload and escaped UTF8 metadata verify", fields.get("id") == "PTFREAD" and fields.get("version") == "0.2.1" and fields.get("files") == "2" and fields.get("payload_bytes") == str(len(alpha.read_bytes())) and fields.get("archive_sha256") == sha(compressed))
            check("success explicitly leaves signature unverified and application unauthorized", "signature=UNVERIFIED application=NOT_AUTHORIZED" in done.stdout)
            check("inspection preserves archive bytes mode and mutation timestamps", before == (sha(output.read_bytes()), output.stat().st_mtime_ns, output.stat().st_ctime_ns, output.stat().st_mode))

            def pack(data):
                buffer = io.BytesIO()
                with gzip.GzipFile(fileobj=buffer, mode="wb", filename="", mtime=0, compresslevel=6) as stream:
                    stream.write(data)
                assert buffer.getvalue()[:10] == compressed[:10]
                return buffer.getvalue()

            def header_change(data, name, operation):
                result = bytearray(data)
                at = members[name].offset_data - 512
                header = bytearray(result[at:at + 512])
                operation(header)
                header[148:156] = b" " * 8
                header[148:156] = f"{sum(header):07o}".encode() + b"\x00"
                result[at:at + 512] = header
                return bytes(result)

            def field(offset, length, value):
                def replace(header):
                    header[offset:offset + length] = value.ljust(length, b"\x00")
                return replace

            def refused(label, data):
                path = root / f"bad-{len(report['checks'])}.tar.gz"
                path.write_bytes(data)
                original = sha(data)
                failed = run(["--verify-staging", path], 1)
                check(label, "integrity failed" in failed.stderr and "integrity PASS" not in failed.stdout and sha(path.read_bytes()) == original and not target.parent.exists())

            mutated = bytearray(raw)
            mutated[members["files/alpha"].offset_data] ^= 1
            refused("payload corruption fails complete hash inventory", pack(mutated))
            changed_hash = sha(bytes(mutated[members["files/alpha"].offset_data:members["files/alpha"].offset_data + members["files/alpha"].size]))
            updated = bytes(mutated).replace(expected["files/alpha"].encode(), changed_hash.encode())
            rewritten = root / "self-consistent-unsigned.tar.gz"
            rewritten.write_bytes(pack(updated))
            done = run(["--verify-staging", rewritten])
            check("self-consistent unkeyed rewrite is never misreported as authorized", "signature=UNVERIFIED application=NOT_AUTHORIZED" in done.stdout)
            changed_mode = root / "changed-unsigned-mode.tar.gz"
            changed_mode.write_bytes(pack(header_change(raw, "files/alpha", field(100, 8, b"0000777"))))
            done = run(["--verify-staging", changed_mode])
            check("permitted unsigned mode is structural only and not authenticated", "signature=UNVERIFIED application=NOT_AUTHORIZED" in done.stdout)
            refused("manifest changes fail even when paths remain syntactically valid", pack(raw.replace(b"0.2.1", b"0.2.2", 1)))
            refused("checksum case and exact inventory are strict", pack(raw.replace(expected["files/alpha"].encode(), expected["files/alpha"].upper().encode(), 1)))
            refused("missing or duplicated inventory paths fail", pack(raw.replace(b"  files/beta\n", b"  files/zeta\n", 1)))
            refused("noncanonical TOML quoting is rejected before trust claims", pack(raw.replace(b"[package]", b"[packagE]", 1)))
            refused("member traversal fails before any destination effect", pack(header_change(raw, "files/alpha", field(0, 100, b"../outside"))))
            refused("absolute member path is rejected", pack(header_change(raw, "files/alpha", field(0, 100, b"/tmp/outside"))))
            refused("duplicate payload member is rejected", pack(header_change(raw, "files/beta", field(0, 100, b"files/alpha"))))
            for kind, label in [(b"1", "hardlink"), (b"2", "symlink"), (b"3", "device"), (b"5", "directory"), (b"6", "FIFO"), (b"S", "GNU sparse"), (b"x", "PAX"), (b"g", "global PAX"), (b"K", "GNU longlink")]:
                refused(label + " member is rejected without extraction", pack(header_change(raw, "files/alpha", field(156, 1, kind))))
            refused("setid or sticky payload mode fails", pack(header_change(raw, "files/alpha", field(100, 8, b"0004755"))))
            refused("nonzero archive owner metadata fails", pack(header_change(raw, "files/alpha", field(108, 8, b"0000001"))))
            refused("header declaring >256MiB rejects before payload allocation", pack(header_change(raw, "files/alpha", field(124, 12, f"{256 * 1024**2 + 1:011o}".encode()))))
            refused("header declaring >1MiB manifest rejects before metadata allocation", pack(header_change(raw, "manifest.toml", field(124, 12, f"{1024**2 + 1:011o}".encode()))))
            refused("header declaring >64KiB checksum rejects before metadata allocation", pack(header_change(raw, "checksum.sha256", field(124, 12, f"{64 * 1024 + 1:011o}".encode()))))
            damaged_header = bytearray(raw)
            damaged_header[0] ^= 1
            refused("tar checksum damage fails", pack(damaged_header))
            damaged_padding = bytearray(raw)
            damaged_padding[members["files/alpha"].offset_data + members["files/alpha"].size] = 1
            refused("nonzero payload padding fails", pack(damaged_padding))
            refused("missing listed payload fails", pack(raw[:members["files/beta"].offset_data - 512] + b"\x00" * 1024))
            refused("unlisted extra member fails", pack(raw[:-1024] + raw[members["files/beta"].offset_data - 512:members["files/beta"].offset_data] + raw[-1024:]))
            refused("additional tar padding beyond exact format fails", pack(raw + b"\x00" * 512))
            refused("incomplete tar end marker fails", pack(raw[:-512]))
            for count in [1, 8, len(compressed) // 2]:
                refused(f"truncated gzip by{count} bytes fails", compressed[:-count])
            damaged_crc = bytearray(compressed)
            damaged_crc[-8] ^= 1
            refused("gzip CRC corruption fails after all member hashes", damaged_crc)
            refused("concatenated gzip members fail", compressed + compressed)
            refused("trailing compressed bytes fail", compressed + b"\x00")
            optional_header = bytearray(compressed)
            optional_header[3] = 8
            refused("optional gzip names rejected before unbounded metadata parsing", optional_header)

            long_source = root / ("z" * 128)
            long_source.write_bytes(b"long-name\x00payload")
            long_output = root / "long.tar.gz"
            create(long_output, [f"{long_source}:/l400/QGPL/LONG:777"])
            done = run(["--verify-staging", long_output])
            check("actual maximum128-byte basename GNU longname verifies", "files=1" in done.stdout)
            dash_source = root / "--payload"
            dash_source.write_bytes(b"safe-token-basename")
            dash_output = root / "dash.tar.gz"
            create(dash_output, [f"{dash_source}:/l400/QGPL/DASH:644"])
            done = run(["--verify-staging", dash_output])
            check("valid basename beginning with double dash remains a file token", "files=1" in done.stdout)
            long_raw = bytearray(gzip.decompress(long_output.read_bytes()))
            with tarfile.open(fileobj=io.BytesIO(long_raw), mode="r:") as archive:
                long_member = archive.getmember("files/" + long_source.name)
            long_raw[long_member.offset + 512] = ord("/")
            refused("tampered GNU longname cannot redirect expected member", pack(long_raw))

            many = []
            for index in range(128):
                source = root / f"input{index:03}"
                source.write_bytes(bytes([index]))
                many.append(f"{source}:/l400/QGPL/FILE{index:03}:600")
            many_output = root / "many.tar.gz"
            create(many_output, list(reversed(many)))
            done = run(["--verify-staging", many_output])
            check("actual128 sorted files verify with complete independent inventory", "files=128 payload_bytes=128" in done.stdout)

            alias, hard, fifo, directory_input, sparse, sock_path = [root / name for name in ["alias", "hard", "fifo", "dir", "sparse", "socket"]]
            alias.symlink_to(output)
            hard.write_bytes(compressed)
            os.link(hard, root / "hard-alias")
            os.mkfifo(fifo, 0o600)
            directory_input.mkdir(mode=0o700)
            with sparse.open("wb") as stream:
                stream.truncate(513 * 1024**2 + 1)
            endpoint = socket.socket(socket.AF_UNIX)
            try:
                endpoint.bind(str(sock_path))
                for path in [alias, hard, fifo, directory_input, sparse, sock_path, root / "missing"]:
                    done = run(["--verify-staging", path], 1)
                    check("unsafe or missing input rejects promptly: " + path.name, "integrity failed" in done.stderr and not target.parent.exists())
            finally:
                endpoint.close()
            for values in [["--verify-staging"], ["--verify-staging", output, "--id", "PTF1"], ["--verify-staging", "--output"], ["--verify-staging", output, "--verify-staging", output]]:
                done = run(values, 2)
                check("ambiguous inspection usage fails with exit2", "usage error" in done.stderr)
            with ThreadPoolExecutor(max_workers=4) as pool:
                results = list(pool.map(lambda _: run(["--verify-staging", output]), range(8)))
            check("concurrent readonly verifications retain exact archive digest", all(f"archive_sha256={sha(compressed)}" in done.stdout for done in results))
            check("no scripts extraction destination writes or shared temporary cleanup", not target.parent.exists() and sentinel.read_bytes() == b"PRIVATE-SYNTHETIC-SENTINEL" and sorted(p.name for p in temporary.iterdir()) == ["sentinel"] and before == (sha(output.read_bytes()), output.stat().st_mtime_ns, output.stat().st_ctime_ns, output.stat().st_mode))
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
