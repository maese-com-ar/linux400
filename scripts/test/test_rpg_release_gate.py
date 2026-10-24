"""Release contracts/actual GNU diagnostics; no musl/full RC acceptance by fixtures."""
import importlib.util
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / "build/rpg_release.py"
SPEC = importlib.util.spec_from_file_location("rpg_release", SCRIPT)
REL = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(REL)
PKG = REL.PKG


def cargo_event(name="probe", path="/fixture/release/probe", opt="3"):
    return {"reason": "compiler-artifact", "target": {"name": name}, "executable": path, "filenames": [path],
            "profile": {"opt_level": opt, "debug_assertions": opt != "3", "test": False}}


def messages(event):
    return "\n".join(json.dumps(v) for v in [event, {"reason": "build-finished", "success": True}]) + "\n"


class ReleaseGateContracts(unittest.TestCase):
    def test_release_profile_requires_successful_unique_actual_cargo_shape(self):
        path, profile = REL.artifact(messages(cargo_event()), "probe", None)
        self.assertEqual(path, Path("/fixture/release/probe"))
        self.assertEqual(profile["opt_level"], "3")
        for text in [messages(cargo_event(opt="0")), messages(cargo_event(path="/fixture/debug/probe")),
                     messages(cargo_event()).replace('"success": true', '"success": false'),
                     messages(cargo_event()) + json.dumps(cargo_event()), ""]:
            with self.assertRaises(ValueError):
                REL.artifact(text, "probe", None)

    def test_runtime_source_inventory_includes_sql_session_and_rejects_changes(self):
        # Existing release constructor now consumes this crate through libl400.
        # Git reads are a fixed snapshot fixture; selection/hash checking is real.
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            snapshot = {
                "Cargo.toml": b'[workspace]\nmembers=["libl400"]\nexclude=["sql_session"]\n',
                "Cargo.lock": b"fixture registry pins\n",
                "libl400/Cargo.toml": b"fixture manifest\n",
                "libl400/src/lib.rs": b"pub mod embedded_sql;\n",
                "sql_session/Cargo.toml": b"fixture SQL session manifest\n",
                "sql_session/Cargo.lock": b"fixture SQL session pins\n",
                "sql_session/src/lib.rs": b"pub trait Driver {}\n",
            }
            for name, data in snapshot.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            commit = "1" * 40
            def git(argv, **kwargs):
                if argv[1:] == ["rev-parse", "HEAD"]:
                    return commit + "\n"
                if argv[1:] == ["ls-files"]:
                    return "\n".join(snapshot) + "\n"
                self.assertEqual(argv[:2], ["git", "show"])
                return snapshot[argv[2].split(":", 1)[1]]
            with mock.patch.object(REL.subprocess, "check_output", side_effect=git):
                _, inputs = REL.source_inputs(root)
                self.assertEqual(inputs["sql_session/src/lib.rs"], PKG.digest(snapshot["sql_session/src/lib.rs"]))
                self.assertIn("sql_session/Cargo.lock", inputs)
                (root / "sql_session/src/lib.rs").write_text("changed SQL driver\n")
                with self.assertRaisesRegex(ValueError, "Build input differs"):
                    REL.source_inputs(root)

    def receipt_fixture(self, directory):
        manifest = {"source_commit": "a" * 40, "rustc": {"host": "x86_64-unknown-linux-musl", "sha256": "b" * 64},
                    "files": {"bin/rpg400c": {"sha256": "1" * 64, "bytes": 64},
                              "lib/libl400_rpg_frontend.rlib": {"sha256": "2" * 64, "bytes": 65},
                              "lib/libl400.rlib": {"sha256": "3" * 64, "bytes": 66}}}
        receipt = {"schema": REL.RECEIPT, "result": "PASS", "profile": "release", "target": "x86_64-unknown-linux-musl",
                   "ELFs_executed": False, "source_commit": manifest["source_commit"], "source_inputs": {"Cargo.toml": "c" * 64},
                   "rustc": manifest["rustc"], "cargo": {"sha256": "9" * 64, "version": "cargo synthetic profile contract"}, "manifest_sha256": PKG.digest(PKG.canonical(manifest)), "artifacts": {}, "cargo_messages": {}}
        names = {"producer": "bin/rpg400c", "frontend": "lib/libl400_rpg_frontend.rlib", "runtime": "lib/libl400.rlib"}
        for role, (log, name, suffix) in REL.PROFILES.items():
            path = "/fixture/release/" + ("lib" + name + ".rlib" if suffix else name)
            event = cargo_event(name, path)
            data = messages(event).encode()
            (directory / log).write_bytes(data)
            receipt["cargo_messages"][log] = {"bytes": len(data), "sha256": PKG.digest(data)}
            receipt["artifacts"][role] = {**manifest["files"][names[role]], "cargo_profile": event["profile"]}
        path = directory / "release-receipt.json"
        path.write_bytes(PKG.canonical(receipt))
        return manifest, receipt, path

    def test_receipt_binds_profile_target_source_and_payload_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            manifest, receipt, path = self.receipt_fixture(Path(temporary))
            self.assertEqual(REL.receipt_check(path, manifest), receipt)
            for key, value in [("profile", "debug"), ("target", "aarch64-unknown-linux-musl"),
                               ("source_commit", "d" * 40), ("manifest_sha256", "e" * 64), ("ELFs_executed", True)]:
                modified = dict(receipt)
                modified[key] = value
                path.write_bytes(PKG.canonical(modified))
                with self.assertRaises(ValueError):
                    REL.receipt_check(path, manifest)

    def test_receipt_rejects_stale_cargo_log_and_changed_artifact_hash(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            manifest, receipt, path = self.receipt_fixture(directory)
            (directory / "cargo-core.jsonl").write_text("changed")
            with self.assertRaisesRegex(ValueError, "evidence hash"):
                REL.receipt_check(path, manifest)
            manifest, receipt, path = self.receipt_fixture(directory)
            receipt["artifacts"]["producer"]["sha256"] = "0" * 64
            path.write_bytes(PKG.canonical(receipt))
            with self.assertRaisesRegex(ValueError, "differs from package"):
                REL.receipt_check(path, manifest)

    def test_gate_rejects_package_built_from_other_sources_before_package_links(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            manifest, receipt, path = self.receipt_fixture(directory)
            args = argparse.Namespace(target="x86_64-unknown-linux-musl", rustc="/fixture/rustc", readelf="/fixture/readelf",
                                      package=directory, build_receipt=path, source=directory)
            report = {"commands": []}
            with mock.patch.object(REL, "preflight", return_value=(manifest["rustc"], Path("/fixture/rustc"), Path("/fixture/readelf"))), \
                    mock.patch.object(PKG, "verify", return_value=manifest), \
                    mock.patch.object(REL, "source_inputs", return_value=("d" * 40, {"Cargo.toml": "d" * 64})), \
                    mock.patch.object(PKG, "check_link", side_effect=AssertionError("must not link stale inputs")):
                with self.assertRaisesRegex(ValueError, "source inputs differ"):
                    REL.gate(args, report)

    def test_abi_interpreter_and_glibc_rejection_contract(self):
        # Only the parser contract is synthetic; actual GNU ELF is inspected below.
        import struct
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            elf = directory / "program"
            data = bytearray(64)
            data[:7] = b"\x7fELF\x02\x01\x01"
            struct.pack_into("<HH", data, 16, 3, 62)
            struct.pack_into("<Q", data, 24, 4096)
            elf.write_bytes(data)
            tool = directory / "readelf"
            tool.write_bytes(b"synthetic parser fixture, never executed")
            for output in [b"Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]",
                           b"Version needs: GLIBC_2.14", b"INTERP unexpected", b"(NEEDED) Shared library: [libx.so]"]:
                with mock.patch.object(PKG, "run", return_value=output):
                    with self.assertRaises(ValueError):
                        REL.abi(elf, "x86_64-unknown-linux-musl", tool, [])
            with mock.patch.object(PKG, "run", return_value=b"No dynamic section; no version information"):
                result = REL.abi(elf, "x86_64-unknown-linux-musl", tool, [])
                self.assertIn("shape alone does not prove musl", result["proof_limit"])


class ReleaseWrapperTests(unittest.TestCase):
    def environment(self, root, **overrides):
        source = root / "source"
        for subdir in ["scripts/build", "scripts/test"]:
            (source / subdir).mkdir(parents=True)
        distribution = source / "scripts/build/build_distribution.sh"
        distribution.write_text('#!/bin/bash\nset -eu\nprintf "build\\n" >> "$CALLS"\nmkdir -p "$OUTPUT_DIR"\nprintf "synthetic, not an ISO" > "$OUTPUT_DIR/$ISO_NAME.iso"\n')
        distribution.chmod(0o755)
        gate = source / "scripts/test/test_release_rc.sh"
        gate.write_text('#!/bin/bash\nset -eu\nprintf "gate:%s\\n" "${L400_RELEASE_GATE:-all}" >> "$CALLS"\nexit "${FAKE_GATE_STATUS:-0}"\n')
        gate.chmod(0o755)
        env = dict(os.environ, L400_SRC_DIR=str(source), OUTPUT_DIR=str(root / "output"), CALLS=str(root / "calls"),
                   L400_RC_EVIDENCE_DIR=str(root / "evidence"), RUN_RC_GATE="1", RUN_E2E_INSTALL="1", L400_RELEASE_GATE="all",
                   RPG_TOOLCHAIN_PACKAGE="/fixture/package", RPG_RUSTC_PATH="/fixture/rustc", L400_RPG_BUILD_RECEIPT="/fixture/receipt")
        env.update(overrides)
        return env

    def run_wrapper(self, env):
        return subprocess.run(["bash", str(SCRIPT.with_name("build_release_rc.sh"))], env=env, capture_output=True, text=True)

    def test_partial_or_disabled_install_cannot_qualify_rc_before_any_build(self):
        for overrides in [{"L400_RELEASE_GATE": "rpg-package"}, {"L400_RELEASE_GATE": "install-qemu"}, {"RUN_E2E_INSTALL": "0"}, {"RUN_RC_GATE": "invalid"}]:
            with self.subTest(overrides=overrides), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                result = self.run_wrapper(self.environment(root, **overrides))
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertFalse((root / "calls").exists())
                self.assertFalse((root / "evidence").exists())

    def test_internal_build_never_announces_rc_ready(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            result = self.run_wrapper(self.environment(root, RUN_RC_GATE="0"))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("RC NOT QUALIFIED", result.stdout)
            self.assertNotIn("RC lista", result.stdout)
            self.assertIn("qualification=internal-not-qualified", (root / "evidence/rc-manifest.env").read_text())
            self.assertEqual((root / "calls").read_text(), "build\n")

    def test_rpg_preflight_failure_prevents_distribution_build_and_ready_manifest(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            result = self.run_wrapper(self.environment(root, FAKE_GATE_STATUS="19"))
            self.assertEqual(result.returncode, 19, result.stderr)
            self.assertEqual((root / "calls").read_text(), "gate:rpg-package\n")
            self.assertFalse((root / "evidence/rc-manifest.env").exists())

    def test_existing_evidence_is_preserved_without_starting_another_build(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            env = self.environment(root)
            (root / "evidence").mkdir()
            marker = root / "evidence/rc-manifest.env"
            marker.write_text("previous evidence")
            result = self.run_wrapper(env)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(marker.read_text(), "previous evidence")
            self.assertFalse((root / "calls").exists())

    def test_full_wrapper_requires_component_then_full_gate_contract(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            result = self.run_wrapper(self.environment(root))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual((root / "calls").read_text(), "gate:rpg-package\nbuild\ngate:all\n")
            # Synthetic orchestration only: this is not a real RC/ISO acceptance.
            self.assertIn("qualification=full-rc-gates-passed", (root / "evidence/rc-manifest.env").read_text())

    def test_component_path_never_loads_common_runtime_or_support_report(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "scripts/build").mkdir(parents=True)
            helper = root / "scripts/build/rpg_release.py"
            helper.write_text('import sys\nprint("synthetic component contract only")\n')
            env = dict(os.environ, L400_SRC_DIR=str(root), L400_RELEASE_GATE="rpg-package", RPG_TOOLCHAIN_PACKAGE="/fixture/package",
                       RPG_RUSTC_PATH="/fixture/rustc", L400_RPG_BUILD_RECEIPT="/fixture/receipt")
            script = SCRIPT.parents[1] / "test/test_release_rc.sh"
            result = subprocess.run(["bash", str(script)], env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("full RC NOT QUALIFIED", result.stdout)


class ActualCompilerEvidence(unittest.TestCase):
    def test_real_gnu_cargo_profile_and_elf_are_not_musl_acceptance(self):
        rustc = os.environ.get("L400_TEST_RUSTC")
        cargo = os.environ.get("L400_TEST_CARGO")
        readelf = shutil.which("readelf")
        if not rustc or not cargo or not readelf:
            self.skipTest("explicit current Rustc/Cargo/readelf needed for actual diagnostics")
        with tempfile.TemporaryDirectory(prefix="l400-rpg-release-cargo-evidence-") as temporary:
            root = Path(temporary)
            (root / "src").mkdir()
            (root / "Cargo.toml").write_text('[package]\nname="profile-evidence"\nversion="0.0.0"\nedition="2024"\n[workspace]\n')
            (root / "src/main.rs").write_text("fn main() {}\n")
            env = dict(os.environ, RUSTC=rustc, CARGO_TARGET_DIR=str(root / "target"), CARGO_INCREMENTAL="0", RUSTFLAGS="-C debuginfo=0")
            argv = [cargo, "build", "--offline", "--release", "--message-format=json-render-diagnostics"]
            result = subprocess.run(argv, cwd=root, env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            program, profile = REL.artifact(result.stdout, "profile-evidence", None)
            self.assertEqual(profile["opt_level"], "3")
            commands = []
            with self.assertRaisesRegex(ValueError, "GNU/glibc"):
                REL.abi(program, "x86_64-unknown-linux-musl", Path(readelf).resolve(), commands)
            self.assertTrue(commands and commands[-1]["exit"] == 0)
            evidence = os.environ.get("L400_TEST_REAL_EVIDENCE")
            if evidence:
                PKG.new_file(Path(evidence), PKG.canonical({"scope": "actual tiny GNU fixture, not Linux400/musl acceptance",
                    "cargo_argv": argv, "cargo_jsonl": result.stdout, "cargo_stderr": result.stderr, "cargo_profile": profile,
                    "program_sha256": REL.sha(program), "program_executed": False,
                    "readelf_commands": commands, "musl_ABI_result": "REJECTED_GNU_GLIBC_EXPECTED"}))
            # No invocation of program: only Cargo and readelf ran.


if __name__ == "__main__":
    unittest.main()
