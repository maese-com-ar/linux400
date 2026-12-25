#!/usr/bin/env python3
"""Single cold DTAQ capture/verify/fresh restore, actual private same-UID runtime."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import select
import shutil
import struct
import subprocess
from local_runtime_fixture import PrivateRuntime


C_SOURCE = r'''#include "L400API"
#include <stdio.h>
#include <string.h>
int main(void) {
 const char command[]="RCVDTAQ DTAQ(QGPL/BACKFIFO) RCVFMT(*HEX) MAXLEN(3)";
 if(l400_command_buffer((const unsigned char *)command,(uint32_t)strlen(command)))return 1;
 unsigned char value[4]={0xcc,0xcc,0xcc,0xcc};uint32_t length=99;
 if(l400_result_hex_field(0,0,4,value,3,&length)||length!=3||memcmp(value,"\0\xff\x80",3)||value[3]!=0xcc)return 2;
 puts("RESTORED_C_BINARY_OK");return 0;
}'''
CL_SOURCE = """PGM
DCL VAR(&H) TYPE(*CHAR) LEN(6) VALUE('old')
DCL VAR(&K) TYPE(*CHAR) LEN(2) VALUE('zz')
DCL VAR(&N) TYPE(*INT) LEN(4) VALUE(0)
RCVDTAQ DTAQ(QGPL/BACKKEY) KEYHEX(41) RCVFMT(*HEX) MAXLEN(3) HEXVAR(&H) KEYVAR(&K) LENVAR(&N)
SNDPGMMSG MSG(&H)
SNDPGMMSG MSG(&K)
SNDPGMMSG MSG(&N)
ENDPGM
"""


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--bin-dir", type=Path, required=True)
    p.add_argument("--evidence", type=Path, required=True)
    args = p.parse_args()
    if args.evidence.exists():
        p.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    report = {"result": "FAIL", "scope": "Actual UID, private runtime/C/CL, one sled0.34.7-default DTAQ at a time, same boot/NSS/platform, cold physical allocator/bytes and fresh restore. No PG/root/cross-store checkpoint, cross-host migration, foreign UID, power-loss/reboot, full/ARM64 or ISO acceptance", "checks": [], "operations": []}

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    rt = PrivateRuntime(binaries)
    try:
        with rt:
            source = rt.root
            marker = source / ".synthetic-dtaq-fixture"
            marker.write_bytes(b"linux400-test-only")
            marker.chmod(0o600)

            def operation(verb, *values, success=True):
                done = subprocess.run([str(binaries / "l400-dtaq-backup"), verb, *map(str, values)], env=rt.env, text=True, capture_output=True, timeout=30)
                report["operations"].append({"verb": verb, "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
                if (done.returncode == 0) != success:
                    raise AssertionError(report["operations"][-1])
                return json.loads(done.stdout) if success else done.stderr

            def receive(queue, *values, success=True):
                return rt.call("RCVDTAQ", f"DTAQ(QGPL/{queue})", "RCVFMT(*HEX)", *values, success=success)

            def count(queue, *values):
                return int(row(rt.call("DSPDTAQ", f"DTAQ(QGPL/{queue})", *values))["COUNT"])

            rt.call("CRTDTAQ", "DTAQ(QGPL/BACKFIFO)")
            rt.call("CRTDTAQ", "DTAQ(QGPL/BACKKEY)", "SEQ(*KEYED)", "KEYLEN(1)")
            rt.call("CRTDTAQ", "DTAQ(QGPL/BACKEMPTY)")
            rt.compile_member("BACKCL", CL_SOURCE)
            # The authenticated compiler accepts only explicitly selected SRC
            # headers, not ambient source-tree/native include directories.
            header = (Path(__file__).resolve().parents[2] / "libl400/include/l400_runtime.h").read_text()
            for member, content in [("L400API", header), ("BACKC", C_SOURCE)]:
                rt.call("ADDPFM", "FILE(QGPL/CTXSRC)", f"MBR({member})", "SRCTYPE(C)")
                revision = rt.call("L400SRC", "OP(READ)", "FILE(QGPL/CTXSRC)", f"MBR({member})")["tables"][0]["rows"][0][1]
                quoted = "'" + content.replace("'", "''") + "'"
                rt.call("L400SRC", "OP(WRITE)", "FILE(QGPL/CTXSRC)", f"MBR({member})", f"CONTENT({quoted})", f"REVISION({revision})")
            rt.call("CRTPGM", "PGM(QGPL/BACKC)", "SRCFILE(QGPL/CTXSRC)", "SRCMBR(BACKC)", "INCSRCFILE(QGPL/CTXSRC)", "INCSRCMBR(L400API)")
            for payload in ["00ff80", "410042", ""]:
                rt.call("SNDDTAQ", "DTAQ(QGPL/BACKFIFO)", f"DATAHEX('{payload}')")
            for key, payload in [("41", "00ff80"), ("42", "bb"), ("41", "aa"), ("43", "cc")]:
                rt.call("SNDDTAQ", "DTAQ(QGPL/BACKKEY)", f"KEYHEX({key})", f"DATAHEX({payload})")
            ids = {name: row(rt.call("DSPDTAQ", f"DTAQ(QGPL/{name})", *(["KEYHEX(41)"] if name == "BACKKEY" else [])))["ID"] for name in ["BACKFIFO", "BACKKEY", "BACKEMPTY"]}
            package = rt.directory / "fifo.bin"
            check("live runtime root lease rejects capture before output", "in use" in operation("capture", "--root", source, "--queue", "QGPL/BACKFIFO", "--output", package, success=False).lower() and not package.exists())
            rt.stop()
            probe = binaries / "examples/dtaq_cold_guard_probe"
            seeded = subprocess.run([str(probe), str(source), "QGPL/BACKEMPTY", "seed"], env=rt.env, text=True, capture_output=True, timeout=15)
            report["allocator_fixture"] = {"exit": seeded.returncode, "stdout": seeded.stdout, "stderr": seeded.stderr}
            check("actual sled allocator seeded above previous message IDs in marked synthetic fixture", seeded.returncode == 0 and "SEEDED=" in seeded.stdout and int(seeded.stdout.split("=")[1]) >= 9999)
            rt.start()
            rt.call("SNDDTAQ", "DTAQ(QGPL/BACKEMPTY)", "DATAHEX(abcd)")
            high = int(row(receive("BACKEMPTY"))["SEQUENCE"])
            check("high-ID queue is drained before backup", high >= 9999 and count("BACKEMPTY") == 0)
            rt.stop()
            holder = subprocess.Popen([str(probe), str(source), "QGPL/BACKFIFO", "hold"], env=rt.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            try:
                ready = select.select([holder.stdout], [], [], 10)[0]
                check("independent native sled holder acquires actual database lock", bool(ready) and holder.stdout.readline().strip() == "READY")
                check("cold capture rejects independent sled holder despite absent runtime", "in use" in operation("capture", "--root", source, "--queue", "QGPL/BACKFIFO", "--output", package, success=False).lower() and not package.exists())
            finally:
                _, errors = holder.communicate("release\n", timeout=10)
                report["native_holder"] = {"exit": holder.returncode, "stderr": errors}
            captures = {}
            packages = {}
            for name, filename, entries in [("BACKFIFO", "fifo.bin", 3), ("BACKKEY", "keyed.bin", 4), ("BACKEMPTY", "empty.bin", 0)]:
                path = rt.directory / filename
                captured = operation("capture", "--root", source, "--queue", f"QGPL/{name}", "--output", path)
                captures[name], packages[name] = captured, path
                check(name + " captures private complete physical bytes and logical count", path.stat().st_mode & 0o777 == 0o600 and captured["entries"] == entries and hashlib.sha256(path.read_bytes()).hexdigest() == captured["sha256"] and 0 < captured["physical_bytes"] <= 64 * 1024**2)
                check(name + " standalone staged verify preserves summary and ID allocator image", operation("verify", "--input", path, "--sha256", captured["sha256"]) == captured)
            original = package.read_bytes()
            operation("capture", "--root", source, "--queue", "QGPL/BACKFIFO", "--output", package, success=False)
            check("capture never clobbers an existing reviewed package", package.read_bytes() == original)
            operation("verify", "--input", package, "--sha256", "0" * 64, success=False)
            check("wrong expected hash rejected", True)
            length = struct.unpack("!Q", original[8:16])[0]
            manifest = json.loads(original[16:16 + length])
            physical = original[16 + length:]
            bad = rt.directory / "bad.bin"

            def changed(change, tail=physical):
                value = copy.deepcopy(manifest)
                change(value)
                encoded = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()
                bad.write_bytes(original[:8] + struct.pack("!Q", len(encoded)) + encoded + tail)
                bad.chmod(0o600)
                return hashlib.sha256(bad.read_bytes()).hexdigest()

            for label, mutation in [
                ("cross-boot identity", lambda m: m["identity"].update(boot="synthetic-foreign-boot")),
                ("NSS profile inventory", lambda m: m.update(profile_bindings=[["SYNTHETIC", None]])),
                ("platform", lambda m: m.update(platform="synthetic-foreign-platform")),
                ("unknown field", lambda m: m.update(unknown=True)),
                ("path traversal", lambda m: m["files"][1].update(path="../escaped")),
                ("physical capacity", lambda m: m["files"][1].update(bytes=64 * 1024**2 + 1)),
                ("duplicate physical path", lambda m: m["files"].append(m["files"][0])),
                ("logical digest", lambda m: m["logical"].update(sha256="0" * 64)),
            ]:
                digest = changed(mutation)
                operation("verify", "--input", bad, "--sha256", digest, success=False)
                check(label + " rejected despite recomputed outer hash", True)
            digest = changed(lambda m: None, physical + b"trailing")
            operation("verify", "--input", bad, "--sha256", digest, success=False)
            check("trailing physical payload rejected", True)
            corrupt = bytearray(original)
            corrupt[-1] ^= 1
            bad.write_bytes(corrupt)
            operation("verify", "--input", bad, "--sha256", hashlib.sha256(corrupt).hexdigest(), success=False)
            check("changed payload rejected under matching outer hash", True)
            # Match every outer/per-file checksum while corrupting sled's
            # own configuration CRC; this must reach staged engine validation.
            internal = bytearray(physical)
            offset = 0
            conf_entry = None
            for entry in manifest["files"]:
                if entry["path"] == "conf":
                    conf_entry = entry
                    internal[offset + entry["bytes"] - 1] ^= 1
                    conf_hash = hashlib.sha256(internal[offset:offset + entry["bytes"]]).hexdigest()
                offset += entry["bytes"]
            if conf_entry is None:
                raise AssertionError("Physical configuration missing")
            digest = changed(lambda m: next(entry for entry in m["files"] if entry["path"] == "conf").update(sha256=conf_hash), bytes(internal))
            error = operation("verify", "--input", bad, "--sha256", digest, success=False)
            check("self-consistent package hashes cannot hide corrupt sled configuration CRC", "config" in error.lower() or "crc" in error.lower())
            linked = rt.directory / "package-link"
            os.link(package, linked)
            operation("verify", "--input", package, "--sha256", captures["BACKFIFO"]["sha256"], success=False)
            linked.unlink()
            package.chmod(0o644)
            operation("verify", "--input", package, "--sha256", captures["BACKFIFO"]["sha256"], success=False)
            package.chmod(0o600)
            check("hardlinked or public package rejected", True)

            def copy_catalog(destination):
                destination.mkdir(mode=0o700)
                for library in ["QSYS", "QGPL"]:
                    shutil.copytree(source / library, destination / library, copy_function=shutil.copy2, ignore=lambda directory, names: [n for n in names if Path(directory) == source / "QGPL" and n in captures])

            mismatch = rt.directory / "mismatch"
            copy_catalog(mismatch)
            original_library_attrs = {name: os.getxattr(mismatch / "QGPL", name) for name in os.listxattr(mismatch / "QGPL")}
            os.setxattr(mismatch / "QGPL", "user.l400.text", b"synthetic changed library")
            operation("restore", "--root", mismatch, "--input", package, "--sha256", captures["BACKFIFO"]["sha256"], success=False)
            check("different independently restored library refuses publication", not (mismatch / "QGPL/BACKFIFO").exists())
            # Restore only this fixture's injected mismatch and reuse the same
            # independent catalog; a second full clone duplicates native PGMs.
            if "user.l400.text" in original_library_attrs:
                os.setxattr(mismatch / "QGPL", "user.l400.text", original_library_attrs["user.l400.text"])
            else:
                os.removexattr(mismatch / "QGPL", "user.l400.text")
            target = mismatch
            check("reviewed synthetic catalog restored exactly and reused without another clone", {name: os.getxattr(target / "QGPL", name) for name in os.listxattr(target / "QGPL")} == original_library_attrs and not (rt.directory / "restored").exists())
            collision = target / "QGPL/BACKFIFO"
            collision.symlink_to(rt.directory)
            operation("restore", "--root", target, "--input", package, "--sha256", captures["BACKFIFO"]["sha256"], success=False)
            check("symlink target never adopted or replaced", collision.is_symlink())
            collision.unlink()
            for name in captures:
                check(name + " restores whole absent queue with original catalog and logical summary", operation("restore", "--root", target, "--input", packages[name], "--sha256", captures[name]["sha256"]) == captures[name])
            inode = collision.stat().st_ino
            operation("restore", "--root", target, "--input", package, "--sha256", captures["BACKFIFO"]["sha256"], success=False)
            check("restore refuses existing queue without replacing unique state", collision.stat().st_ino == inode)
            rt.root = target
            rt.start()
            for name, expected in [("BACKFIFO", 3), ("BACKKEY", 2), ("BACKEMPTY", 0)]:
                args_for_key = ["KEYHEX(41)"] if name == "BACKKEY" else []
                view = row(rt.call("DSPDTAQ", f"DTAQ(QGPL/{name})", *args_for_key))
                check(name + " runtime opens original object ID and message count without replay", view["ID"] == ids[name] and int(view["COUNT"]) == expected)
            for order, search in [("EQ", "41"), ("NE", "00"), ("LT", "42"), ("LE", "41"), ("GT", "40"), ("GE", "41")]:
                received = row(receive("BACKKEY", f"KEYHEX({search})", f"KEYORDER({order})", "PEEK(*YES)", "MAXLEN(3)"))
                check(order + " restored keyed ordering/peek retains original binary head", received["KEYHEX"] == "41" and received["DATA_HEX"] == "00ff80" and count("BACKKEY", "KEYHEX(41)") == 2)
            check("restored native C CALL consumes exact FIFO binary bytes with canary", "RESTORED_C_BINARY_OK" in rt.call("CALL", "PGM(QGPL/BACKC)")["message"] and count("BACKFIFO") == 2)
            cl = rt.call("CALL", "PGM(QGPL/BACKCL)")["message"]
            check("restored native CL CALL returns local keyed encoded outputs once", "00ff80" in cl and "41" in cl and count("BACKKEY", "KEYHEX(41)") == 1)
            check("FIFO remaining binary and empty values retain original order", [row(receive("BACKFIFO"))["DATA_HEX"] for _ in range(2)] == ["410042", ""])
            check("keyed remaining equals retain original FIFO sequence", row(receive("BACKKEY", "KEYHEX(41)"))["DATA_HEX"] == "aa")
            rt.call("SNDDTAQ", "DTAQ(QGPL/BACKEMPTY)", "DATAHEX(ee)")
            next_id = int(row(receive("BACKEMPTY"))["SEQUENCE"])
            check("drained empty physical restore advances global ID beyond prebackup high water", next_id > high)
            rt.call("SNDDTAQ", "DTAQ(QGPL/BACKFIFO)", "DATAHEX(cafe)")
            rt.stop()
            rt.start()
            check("restart retains later messages and never resurrects consumed backup entries", count("BACKFIFO") == 1 and row(receive("BACKFIFO"))["DATA_HEX"] == "cafe" and count("BACKEMPTY") == 0 and count("BACKKEY", "KEYHEX(41)") == 0)
            check("independent other keyed values survive restore and consumption", row(receive("BACKKEY", "KEYHEX(42)"))["DATA_HEX"] == "bb" and row(receive("BACKKEY", "KEYHEX(43)"))["DATA_HEX"] == "cc")
            report["allocator_comparison"] = {"before_drained": high, "after_empty_restore": next_id}
            report["captures"] = captures
            report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
        raise
    finally:
        report["commands"] = rt.calls
        report["runtime_log"] = rt.runtime_log
        report["binaries_sha256"] = {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ["l400-runtime", "l400-dtaq-backup", "l400cmd", "clc", "c400c", "libl400.a", "examples/dtaq_cold_guard_probe"]}
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
