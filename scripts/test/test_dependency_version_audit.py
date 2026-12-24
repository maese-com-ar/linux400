"""Audit actual TOML declarations against finite official-response fixtures."""
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock


SCRIPT = Path(__file__).resolve().parents[1] / "dev/audit_dependency_versions.py"
SPEC = importlib.util.spec_from_file_location("dependency_version_audit", SCRIPT)
AUDIT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(AUDIT)


class DependencyVersionAuditTests(unittest.TestCase):
    def audit(self, declaration="1.0.154", llvm="231.0.6"):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "libl400").mkdir()
            (root / "cl_compiler/clc").mkdir(parents=True)
            (root / "Cargo.toml").write_text('[workspace]\nmembers=["libl400"]\n')
            (root / "libl400/Cargo.toml").write_text(
                '[package]\nname="fixture"\nversion="0.1.0"\n'
                f'[dependencies]\nserde_json="{declaration}"\n'
            )
            (root / "cl_compiler/clc/Cargo.toml").write_text(
                '[package]\nname="clc"\nversion="0.1.0"\n[dependencies]\n'
                'inkwell={version="0.11.0",features=["llvm23-1"]}\n'
                f'llvm-sys={{version="{llvm}"}}\n'
            )
            lock = ('version=4\n[[package]]\nname="serde_json"\nversion="1.0.154"\n'
                    '[[package]]\nname="inkwell"\nversion="0.11.0"\n'
                    '[[package]]\nname="llvm-sys"\nversion="231.0.6"\n')
            (root / "Cargo.lock").write_text(lock)
            (root / "cl_compiler/Cargo.lock").write_text(lock)
            (root / "rust-toolchain.toml").write_text('[toolchain]\nchannel="1.99.1"\n')
            versions = {"serde_json": "1.0.154", "inkwell": "0.11.0", "llvm-sys": "231.0.6"}

            def fetch(url):
                if url == "https://static.rust-lang.org/dist/channel-rust-stable.toml":
                    return (b'date="2026-10-15"\n[pkg.rust]\n'
                            b'version="1.99.1 (58cf8f9c3 2026-10-13)"\n')
                prefix = "https://crates.io/api/v1/crates/"
                self.assertTrue(url.startswith(prefix), url)
                return json.dumps({"crate": {"max_stable_version": versions[url[len(prefix):]]}}).encode()

            output = root / "result.json"
            with contextlib.chdir(root), mock.patch.object(AUDIT, "fetch", side_effect=fetch), \
                    mock.patch.object(AUDIT.subprocess, "check_output",
                                      return_value="rustc 1.99.1 (58cf8f9c3 2026-10-13)\n"), \
                    mock.patch.object(sys, "argv", [str(SCRIPT), "--output", str(output)]), \
                    contextlib.redirect_stdout(io.StringIO()):
                code = AUDIT.main()
            report = json.loads(output.read_text())
            return code, report

    def test_latest_bare_and_exact_pins_are_equivalent_without_rewriting_declarations(self):
        for declaration in ["1.0.154", "=1.0.154", "= 1.0.154", " =1.0.154 "]:
            with self.subTest(declaration=declaration):
                code, report = self.audit(declaration)
                self.assertEqual(code, 0, report["unresolved"])
                self.assertEqual(report["unresolved"], [])
                crate = next(c for c in report["crates"] if c["crate"] == "serde_json")
                self.assertTrue(crate["declarations_current"])
                self.assertEqual(crate["declared"][0]["version"], declaration)

    def test_old_exact_pin_stays_unresolved(self):
        code, report = self.audit("=1.0.153")
        self.assertEqual(code, 1)
        self.assertEqual(report["unresolved"], ["serde_json"])

    def test_other_requirements_are_not_accepted_by_stripping_arbitrary_comparators(self):
        for declaration in [">=1.0.154", "<1.0.154", ">1.0.154", "*", "==1.0.154"]:
            with self.subTest(declaration=declaration):
                code, report = self.audit(declaration)
                self.assertEqual(code, 1)
                self.assertEqual(report["unresolved"], ["serde_json"])

    def test_obsolete_llvm_abi_is_no_longer_an_exception(self):
        code, report = self.audit("=1.0.154", "=221.1.1")
        self.assertEqual(code, 1)
        self.assertEqual(report["unresolved"], ["llvm-sys"])
        llvm = next(c for c in report["crates"] if c["crate"] == "llvm-sys")
        self.assertFalse(llvm["declarations_current"])
        self.assertNotIn("exception", llvm)
        self.assertEqual(llvm["declared"][0]["version"], "=221.1.1")

    def test_standalone_target_build_alias_and_inherited_dependencies(self):
        with tempfile.TemporaryDirectory() as temporary, contextlib.chdir(temporary):
            for folder in ["standalone", "target/artifacts", "output/build", ".git/work"]:
                path = Path(folder) / "Cargo.toml"
                path.parent.mkdir(parents=True)
                path.write_text('[workspace.dependencies]\nserde="1.0.230"\n'
                                '[dependencies]\nserde.workspace=true\ncore.path="../core"\n'
                                '[target.\'cfg(unix)\'.build-dependencies]\n'
                                'alias={package="cc",version="1.15.0"}\n')
            self.assertEqual(list(AUDIT.cargo_files()), [Path("standalone/Cargo.toml")])
            direct = list(AUDIT.direct_dependencies(Path("standalone/Cargo.toml")))
            self.assertEqual([(n, d["version"]) for n, d in direct],
                             [("serde", "1.0.230"), ("cc", "1.15.0")])

    def test_read_only_cargo_resolution_distinguishes_changes_limits_and_errors(self):
        for diagnostic, success, current in [
            ("Locking 0 packages to highest compatible versions\n"
             "   Unchanged generic-array v0.14.7 (available: v0.14.9)", True, True),
            ("Locking 1 package\nUpdating cc v1.0.1 -> v1.0.2", True, False),
            ("registry unavailable", False, False),
            ("unknown output format", True, False),
        ]:
            with self.subTest(diagnostic=diagnostic), mock.patch.object(AUDIT.subprocess, "run") as run:
                run.return_value = mock.Mock(stdout="", stderr=diagnostic, returncode=0 if success else 1)
                result = AUDIT.check_lock(Path("nested/Cargo.lock"))
                self.assertEqual(result["current"], current)
                self.assertIn("--dry-run", run.call_args.args[0])
                self.assertIn("nested/Cargo.toml", run.call_args.args[0])
                self.assertEqual(bool(result["constrained"]), "Unchanged" in diagnostic)
                self.assertEqual(bool(result["changes"]), "Updating cc" in diagnostic)


if __name__ == "__main__":
    unittest.main()
