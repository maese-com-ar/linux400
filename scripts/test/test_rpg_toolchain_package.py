"""Pure package barriers/determinism; synthetic bytes do not certify native links."""
import argparse
import importlib.util
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / "build/package_rpg_toolchain.py"
SPEC = importlib.util.spec_from_file_location("rpg_package", SCRIPT)
PKG = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PKG)
SDK_SPEC = importlib.util.spec_from_file_location("rpg_sdk", SCRIPT.with_name("stage_rpg_sdk.py"))
SDK = importlib.util.module_from_spec(SDK_SPEC)
with mock.patch.dict(sys.modules, {"package_rpg_toolchain": PKG}):
    SDK_SPEC.loader.exec_module(SDK)


class RpgPackageTests(unittest.TestCase):
    def test_sdk_copies_only_the_requested_target_with_the_pinned_producer(self):
        target = "x86_64-unknown-linux-musl"
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            sdk = base / "sdk"
            for name in ["bin/rustc", "bin/cargo", "lib/librustc_driver-sample.so",
                         f"lib/rustlib/{target}/lib/libstd-sample.rlib", "share/doc/rust/LICENSE"]:
                PKG.new_file(sdk / name, b"fixture")
            compiler = {"verbose": "release: 1.2.3\n", "sha256": "00"}
            with (mock.patch.object(SDK, "verify", return_value={"rustc": compiler}),
                  mock.patch.object(SDK, "rustc_identity", return_value=compiler)):
                with self.assertRaisesRegex(ValueError, "pin"):
                    SDK.stage(sdk, "fixture", base / "out", target, "1.2.4")
                SDK.stage(sdk, "fixture", base / "out", target, "1.2.3")
                staged = json.loads((base / "out/sdk.json").read_text())
                self.assertIn("lib/librustc_driver-sample.so", staged["files"])
                self.assertFalse((base / "out/bin/cargo").exists())
                (sdk / "share/doc/rust/link").symlink_to(sdk / "bin/cargo")
                with self.assertRaisesRegex(ValueError, "symlink"):
                    SDK.stage(sdk, "fixture", base / "bad", target, "1.2.3")

    def fixture(self, root):
        root.mkdir()
        header = bytearray(64)
        header[:7] = b"\x7fELF\x02\x01\x01"
        struct.pack_into("<HH", header, 16, 3, 62)
        data = {"bin/rpg400c": bytes(header), "lib/libl400_rpg_frontend.rlib": b"synthetic frontend",
                "lib/libl400.rlib": b"synthetic runtime", "deps/libfixture.rlib": b"synthetic dependency"}
        for profile in PKG.PROFILES:
            data[f"probes/{profile}.rpgle"] = b"synthetic source, not a program"
            data[f"probes/{profile}.bindings"] = b"synthetic descriptor, not compiled"
        for name, value in data.items():
            PKG.new_file(root / name, value, 0o755 if name.startswith("bin/") else 0o644)
        manifest = {"schema": PKG.SCHEMA, "source_commit": "a" * 40,
                    "rustc": {"sha256": "b" * 64, "verbose": "host: x86_64-unknown-linux-gnu\nrelease: synthetic\n", "host": "x86_64-unknown-linux-gnu"},
                    "compatibility": {"method": "actual-capture-and-native-link", "profiles": list(PKG.PROFILES), "ELFs_executed": False},
                    "files": {name: {"sha256": PKG.digest(value), "bytes": len(value), "mode": 0o755 if name.startswith("bin/") else 0o644} for name, value in data.items()}}
        PKG.new_file(root / "manifest.json", PKG.canonical(manifest))
        return manifest

    def test_verify_does_not_execute_tools_and_declares_native_target(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "package"
            manifest = self.fixture(root)
            with mock.patch.object(PKG.subprocess, "run", side_effect=AssertionError("must not execute")):
                self.assertEqual(PKG.verify(root), manifest)
                with self.assertRaisesRegex(ValueError, "differs from required"):
                    PKG.verify(root, "x86_64-unknown-linux-musl")

    def test_changed_dependency_primary_or_added_file_invalidates_inventory(self):
        for name in ["bin/rpg400c", "lib/libl400.rlib", "deps/libfixture.rlib", "extra"]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary) / "package"
                self.fixture(root)
                (root / name).write_bytes(b"changed")
                with self.assertRaises(ValueError):
                    PKG.verify(root)

    def test_symlink_and_unknown_or_noncanonical_manifest_are_rejected(self):
        for change in ["symlink", "unknown", "noncanonical", "traversal"]:
            with self.subTest(change=change), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary) / "package"
                manifest = self.fixture(root)
                if change == "symlink":
                    path = root / "deps/libfixture.rlib"
                    path.unlink()
                    path.symlink_to(root / "lib/libl400.rlib")
                elif change == "unknown":
                    manifest["activate"] = True
                    (root / "manifest.json").write_bytes(PKG.canonical(manifest))
                elif change == "traversal":
                    manifest["files"]["../escape"] = manifest["files"]["lib/libl400.rlib"]
                    (root / "manifest.json").write_bytes(PKG.canonical(manifest))
                else:
                    (root / "manifest.json").write_text(json.dumps(manifest))
                with self.assertRaises(ValueError):
                    PKG.verify(root)

    def test_stage_is_verified_new_tree_and_never_merges_existing_destination(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "package"
            destination = Path(temporary) / "stage"
            self.fixture(root)
            self.assertFalse(PKG.stage(root, destination, "x86_64-unknown-linux-gnu")["configuration_activated"])
            self.assertEqual(PKG.verify(root), PKG.verify(destination))
            with self.assertRaises(FileExistsError):
                PKG.stage(root, destination, "x86_64-unknown-linux-gnu")
            with self.assertRaisesRegex(ValueError, "outside"):
                PKG.stage(root, root / "inside", "x86_64-unknown-linux-gnu")
            self.assertFalse((root / "inside").exists())

    def test_candidate_is_existing_schema_only_and_does_not_modify_package(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "package"
            manifest = self.fixture(root)
            result = PKG.candidate(root, "/opt/l400/rpg", "/usr/bin/rustc")
            self.assertEqual(set(result), {"rpg"})
            self.assertEqual(set(result["rpg"]), {"compiler", "rustc", "frontend_rlib", "frontend_dependencies", "frontend_sha256", "runtime_rlib", "runtime_dependencies", "runtime_sha256"})
            self.assertEqual(result["rpg"]["runtime_sha256"], manifest["files"]["lib/libl400.rlib"]["sha256"])
            self.assertEqual(PKG.verify(root), manifest)
            for prefix, compiler in [("relative", "/bin/rustc"), ("/opt/../bad", "/bin/rustc"), ("/opt/rpg", "rustc")]:
                with self.assertRaises(ValueError):
                    PKG.candidate(root, prefix, compiler)

    def test_archive_bytes_are_deterministic_after_source_mtime_changes(self):
        import os
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "package"
            self.fixture(root)
            first, second = io.BytesIO(), io.BytesIO()
            PKG.archive(root, first)
            for path in root.rglob("*"):
                if path.is_file():
                    os.utime(path, (12345, 67890))
            PKG.archive(root, second)
            self.assertEqual(first.getvalue(), second.getvalue())

    def test_wrong_input_pin_fails_before_output_and_commands(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name in ["producer", "frontend", "runtime", "rustc"]:
                (root / name).write_bytes(b"synthetic, not executable")
            expected = root / "pins.json"
            expected.write_text(json.dumps({name: "0" * 64 for name in ["producer", "frontend", "runtime", "rustc"]}))
            args = argparse.Namespace(destination=root / "output", expected=expected, producer=root / "producer", frontend_rlib=root / "frontend", runtime_rlib=root / "runtime", rustc=root / "rustc")
            with mock.patch.object(PKG.subprocess, "run", side_effect=AssertionError("must not execute")):
                with self.assertRaisesRegex(ValueError, "Input SHA256 differs"):
                    PKG.build(args, [])
            self.assertFalse(args.destination.exists())

    def test_alpine_hook_rejects_gnu_before_creating_any_rootfs_paths(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            userspace = directory / "userspace"
            userspace.mkdir()
            self.fixture(userspace / "rpg")
            rootfs = directory / "rootfs-not-created"
            script = SCRIPT.parent / "build_alpine_base.sh"
            env = dict(os.environ, L400_SRC_DIR=str(SCRIPT.parents[2]), ARCH="x86_64",
                       RPG_RUSTC_PATH="/usr/bin/rustc", ROOTFS_DIR=str(rootfs))
            result = subprocess.run(["bash", "-c", 'source "$1"; USERSPACE_DIR="$2"; stage_optional_rpg_toolchain',
                                     "hook", str(script), str(userspace)], env=env, capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("differs from required", result.stdout)
            self.assertFalse(rootfs.exists())

    def test_absent_optional_package_preserves_current_rootfs_flow(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            script = SCRIPT.parent / "build_alpine_base.sh"
            env = dict(os.environ, L400_SRC_DIR=str(SCRIPT.parents[2]), ROOTFS_DIR=str(directory / "rootfs"))
            result = subprocess.run(["bash", "-c", 'source "$1"; USERSPACE_DIR="$2"; stage_optional_rpg_toolchain',
                                     "hook", str(script), str(directory / "no-userspace")], env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse((directory / "rootfs").exists())

    def test_link_error_diagnostics_survive_disposable_compiler_workspace(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "package"
            manifest = self.fixture(root)
            report = []

            def failed(argv, work, commands):
                directory = work / ".rpg400c-fixture"
                directory.mkdir()
                (directory / "rustc.stderr").write_text("actual diagnostic fixture: lib*.rlib required")
                commands.append({"argv": list(map(str, argv)), "exit": 2})
                raise ValueError("compiler failed")

            with mock.patch.object(PKG, "rustc_identity", return_value=manifest["rustc"]), mock.patch.object(PKG, "run", side_effect=failed):
                with self.assertRaisesRegex(ValueError, "compiler failed"):
                    PKG.check_link(root, "/not-invoked/rustc", report)
            self.assertIn("lib*.rlib required", report[-1]["compiler_diagnostics"]["rustc.stderr"])

    def test_link_inspector_observes_both_live_artifacts_without_executing_them(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "package"
            manifest = self.fixture(root)
            observed = []

            def compiler(argv, work, commands):
                output = Path(argv[argv.index("--output") + 1])
                output.write_bytes((root / "bin/rpg400c").read_bytes())
                return b""

            def inspect(path, target):
                self.assertTrue(path.is_file())
                self.assertEqual(target, manifest["rustc"]["host"])
                observed.append(path)
                return {"synthetic_callback_contract": True}

            with mock.patch.object(PKG, "rustc_identity", return_value=manifest["rustc"]), mock.patch.object(PKG, "run", side_effect=compiler):
                result = PKG.check_link(root, "/not-invoked/rustc", [], inspect=inspect)
            self.assertEqual(len(result), 2)
            self.assertTrue(all(p["abi"]["synthetic_callback_contract"] for p in result))
            self.assertTrue(all(not path.exists() for path in observed))

    def test_cli_keeps_reports_and_archives_outside_package_and_preserves_old_report(self):
        import sys
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "package"
            self.fixture(root)
            old_report = Path(temporary) / "old-report.json"
            old_report.write_text("previous evidence")
            for argv, code in [
                (["--report", str(root / "report.json"), "verify", "--package", str(root)], 2),
                (["--report", str(old_report), "verify", "--package", str(root)], 2),
                (["archive", "--package", str(root), "--output", str(root / "archive.tar")], 1),
            ]:
                result = subprocess.run([sys.executable, "-B", str(SCRIPT), *argv], capture_output=True, text=True)
                self.assertEqual(result.returncode, code, result.stderr)
            self.assertEqual(old_report.read_text(), "previous evidence")
            self.assertFalse((root / "archive.tar").exists())
            PKG.verify(root)


if __name__ == "__main__":
    unittest.main()
