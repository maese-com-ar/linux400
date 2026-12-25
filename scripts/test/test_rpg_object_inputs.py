import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import rpg_object_inputs as inputs


class RpgObjectInputs(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.target = Path(directory.name).resolve()

    def write(self, name):
        path = self.target / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"current fixture")
        return path

    def example(self, module):
        return [
            {"reason": "compiler-artifact", "target": {"name": "cobol_records"},
             "manifest_path": str(inputs.NATIVE), "package_id": "example"},
            {"reason": "build-script-executed", "package_id": "example", "out_dir": str(module.parent)},
        ]

    def test_exact_producer_in_both_layouts_ignores_stale_modules(self):
        stale = self.write("debug/build/l400-rpg-native-example-old/out/records.rs")
        stale.write_bytes(b"stale")
        for folder in ("l400-rpg-native-example-current", "l400-rpg-native-example/current"):
            module = self.write(f"debug/build/{folder}/out/records.rs")
            messages = self.example(module) + [
                {"reason": "build-script-executed", "package_id": "other", "out_dir": str(stale.parent)}]
            with self.subTest(layout=folder), patch.object(inputs, "build", return_value=messages):
                self.assertEqual(inputs.generated_module(self.target), module)

    def test_missing_or_ambiguous_build_output_fails_even_if_a_file_exists(self):
        rows = self.example(self.write("debug/build/any/out/records.rs"))
        for messages in (rows[:1], rows[1:], rows + [rows[1]]):
            with self.subTest(messages=messages), patch.object(inputs, "build", return_value=messages):
                with self.assertRaises(ValueError):
                    inputs.generated_module(self.target)

    def test_target_frontend_and_explicit_transitive_dependencies(self):
        module = self.write("generated/records.rs")
        library = self.write("debug/libl400_rpg_frontend.rlib")
        deps = [self.write("debug/build/serde/a/out/libserde-a.rlib"),
                self.write("debug/build/serde_derive/b/out/libserde_derive-b.so")]
        messages = [
            {"reason": "compiler-artifact", "manifest_path": str(inputs.FRONTEND),
             "target": {"name": "l400_rpg_frontend"}, "filenames": [str(library)]},
            *[{"reason": "compiler-artifact", "target": {"name": p.stem}, "filenames": [str(p)]}
              for p in deps]]
        with patch.object(inputs, "build", side_effect=[self.example(module), messages]):
            source, command = inputs.object_command(self.target, self.target / "RPG.o", [])
        self.assertEqual(source, module)
        self.assertIn(f"l400_rpg_frontend={library}", command)
        self.assertEqual([arg for arg in command if arg.startswith("dependency=")],
                         [f"dependency={p.parent}" for p in deps])

    def test_private_target_must_contain_real_artifact(self):
        with tempfile.TemporaryDirectory() as other:
            external = Path(other) / "foreign.rlib"
            external.touch()
            link = self.target / "lib.rlib"
            link.symlink_to(external)
            for path in [link, self.target, external]:
                with self.subTest(path=path), self.assertRaises(ValueError):
                    inputs.artifact(self.target, path)


if __name__ == "__main__":
    unittest.main()
