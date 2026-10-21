#!/usr/bin/env python3
"""Actual-UID private spool/writer component backup, independent restore and no replay."""
import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

from test_runtime_database import Session


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--restore-queues", action="store_true", help="Omit the fixture OUTQ and explicitly recover it through the catalog journal")
    parser.add_argument("--restore-libraries", action="store_true", help="Also omit the empty referenced library container and explicitly recover it with captured OUTQs only")
    args = parser.parse_args()
    args.restore_queues = args.restore_queues or args.restore_libraries
    library_name = "BACKLIB" if args.restore_libraries else "QGPL"
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    env = dict(os.environ)
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Actual UID, private authenticated synthetic writer, quiescent component capture/verify/fresh restore, explicit pending-only dispatch; no external effects archive, root/PG/messages/jobs checkpoint, cross-host/reboot, power-loss, foreign UID, ARM64/full or ISO acceptance", "checks": [], "responses": [], "operations": []}
    child = session = None

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-spool-backup-")))
            source = directory / "source"
            target = directory / "target"
            endpoint = directory / "runtime.sock"
            log = directory / "runtime.log"
            package = directory / "spool.json"
            subprocess.run([str(binaries / "l400-bootstrap"), "--root", str(source), "--quiet"], env=env, check=True, capture_output=True)
            source.chmod(0o700)
            marker = source / ".synthetic-spool-fixture"
            marker.write_bytes(b"linux400-test-only")
            marker.chmod(0o600)

            def stop():
                nonlocal child, session
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    try:
                        child.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait(timeout=5)
                    child = None

            cleanup.callback(stop)

            def start(root):
                nonlocal child, session
                with log.open("a") as stream:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint)], env=env, stdout=stream, stderr=stream)
                deadline = time.monotonic() + 10
                while session is None:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log.read_text())
                    try:
                        session = Session(endpoint)
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                assert session.info["uid"] == os.getuid()

            def call(command, *arguments, success=True):
                response = session.call(command, *arguments, succeeds=success, structured=True)
                report["responses"].append({"command": command, "arguments": arguments, "response": response})
                return response

            def row(response):
                table = response["tables"][0]
                return dict(zip(table["columns"], table["rows"][0]))

            def operation(verb, *arguments, success=True, queues=None, libraries=None):
                extra = []
                if verb == "restore":
                    if args.restore_queues if queues is None else queues:
                        extra.append("--restore-queues")
                    if args.restore_libraries if libraries is None else libraries:
                        extra.append("--restore-libraries")
                done = subprocess.run([str(binaries / "l400-spool-backup"), verb, *map(str, arguments), *extra], env=env, text=True, capture_output=True, timeout=20)
                report["operations"].append({"verb": verb, "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
                if (done.returncode == 0) != success:
                    raise AssertionError(report["operations"][-1])
                return json.loads(done.stdout) if success else done.stderr

            def spool_state(root):
                return json.loads((root / ".spool/state.json").read_text())

            def effects(root):
                path = root / ".spool/synthetic-output"
                return {p.name: p.read_bytes() for p in path.glob("*.json")} if path.exists() else {}

            def copy_catalog(destination):
                destination.mkdir(mode=0o700)
                # Independently restored library bytes/xattrs, never private
                # operational directories or rewritten IDs/authority metadata.
                for lib in ["QSYS", "QGPL", *([library_name] if args.restore_libraries else [])]:
                    shutil.copytree(source / lib, destination / lib, copy_function=shutil.copy2)
                shutil.copy2(marker, destination / marker.name)

            start(source)
            if args.restore_libraries:
                call("CRTLIB", f"LIB({library_name})")
            call("CRTOUTQ", f"OUTQ({library_name}/BACKOUT)")
            first = row(call("L400SPOOL", f"OUTQ({library_name}/BACKOUT)", "KEY(first)", "NAME(FIRST)", "TEXT('delivered ✓ report')"))
            origin = first["SESSION_ID"]
            call("L400CRTWTR", f"OUTQ({library_name}/BACKOUT)", "WTR(BACKWTR)", "DEST(FIXSINK)")
            call("L400RUNWTR", "WTR(BACKWTR)")
            check("real synthetic writer delivers first spool and stops", row(call("DSPSPLF", f"SPLF({first['NUMBER']})"))["STATE"] == "Delivered" and row(call("L400DSPWTR", "WTR(BACKWTR)"))["STATE"] == "Stopped")
            pending = row(call("L400SPOOL", f"OUTQ({library_name}/BACKOUT)", "KEY(pending)", "NAME(PENDING)", "TEXT('pending only')"))
            held = row(call("L400SPOOL", f"OUTQ({library_name}/BACKOUT)", "KEY(held)", "NAME(HELD)", "TEXT('held report')"))
            call("HLDSPOOL", f"SPLF({held['NUMBER']})")
            before = (source / ".spool/state.json").read_bytes()
            source_effects = effects(source)
            check("capture rejects live runtime before creating output", "in use" in operation("capture", "--root", source, "--output", package, success=False).lower() and not package.exists())
            stop()
            source_pending = source / ".catalog-pending/synthetic-backup-test"
            source_pending.parent.mkdir(exist_ok=True)
            source_pending.write_bytes(b"preserve pending catalog")
            blocked = directory / "pending-source.json"
            operation("capture", "--root", source, "--output", blocked, success=False)
            check("pending source catalog blocks capture without repair or output", source_pending.read_bytes() == b"preserve pending catalog" and not blocked.exists() and (source / ".spool/state.json").read_bytes() == before)
            source_pending.unlink()  # this private fixture's own marker only
            captured = operation("capture", "--root", source, "--output", package)
            checksum = captured["sha256"]
            check("capture private reviewed package and exact snapshot counts", package.stat().st_mode & 0o777 == 0o600 and hashlib.sha256(package.read_bytes()).hexdigest() == checksum and (captured["files"], captured["writers"], captured["queues"]) == (3, 1, 1))
            check("capture does not change source snapshot or effects", (source / ".spool/state.json").read_bytes() == before and effects(source) == source_effects)
            check("standalone verify accepts exact reviewed package", operation("verify", "--input", package, "--sha256", checksum) == captured)
            operation("verify", "--input", package, "--sha256", "0" * 64, success=False)
            check("wrong expected checksum rejected", True)
            original_package = package.read_bytes()
            operation("capture", "--root", source, "--output", package, success=False)
            check("capture never overwrites existing reviewed package", package.read_bytes() == original_package)

            changed = directory / "changed.json"

            def bad_package(change):
                value = json.loads(original_package)
                change(value)
                changed.write_text(json.dumps(value))
                changed.chmod(0o600)
                return hashlib.sha256(changed.read_bytes()).hexdigest()

            def foreign(value):
                value["identity"]["boot"] = "foreign-synthetic-boot"

            bad_hash = bad_package(foreign)
            operation("verify", "--input", changed, "--sha256", bad_hash, success=False)
            check("cross-domain identity rejected even with matching recomputed checksum", True)
            bad_hash = bad_package(lambda value: value.update(profile_bindings=[["SYNTHETIC", None]]))
            operation("verify", "--input", changed, "--sha256", bad_hash, success=False)
            check("catalog profile bindings cannot be replaced under recomputed checksum", True)
            bad_hash = bad_package(lambda value: value.update(format=2))
            operation("verify", "--input", changed, "--sha256", bad_hash, success=False)
            check("unsupported package format rejected", True)
            package.chmod(0o644)
            operation("verify", "--input", package, "--sha256", checksum, success=False)
            package.chmod(0o600)
            linked = directory / "linked.json"
            os.link(package, linked)
            operation("verify", "--input", package, "--sha256", checksum, success=False)
            linked.unlink()
            check("public or hardlinked package rejected", True)

            mismatch = directory / "mismatch"
            copy_catalog(mismatch)
            os.setxattr(mismatch / library_name / "BACKOUT", "user.l400.auth", b"changed synthetic grant")
            operation("restore", "--root", mismatch, "--input", package, "--sha256", checksum, success=False)
            check("changed catalog authority blocks restore without publishing spool", not (mismatch / ".spool").exists())
            copy_catalog(target)
            if args.restore_queues:
                report["scope"] += "; explicit missing empty OUTQ recovery in matching cloned libraries using namespace journal; not SAVLIB or installed root recovery"
                carrier = target / library_name / "BACKOUT"
                source_carrier = source / library_name / "BACKOUT"
                expected_attrs = {name: os.getxattr(source_carrier, name) for name in os.listxattr(source_carrier)}
                assert carrier.read_bytes() == b""
                carrier.unlink()  # this private fixture's own captured empty clone only
                if args.restore_libraries:
                    report["scope"] += "; referenced private library container recovery with captured OUTQs only, not complete library backup"
                    library = target / library_name
                    expected_library_attrs = {name: os.getxattr(source / library_name, name) for name in os.listxattr(source / library_name)}
                    assert not list(library.iterdir())
                    library.rmdir()  # own now-empty dedicated library clone, source and package retained
                    operation("restore", "--root", target, "--input", package, "--sha256", checksum, success=False, libraries=False)
                    check("queue-only option still requires independently restored library", not library.exists() and not (target / ".spool").exists())
                    error = operation("restore", "--root", target, "--input", package, "--sha256", checksum, success=False, queues=False)
                    check("library CLI option requires explicit queue recovery opt-in", "required" in error.lower() and not library.exists())
                operation("restore", "--root", target, "--input", package, "--sha256", checksum, success=False, queues=False, libraries=False)
                check("strict default refuses missing OUTQ without partial spool", not carrier.exists() and not (target / ".spool").exists())
            target_pending = target / ".catalog-pending/synthetic-backup-test"
            target_pending.parent.mkdir(mode=0o700)
            target_pending.write_bytes(b"preserve pending catalog")
            operation("restore", "--root", target, "--input", package, "--sha256", checksum, success=False)
            check("pending target catalog blocks restore without repair or partial spool", target_pending.read_bytes() == b"preserve pending catalog" and not (target / ".spool").exists())
            target_pending.unlink()  # this private fixture's own marker only
            restored = operation("restore", "--root", target, "--input", package, "--sha256", checksum)
            if args.restore_queues:
                check("explicit recovery restores exact private OUTQ metadata and durable identity", carrier.read_bytes() == b"" and carrier.stat().st_mode & 0o7777 == 0o600 and carrier.stat().st_uid == os.getuid() and carrier.stat().st_gid == os.getgid() and {name: os.getxattr(carrier, name) for name in os.listxattr(carrier)} == expected_attrs)
                audit = [json.loads(path.read_text()) for path in (target / ".catalog-audit").glob("*.json")]
                check("catalog journal records captured catalog before spool with actual operator UID", len(audit) == 1 and audit[0]["command"] == "RSTSPOOL" and audit[0]["actor_uid"] == os.getuid() and [action["to"] for action in audit[0]["actions"]] == [library_name if args.restore_libraries else f"{library_name}/BACKOUT", ".spool"] and not list((target / ".catalog-pending").iterdir()))
                if args.restore_libraries:
                    check("private library container metadata and durable identity restored exactly", library.stat().st_mode & 0o7777 == 0o700 and library.stat().st_uid == os.getuid() and library.stat().st_gid == os.getgid() and {name: os.getxattr(library, name) for name in os.listxattr(library)} == expected_library_attrs)
                    check("recovered library contains only captured OUTQ", [path.name for path in library.iterdir()] == ["BACKOUT"])
            restored_state = spool_state(target)
            saved = json.loads(before)
            check("only physical directory anchors rebound", restored_state["inode"] != saved["inode"] and {k: v for k, v in restored_state.items() if k not in ["device", "inode"]} == {k: v for k, v in saved.items() if k not in ["device", "inode"]} and restored == captured)
            check("restore creates no effects or historical actor sessions", not effects(target) and not (target / ".scheduler").exists() and not (target / ".messages").exists())
            restored_bytes = (target / ".spool/state.json").read_bytes()
            operation("restore", "--root", target, "--input", package, "--sha256", checksum, success=False)
            check("repeat restore refuses to overwrite unique restored history", (target / ".spool/state.json").read_bytes() == restored_bytes)

            start(target)
            check("opening restored component never starts writers or repeats delivered effect", not effects(target) and row(call("L400DSPWTR", "WTR(BACKWTR)"))["STATE"] == "Stopped" and row(call("DSPSPLF", f"SPLF({first['NUMBER']})"))["STATE"] == "Delivered")
            retried = row(call("L400SPOOL", f"OUTQ({library_name}/BACKOUT)", "KEY(first)", "NAME(FIRST)", "TEXT('delivered ✓ report')"))
            check("admission dedup and original producer session remain exact", retried["NUMBER"] == first["NUMBER"] and retried["SESSION_ID"] == origin and retried["STATE"] == "Delivered")
            call("L400RUNWTR", "WTR(BACKWTR)")
            target_effects = effects(target)
            outputs = [json.loads(value) for value in target_effects.values()]
            check("explicit dispatch prints pending only with next claim number", len(outputs) == 1 and outputs[0]["content"] == "pending only" and outputs[0]["receipt"]["claim"]["number"] == saved["next_claim"] and outputs[0]["receipt"]["claim"]["spool"] == int(pending["NUMBER"]))
            check("held spool and prior delivered receipt remain intact", row(call("DSPSPLF", f"SPLF({held['NUMBER']})"))["STATE"] == "Held" and spool_state(target)["files"][0] == saved["files"][0])
            call("L400RUNWTR", "WTR(BACKWTR)")
            check("idle dispatch never repeats delivered output", effects(target) == target_effects)
            stop()
            start(target)
            check("restored component survives daemon restart with no replay", row(call("DSPSPLF", f"SPLF({pending['NUMBER']})"))["STATE"] == "Delivered" and effects(target) == target_effects)
            stop()
            check("independent source history and effect ledger remain byte-identical", (source / ".spool/state.json").read_bytes() == before and effects(source) == source_effects)
            report["result"] = "PASS"
    finally:
        report["passed"] = sum(c["status"] == "PASS" for c in report["checks"])
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
