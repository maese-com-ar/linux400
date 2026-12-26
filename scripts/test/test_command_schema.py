"""Source version checks and real temporary xattrs, without a running service."""
import os
from pathlib import Path
import tempfile
import unittest

from command_schema import SCHEMA_ATTR, command_schema, parse_command_schema, stale_command_schema


class CommandSchemaTests(unittest.TestCase):
    def test_media_aliases_match_the_native_dispatcher(self):
        base = Path(__file__).resolve().parents[2]
        source = (base / "libl400/src/bin/l400cmd.rs").read_text()
        names = source.split("const COMMAND_BINARIES: &[&str] = &[", 1)[1].split("];", 1)[0]
        aliases = [line.strip().strip(',').strip('"') for line in names.splitlines() if line.strip()]
        self.assertIn("WRKSAVF", aliases)
        self.assertEqual(len(aliases), len(set(aliases)))
        for stage in ["build_userspace.sh", "build_alpine_base.sh"]:
            script = (base / "scripts/build" / stage).read_text()
            values = script.split("\nCOMMAND_BINARIES=(\n", 1)[1].split("\n)", 1)[0]
            self.assertCountEqual(aliases, values.split(), stage)

    def test_version_comes_from_the_rust_contract(self):
        source = Path(__file__).resolve().parents[2] / "libl400/src/cmd.rs"
        declaration = b"pub const COMMAND_METADATA_SCHEMA_VERSION: u32 = " + command_schema() + b";"
        self.assertIn(declaration, source.read_bytes().splitlines())
        self.assertEqual(parse_command_schema("pub const COMMAND_METADATA_SCHEMA_VERSION: u32 = 4567;"), b"4567")

    def test_missing_ambiguous_or_invalid_version_fails(self):
        prefix = "pub const COMMAND_METADATA_SCHEMA_VERSION: u32 = "
        valid = prefix + "42;"
        for source in ("", "// " + valid, valid + "\n" + valid, prefix + "0;", prefix + "-1;",
                       prefix + "4294967296;", prefix + "not_a_number;"):
            with self.subTest(source=source), self.assertRaises(ValueError):
                parse_command_schema(source)


class CommandSchemaFixtureTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.command = Path(directory.name) / "ADDPFM"
        self.command.touch()
        os.setxattr(self.command, SCHEMA_ATTR, command_schema())

    def test_negative_probe_restores_schema(self):
        with stale_command_schema(self.command, b"0"):
            self.assertEqual(os.getxattr(self.command, SCHEMA_ATTR), b"0")
        self.assertEqual(os.getxattr(self.command, SCHEMA_ATTR), command_schema())

    def test_failed_probe_restores_schema_and_propagates_error(self):
        with self.assertRaisesRegex(RuntimeError, "aborted"):
            with stale_command_schema(self.command, b"0"):
                raise RuntimeError("aborted")
        self.assertEqual(os.getxattr(self.command, SCHEMA_ATTR), command_schema())

    def test_unexpected_repair_fails_even_if_the_final_schema_matches(self):
        with self.assertRaisesRegex(AssertionError, "unexpectedly changed"):
            with stale_command_schema(self.command, b"0"):
                os.setxattr(self.command, SCHEMA_ATTR, command_schema())
        self.assertEqual(os.getxattr(self.command, SCHEMA_ATTR), command_schema())

    def test_stale_bootstrap_or_ineffective_injection_never_enters_probe(self):
        for original, injected in ((b"0", b"1"), (command_schema(), command_schema())):
            os.setxattr(self.command, SCHEMA_ATTR, original)
            with self.assertRaisesRegex(AssertionError, "Invalid schema fixture"):
                with stale_command_schema(self.command, injected):
                    self.fail("Probe should not run")
            self.assertEqual(os.getxattr(self.command, SCHEMA_ATTR), original)


if __name__ == "__main__":
    unittest.main()
