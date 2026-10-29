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
    def audit(self, declaration="1.0.154", llvm="221.1.1"):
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
                'inkwell={version="0.11.0",features=["llvm22-1"]}\n'
                f'llvm-sys={{version="{llvm}"}}\n'
            )
            lock = ('version=4\n[[package]]\nname="serde_json"\nversion="1.0.154"\n'
                    '[[package]]\nname="inkwell"\nversion="0.11.0"\n'
                    '[[package]]\nname="llvm-sys"\nversion="221.1.1"\n')
            (root / "Cargo.lock").write_text(lock)
            (root / "cl_compiler/Cargo.lock").write_text(lock)
            (root / "rust-toolchain.toml").write_text('[toolchain]\nchannel="1.99.1"\n')
            versions = {"serde_json": "1.0.154", "inkwell": "0.11.0", "llvm-sys": "231.0.1"}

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

    def test_exact_selected_llvm22_pin_retains_its_explicit_exception(self):
        code, report = self.audit("=1.0.154", "=221.1.1")
        self.assertEqual(code, 0, report["unresolved"])
        llvm = next(c for c in report["crates"] if c["crate"] == "llvm-sys")
        self.assertFalse(llvm["declarations_current"])
        self.assertIn("exception", llvm)
        self.assertEqual(llvm["declared"][0]["version"], "=221.1.1")


if __name__ == "__main__":
    unittest.main()
