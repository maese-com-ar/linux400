import unittest
from pathlib import Path
from unittest.mock import patch

import report_tui_coverage as coverage


class TuiCoverage(unittest.TestCase):
    root = Path("/private/linux 400/debug")
    unit = "af4212bad123abc4"
    integration = "abcaf1994bd00bee"

    def test_current_cargo_units_and_integration_tests_with_spaces(self):
        lib = self.root / f"build/os400-tui/{self.unit}/out/os400_tui-{self.unit}"
        suite = self.root / f"build/os400-tui/{self.integration}/out/classic_display-{self.integration}"
        log = (f"  Running unittests src/lib.rs ({lib})\nrunning 404 tests\n"
               f"  Running tests/classic_display.rs ({suite})\n")
        self.assertEqual(coverage.test_executables(log, self.root), [lib, suite])

    def test_legacy_deps_layout(self):
        exe = self.root / f"deps/os400_tui-{self.unit}"
        log = f"   Running unittests src/main.rs ({exe})"
        self.assertEqual(coverage.test_executables(log, self.root), [exe])

    def test_no_examples_only_or_partial_coverage_after_layout_changes(self):
        line = f"Running unittests src/lib.rs ({self.root}/deps/os400_tui-{self.unit})\n"
        for log in ("running 404 tests\n", line * 2, line + "Running tests/example.rs (unknown)",
                    line.replace("/deps/", "/elsewhere/"), line.replace("os400_tui-", "l400-"),
                    line.replace("/deps/", f"/build/os400-tui/{self.integration}/out/")):
            with self.subTest(log=log), self.assertRaises(ValueError):
                coverage.test_executables(log, self.root)

    def test_external_tools_must_both_match_the_compiler(self):
        rust = "rustc 1.101.0\nhost: x86_64-unknown-linux-gnu\nLLVM version: 23.1.8\n"
        good = "LLVM version 23.1.8\n"
        for tools in [(good, good), ("LLVM version 22.1.0", good), (good, "unknown")]:
            with self.subTest(tools=tools), patch.object(
                    coverage.subprocess, "check_output", side_effect=[rust, *tools]):
                if tools == (good, good):
                    self.assertEqual(coverage.llvm_tools(self.root), (self.root, "23.1.8"))
                else:
                    with self.assertRaises(ValueError):
                        coverage.llvm_tools(self.root)

    def test_empty_unmeasured_and_foreign_reports_are_rejected(self):
        def file(path, count):
            return {"filename": path, "summary": {"lines": {"covered": count}}}

        real = file("os400-tui/src/app.rs", 1)
        coverage.validate({"data": [{"files": [real]}]})
        for files in ([], [file("os400-tui/src/app.rs", 0)], [real, file("source_tools/src/lib.rs", 4)]):
            with self.subTest(files=files), self.assertRaises(ValueError):
                coverage.validate({"data": [{"files": files}]})


if __name__ == "__main__":
    unittest.main()
