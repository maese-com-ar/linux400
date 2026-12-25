"""Actual trusted-host ELF staging, not a guest boot acceptance claim."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'build/build_initramfs.sh'


@unittest.skipUnless(shutil.which('readelf') and shutil.which('ldd'), 'ELF tools required')
class InitramfsRuntimeTests(unittest.TestCase):
    def test_generated_init_is_posix_and_has_its_search_applets(self):
        with tempfile.TemporaryDirectory() as temporary:
            result = subprocess.run(['bash', '-c',
                'source "$1"; prepare_tree; copy_busybox_applets; write_init',
                'staging', str(SCRIPT)], env={**os.environ, 'OUTPUT_DIR': temporary},
                capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stderr)
            root = Path(temporary) / 'initramfs'
            syntax = subprocess.run(['/bin/sh', '-n', str(root / 'init')], capture_output=True, text=True)
            self.assertEqual(syntax.returncode, 0, syntax.stderr)
            for name in ('uname', 'head', 'find', 'modprobe', 'insmod', 'mount', 'switch_root'):
                self.assertTrue((root / 'bin' / name).is_symlink())
                self.assertEqual(os.readlink(root / 'bin' / name), 'busybox')

    def test_dynamic_host_shell_interpreter_and_dependencies_are_staged(self):
        with tempfile.TemporaryDirectory() as temporary:
            result = subprocess.run(['bash', '-c',
                'source "$1"; copy_elf_runtime /bin/sh', 'staging', str(SCRIPT)],
                env={**os.environ, 'INITRAMFS_DIR': temporary, 'OUTPUT_DIR': temporary},
                capture_output=True, text=True, timeout=15)
            # The script normally derives INITRAMFS_DIR from OUTPUT_DIR.
            self.assertEqual(result.returncode, 0, result.stderr)
            staged = [p for p in (Path(temporary) / 'initramfs').rglob('*') if p.is_file()]
            self.assertTrue(staged, 'This host shell is expected to be dynamic')
            loader = [p for p in staged if 'ld-linux' in p.name or 'ld-musl' in p.name]
            self.assertEqual(len(loader), 1)
            probe = subprocess.run([str(loader[0]), '--library-path',
                ':'.join(sorted({str(p.parent) for p in staged})), '/bin/sh', '-c', 'printf INITRAMFS_ELF_OK'],
                capture_output=True, text=True, timeout=10)
            self.assertEqual(probe.returncode, 0, probe.stderr)
            self.assertEqual(probe.stdout, 'INITRAMFS_ELF_OK')

    def test_invalid_input_cannot_succeed(self):
        with tempfile.TemporaryDirectory() as temporary:
            invalid = Path(temporary) / 'not-elf'
            invalid.write_text('not an executable')
            result = subprocess.run(['bash', '-c', 'source "$1"; copy_elf_runtime "$2"',
                                     'staging', str(SCRIPT), str(invalid)],
                                    env={**os.environ, 'OUTPUT_DIR': temporary},
                                    capture_output=True, text=True, timeout=10)
            self.assertNotEqual(result.returncode, 0)


if __name__ == '__main__':
    unittest.main()
