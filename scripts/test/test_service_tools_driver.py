"""Acceptance checks for the service tool driver, without invoking compilers."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import qualify_service_tools as runner


class ServiceTools(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.current = self.root / "current"
        self.current.touch()

    def test_chooses_only_current_test_binaries(self):
        def entry(path, test=True):
            return {"executable": str(path), "target": {"name": "srv400c"}, "profile": {"test": test}}

        regular = entry(self.root / "unused", False)
        with self.assertRaises(ValueError):
            runner.workspace.libtest([regular], "srv400c")
        chosen = entry(self.current)
        self.assertEqual(runner.workspace.libtest([regular, chosen], "srv400c"), self.current)
        with self.assertRaises(ValueError):
            runner.workspace.libtest([chosen, entry(self.root / "stale")], "srv400c")

    def test_rejects_stale_dependencies_with_same_name(self):
        other = self.root / "old"
        other.mkdir()
        for directory in [self.root, other]:
            (directory / "libexample.rlib").touch()
        builds = [{"filenames": [str(p / "libexample.rlib")]} for p in [self.root, other]]
        with self.assertRaisesRegex(ValueError, "Ambiguous"):
            runner.workspace.expose(self.root, builds)

    def test_reports_missing_generator(self):
        with patch.object(runner.subprocess, "check_output", return_value=""):
            with self.assertRaisesRegex(ValueError, "Incomplete source"):
                runner.prepare_sources(self.root / "new", {"l400": self.current}, {})

    def test_rejects_empty_subset_link_or_changed_inputs(self):
        base = self.root / "generated"
        base.mkdir()
        with patch.object(runner, "GENERATED_FILES", {"cli": 1}):
            with self.assertRaises(ValueError):
                runner.inventory(base)
            (base / "cli").mkdir()
            item = base / "cli/test.c"
            item.write_bytes(b"first")
            original = runner.inventory(base)
            item.write_bytes(b"second")
            self.assertNotEqual(original, runner.inventory(base))
            item.unlink()
            item.symlink_to(self.current)
            with self.assertRaises(ValueError):
                runner.inventory(base)

    def test_checks_receipt_origin_and_scope(self):
        langs = ("c", "rpg", "cobol", "rust")
        data = {lang: lang * 2 for lang in langs}
        artifacts = {lang + "/" + kind: {} for lang in langs for kind in ("package", "image")}
        fixed = {lang: runner.digest(runner.ROOT / path) for lang, path in runner.LANGUAGE_SOURCES.items()}
        sources = {f"cli/{lang}.source": val for lang, val in data.items()}
        sources.update({"resource-cli/own.c": "c", "resource-cli/config.json": "config"})
        reports = {
            "resource": dict(installed_runtime=False, config_sha256="config", source_sha256="c"),
            "image": dict(generated_image_loaded=False),
            "borrowed": dict(installed_runtime=False, native_artifacts_executed=False,
                             artifacts=artifacts, source_sha256=data),
            "languages": dict(runtime_installed=False, images_loaded=False, resources_resolved=False,
                              packages=fixed, images=fixed, source_sha256=fixed),
        }

        def write(name, **changes):
            report = dict(binary_sha256="build", **reports[name])
            report.update(changes)
            (self.root / (name + ".json")).write_text(json.dumps(report))

        for name in reports:
            write(name)
        runner.receipts(self.root, "build", sources)
        for name, changes in [
            ("resource", dict(config_sha256="stale")),
            ("borrowed", dict(artifacts={**artifacts, "extra": {}})),
            ("image", dict(generated_image_loaded=True)),
            ("languages", dict(images_loaded=0)),
            ("languages", dict(binary_sha256="other")),
        ]:
            with self.subTest(name=name, changes=changes), self.assertRaises(ValueError):
                write(name, **changes)
                runner.receipts(self.root, "build", sources)
            write(name)


if __name__ == "__main__":
    unittest.main()
