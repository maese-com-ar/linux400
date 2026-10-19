#!/usr/bin/env python3
"""Actual non-root UID read-only loader/support diagnostics; synthetic metadata is never enforcement."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--basic", action="store_true", help="Also exercise the four-field legacy status path")
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    if os.geteuid() == 0:
        parser.error("This negative trust fixture requires an actual non-root UID")
    binaries = args.bin_dir.resolve()
    script = Path(__file__).resolve().parents[1] / "runtime/l400-support-report.sh"
    result = {"result": "FAIL", "scope": "Actual non-root UID, own private synthetic metadata and real read-only loader helper; no trusted root0/BPF links, actual protected ARM64, full profile, resource cgroup enforcement, ISO or host policy changes", "checks": [], "operations": []}

    def check(label, value):
        result["checks"].append({"label": label, "status": "PASS" if value else "FAIL"})
        if not value:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with tempfile.TemporaryDirectory(prefix="l400-platform-support-") as temporary:
            directory = Path(temporary)
            root, run = directory / "root", directory / "run"
            root.mkdir(mode=0o700)
            run.mkdir(mode=0o700)
            status = run / "loader-status"
            env = dict(os.environ, L400_RUN_DIR=str(run), L400_ROOT=str(root), L400_SERVICE_UID="999999", PATH=str(binaries) + os.pathsep + os.environ["PATH"])
            for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD"]:
                env.pop(key, None)

            def invoke(shell=False, arguments=(), success=True, environment=None, basic=False):
                command = ["/bin/sh", str(script), *arguments] if shell else [str(binaries / "l400-loader"), "--status" if basic else "--status-report", "--catalog-root", str(root), *arguments]
                done = subprocess.run(command, env=environment or env, text=True, capture_output=True, timeout=5)
                result["operations"].append({"command": command, "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr})
                if (done.returncode == 0) != success:
                    raise AssertionError(result["operations"][-1])
                fields = {}
                for line in done.stdout.splitlines():
                    key, value = line.split("=", 1)
                    if key in fields:
                        raise AssertionError("duplicate output " + key)
                    fields[key] = value
                return fields

            empty = invoke()
            check("missing status cannot certify enforcement and exposes current shared policy", empty["support_status_format"] == "1" and empty["loader_status_available"] == "no" and empty["loader_enforcement_ready"] == "no" and empty["expected_policy_version"] == "v2.6")
            if args.basic:
                invoke(basic=True, success=False)
                check("basic missing status preserves failure exit", True)
            # This real process witness is only fixture metadata in an untrusted
            # own-UID file. It does not own any BPF link or impersonate root0.
            stat = Path("/proc/self/stat").read_text().rsplit(")", 1)[1].split()
            boot = Path("/proc/sys/kernel/random/boot_id").read_text().strip()
            namespace = os.readlink("/proc/self/ns/pid")
            # Match runtime::process_instance's numeric PID-namespace inode.
            ns_inode = namespace.split("[", 1)[1].split("]", 1)[0]
            witness = f"{boot}:{ns_inode}:{os.getpid()}:{stat[19]}"
            state = {"mode": "full", "protection_active": "1", "phase": "active", "loader_instance": witness,
                     "service_uid": str(os.getuid()), "catalog_device": str(root.stat().st_dev), "catalog_inode": str(root.stat().st_ino),
                     "attached_hooks": empty["expected_hooks"], "policy_version": empty["expected_policy_version"], "runtime_version": "0.2.0", "ebpf_version": "0.2.0", "effective_mode": "degraded", "known_gaps": "synthetic-unqualified"}

            def write(values):
                status.write_text("".join(f"{key}={value}\n" for key, value in values.items()))
                status.chmod(0o600)

            write(state)
            original = status.read_bytes()
            before = status.stat()
            current = invoke()
            check("synthetic current policy and hooks match descriptors", current["loader_policy_ok"] == "yes" and current["loader_hooks_ok"] == "yes" and current["loader_catalog_ok"] == "yes")
            check("own UID live metadata never replaces root-owned trust", current["loader_status_trusted"] == "no" and current["loader_enforcement_ready"] == "no" and current["loader_protection_active"] == "no" and current["loader_full_permitted"] == "no")
            check("report is read-only for source bytes mode and inode", status.read_bytes() == original and status.stat().st_ino == before.st_ino and status.stat().st_mode == before.st_mode)
            if args.basic:
                basic = invoke(basic=True)
                check("basic preserves exactly four fields with untrusted protection zero", basic == {"mode": "full", "effective_mode": "degraded", "protection_active": "0", "phase": "active"})
                check("basic ignores configured service UID without mutating source", status.read_bytes() == original and status.stat().st_ino == before.st_ino and status.stat().st_mode == before.st_mode)
            write(dict(state, effective_mode="full", known_gaps="none"))
            forged = invoke()
            check("untrusted full and no-gap claims still report degraded", forged["loader_effective_mode"] == "degraded" and forged["loader_full_permitted"] == "no")
            if args.basic:
                basic = invoke(basic=True)
                check("basic untrusted full claim cannot become effective full", basic["effective_mode"] == "degraded" and basic["protection_active"] == "0")
            write(state)
            shell = invoke(True, ["--write"])
            check("shell consumes shared helper and refuses full on untrusted status", shell["expected_policy_version"] == "v2.6" and shell["loader_status_trusted"] == "no" and shell["phase3_enforcement_ready"] == "no" and shell["required_for_full"] == "no" and shell["effective_mode"] == "degraded")
            check("cgroup presence explicitly differs from runtime job enforcement", shell["cgroup_v2"] in ["yes", "no"] and shell["job_cgroup_enforcement"] == "not_integrated")
            unavailable = directory / "unavailable"
            unavailable.mkdir(mode=0o700)
            failing_helper = unavailable / "l400-loader"
            failing_helper.write_text("#!/bin/sh\nexit 23\n")
            failing_helper.chmod(0o700)
            missing_env = dict(env, PATH=str(unavailable) + os.pathsep + os.environ["PATH"])
            missing = invoke(True, environment=missing_env)
            check("unavailable helper cannot fall back to trusting raw status", missing["loader_status_trusted"] == "no" and missing["phase3_enforcement_ready"] == "no" and missing["loader_full_permitted"] == "no" and status.read_bytes() == original)
            profile = run / "support-profile"
            first_inode = profile.stat().st_ino
            invoke(True, ["--write"])
            check("regenerable support output replaced atomically with readable private-write mode", profile.stat().st_ino != first_inode and profile.stat().st_mode & 0o777 == 0o644 and status.read_bytes() == original and not list(run.glob(".support-profile-*")))

            for label, changes, expected in [
                ("old policy", {"policy_version": "phase3-v1"}, ("loader_policy_ok", "no")),
                ("old hooks", {"attached_hooks": "file_open,bprm_creds_from_file,bprm_check_security"}, ("loader_hooks_ok", "no")),
                ("different catalog", {"catalog_inode": "0"}, ("loader_catalog_ok", "no")),
                ("lost owner", {"loader_instance": "old:0:4294967295:0"}, ("loader_phase", "lost")),
            ]:
                write(dict(state, **changes))
                fields = invoke()
                check(label + " fails required diagnostic without enforcement", fields[expected[0]] == expected[1] and fields["loader_enforcement_ready"] == "no")
                if args.basic and label == "lost owner":
                    basic = invoke(basic=True)
                    check("basic invalidates lost process witness", basic["phase"] == "lost" and basic["protection_active"] == "0")
            for mode in ["dev", "degraded"]:
                write(dict(state, mode=mode, protection_active="0", phase="stopped", effective_mode=mode))
                fields = invoke(True)
                check(mode + " metadata remains useful without enforcement", fields["effective_mode"] == mode and fields["phase3_enforcement_ready"] == "no")
                if args.basic:
                    basic = invoke(basic=True)
                    check("basic " + mode + " metadata remains readable with protection zero", basic["mode"] == mode and basic["effective_mode"] == mode and basic["protection_active"] == "0")

            write(state)
            saved = status.read_bytes()
            status.unlink()
            unique = directory / "unique"
            unique.write_bytes(saved)
            unique.chmod(0o600)
            for kind in ["symlink", "hardlink", "fifo"]:
                if kind == "symlink":
                    status.symlink_to(unique)
                elif kind == "hardlink":
                    os.link(unique, status)
                else:
                    os.mkfifo(status, 0o600)
                check(kind + " status rejected promptly with source preserved", invoke()["loader_status_available"] == "no" and unique.read_bytes() == saved)
                if args.basic:
                    invoke(basic=True, success=False)
                    check("basic " + kind + " fails promptly without touching source", unique.read_bytes() == saved)
                status.unlink()
            write(state)
            with status.open("a") as stream:
                stream.write("mode=full\n")
            check("duplicate field cannot override report state", invoke()["loader_status_available"] == "no")
            if args.basic:
                invoke(basic=True, success=False)
                check("basic duplicate field remains failure", True)
            status.write_bytes(b"x" * 65537)
            check("oversized status rejected with bounded read", invoke()["loader_status_available"] == "no")
            write(state)
            profile.unlink()
            profile.symlink_to(unique)
            invoke(True, ["--write"], success=False)
            check("write refuses symlink target without touching unique bytes", profile.is_symlink() and unique.read_bytes() == saved)
            profile.unlink()
            os.link(unique, profile)
            invoke(True, ["--write"], success=False)
            check("write refuses hardlinked target without touching unique bytes", profile.stat().st_nlink == 2 and unique.read_bytes() == saved)
            result["source_sha256"] = hashlib.sha256(saved).hexdigest()
            result["result"] = "PASS"
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
