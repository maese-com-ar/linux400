"""Checks for native fixtures that need no compiler or installed runtime."""
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import qualify_native_languages as runner


class NativeLanguages(unittest.TestCase):
    def test_explicit_new_tests_are_separate_from_ignored_default_controls(self):
        default = {"ordinary", "private_worker"}
        added = {f"group::{name}" for name in runner.REQUIRED} | runner.RUN_ALONE
        ignored = {"private_worker"} | runner.RUN_ALONE
        self.assertEqual(runner.cases(default, default | added, ignored), sorted(added))
        for original, native, ignored in (
            (set(), added, set()),
            (default, added, set()),
            (default, default, set()),
            (default, default | added, ignored | {min(added)}),
            (default, default | added, ignored - {min(runner.RUN_ALONE)}),
            (default, default | runner.RUN_ALONE, ignored),
        ):
            with self.assertRaises(ValueError):
                runner.cases(original, native, ignored)

    def test_only_the_reviewed_quarantine_cases_are_run_with_ignored(self):
        with TemporaryDirectory() as tmp, patch("subprocess.run") as execute:
            execute.return_value.returncode = 1
            for i, case in enumerate([*runner.RUN_ALONE, "another::ignored"]):
                with self.subTest(case=case), self.assertRaises(RuntimeError):
                    runner.run("fixture", case, Path(tmp) / str(i), os.environ, "libl400")
                command = execute.call_args.args[0]
                self.assertEqual("--ignored" in command, case in runner.RUN_ALONE)
                self.assertEqual(command[command.index("--exact") + 1], case)

    def test_dependency_snapshot_survives_in_place_and_atomic_cargo_replacement(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            original = root / "libl400.rlib"
            original.write_bytes(b"original")
            alias = root / "elsewhere"
            alias.mkdir()
            (alias / original.name).hardlink_to(original)
            entries = [dict(filenames=[str(original), str(alias / original.name)])]
            deps = runner.workspace.expose(root, entries)
            saved = deps / original.name
            self.assertFalse(saved.is_symlink())
            self.assertFalse(saved.samefile(original))
            original.write_bytes(b"in place")
            self.assertEqual(saved.read_bytes(), b"original")
            replacement = root / "next"
            replacement.write_bytes(b"other")
            replacement.replace(original)
            self.assertEqual(saved.read_bytes(), b"original")
            self.assertEqual(saved.stat().st_mode & 0o777, 0o400)

    def test_dependency_discovery_rejects_distinct_origins_with_the_same_name(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            sdk = []
            for folder in ("first", "second"):
                library = root / folder / "libduplicate.so"
                library.parent.mkdir()
                library.write_bytes(b"same contents")
                sdk.append(dict(filenames=[str(library)]))
            with self.assertRaisesRegex(ValueError, "Ambiguous Cargo dependency libduplicate"):
                runner.workspace.expose(root, sdk)

    def test_feature_build_can_replace_cargo_alias_but_never_the_staged_compiler(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            compilers = root / "compilers"
            compilers.mkdir()
            alias = root / "cob400c"
            alias.write_bytes(b"SDK")
            expected = {"cob400c": runner.digest(alias)}
            current = runner.copy_tool(compilers, alias)
            alias.write_bytes(b"test with SQL features")
            self.assertFalse(current.samefile(alias))
            self.assertEqual(current.stat().st_mode & 0o777, 0o500)
            runner.verify_inputs({"cob400c": current}, expected)
            with self.assertRaises(FileExistsError):
                runner.copy_tool(compilers, alias)
            current.chmod(0o700)
            current.write_bytes(b"replaced")
            for files in ({"cob400c": current}, {}, {"cob400c": root / "absent"}):
                with self.assertRaisesRegex(ValueError, "cob400c"):
                    runner.verify_inputs(files, expected)

    def test_compiler_must_be_stable_throughout_copy(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "bin").mkdir()
            source = root / "srv400c"
            source.write_bytes(b"v1")
            def replace(original, duplicate):
                duplicate.write(original.read())
                source.write_bytes(b"v2")

            with patch.object(runner.shutil, "copyfileobj", replace):
                with self.assertRaisesRegex(ValueError, "Compiler changed"):
                    runner.copy_tool(root / "bin", source)

    def test_current_test_runtime_excludes_copied_dev_archive(self):
        with TemporaryDirectory() as tmp:
            dev, copied, test, extra = (Path(tmp) / (n + ".rlib") for n in ("dev", "copy", "test", "extra"))
            for path, data in ((dev, b"dev"), (copied, b"dev"), (test, b"test"), (extra, b"other")):
                path.write_bytes(data)

            def graph(*files):
                return [dict(target={"name": "l400"}, profile={"test": False},
                             filenames=[str(f) for f in files])]

            self.assertEqual(runner.test_runtime(graph(copied, test), dev), test)
            self.assertEqual(runner.test_runtime(graph(test), dev), test)
            for files in ((dev, copied), (copied, test, extra)):
                with self.assertRaisesRegex(ValueError, "one test runtime"):
                    runner.test_runtime(graph(*files), dev)

    def test_refuses_distinct_link_and_runtime_selection(self):
        with TemporaryDirectory() as tmp:
            base = Path(tmp)
            env = {"L400_COBOL_LIBDIR": tmp}
            for name in ("libcob.so", "libcob.so.4"):
                (base / name).write_bytes(b"same content, different files")
            with patch.object(runner.workspace, "prepare", return_value=env):
                with self.assertRaisesRegex(ValueError, "libraries must match"):
                    runner.prepare(base)

    def test_package_rejects_substitution_digest_and_symlinks(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            folder = root / "staging"
            folder.mkdir()
            manifest = {}
            for key in ("package", "module"):
                path = folder / key
                path.write_bytes(key.encode())
                manifest.update({key: str(path), key + "_sha256": runner.digest(path)})
            result = runner.package_entries(folder, manifest, "rpg")
            self.assertEqual(result["L400_SERVICE_RPG_PACKAGE_OBJECT"], manifest["module"])
            (folder / "module").rename(root / "original")
            (folder / "module").symlink_to(root / "original")
            with self.assertRaises(ValueError):
                runner.package_entries(folder, manifest, "rpg")
            (folder / "module").unlink()
            (folder / "module").write_bytes(b"changed")
            with self.assertRaises(ValueError):
                runner.package_entries(folder, manifest, "rpg")
            with self.assertRaises(ValueError):
                runner.package_entries(folder, dict(manifest, module=str(root / "original")), "rpg")

    def test_independent_cases_keep_unique_logs_and_any_failure_blocks_the_report(self):
        with TemporaryDirectory() as tmp, patch.object(runner, "run") as check, patch("sys.stderr"):
            root = Path(tmp)
            check.side_effect = [RuntimeError("no"), {"case": "good"}, subprocess.TimeoutExpired("paused", 1)]
            with self.assertRaisesRegex(RuntimeError, "2 native language cases failed"):
                runner.run_native_cases("fixture", ("bad", "good", "paused"), root, {}, 3)
            self.assertEqual([(call.args[1], call.args[2]) for call in check.call_args_list],
                             [("bad", root / "003"), ("good", root / "004"), ("paused", root / "005")])
            self.assertFalse((root / "report.json").exists())

    def test_empty_success_status_or_missing_test_cannot_qualify(self):
        def fake_result(*args, **kwargs):
            kwargs["stdout"].write(b"test result: ok. 0 passed; 0 failed; 0 ignored;\n")
            return subprocess.CompletedProcess(args, 0)

        with TemporaryDirectory() as tmp, patch.object(runner.subprocess, "run", fake_result):
            with self.assertRaisesRegex(RuntimeError, "missing failed"):
                runner.run("fixture", "missing", Path(tmp) / "case", os.environ, "libl400")
