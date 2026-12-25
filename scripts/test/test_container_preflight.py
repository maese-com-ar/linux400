"""No Docker acceptance: pre-bootstrap path barriers with private temp fixtures."""
import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / 'runtime/l400_container_preflight.py'
SPEC = importlib.util.spec_from_file_location('container_preflight', SCRIPT)
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)


class ContainerPreflightTests(unittest.TestCase):
    def test_new_private_directories_and_existing_private_root(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            CHECK.prepare_paths([root / 'catalog', root / 'run'])
            CHECK.prepare_paths([root / 'catalog', root / 'run'])
            for path in (root / 'catalog', root / 'run'):
                self.assertEqual(path.stat().st_mode & 0o777, 0o700)

    def test_unsafe_existing_path_is_never_populated_or_chmodded(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            unsafe = root / 'unsafe'
            unsafe.mkdir(mode=0o755)
            unsafe.chmod(0o755)
            with self.assertRaises(ValueError):
                CHECK.prepare_paths([root / 'new', unsafe])
            self.assertFalse((root / 'new').exists())
            self.assertEqual(list(unsafe.iterdir()), [])
            self.assertEqual(unsafe.stat().st_mode & 0o777, 0o755)

    def test_symlink_and_wrong_owner_are_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            private = root / 'private'
            private.mkdir(mode=0o700)
            alias = root / 'alias'
            alias.symlink_to(private)
            with self.assertRaises(ValueError):
                CHECK.prepare_paths([alias, root / 'run'])
            self.assertFalse((root / 'run').exists())
            with mock.patch.object(CHECK.os, 'geteuid', return_value=os.geteuid() + 1):
                with self.assertRaises(ValueError):
                    CHECK.prepare_paths([private, root / 'run'])

    def test_entrypoint_checks_before_bootstrap_and_execs_runtime(self):
        entrypoint = SCRIPT.with_name('l400-container-entrypoint.sh').read_text()
        self.assertLess(entrypoint.index('container-preflight.py'), entrypoint.index('l400-bootstrap --root'))
        self.assertIn('exec /opt/l400/bin/l400-runtime', entrypoint)
        self.assertNotIn('chmod', entrypoint)

    def test_socket_outside_run_and_symlinked_ancestor_fail_before_creation(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            with self.assertRaises(ValueError):
                CHECK.prepare_paths([root / 'catalog', root / 'run'], root / 'unsafe.sock')
            self.assertFalse((root / 'catalog').exists())
            target = root / 'target'
            target.mkdir(mode=0o700)
            alias = root / 'alias'
            alias.symlink_to(target)
            with self.assertRaises(ValueError):
                CHECK.prepare_paths([alias / 'catalog', root / 'run'], root / 'run/runtime.sock')
            self.assertFalse((target / 'catalog').exists())

    def test_occupied_socket_path_fails_before_catalog_creation(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            run = root / 'run'
            run.mkdir(mode=0o700)
            occupied = run / 'runtime.sock'
            occupied.write_text('preserve')
            with self.assertRaises(ValueError):
                CHECK.prepare_paths([root / 'catalog', run], occupied)
            self.assertFalse((root / 'catalog').exists())
            self.assertEqual(occupied.read_text(), 'preserve')


if __name__ == '__main__':
    unittest.main()
