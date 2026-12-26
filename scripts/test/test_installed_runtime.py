"""Installed script contracts using a private tree, PTYs and stub programs only."""
import importlib.util
import os
from pathlib import Path
import pty
import re
import socket
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import Mock

RUNTIME = Path(__file__).resolve().parents[1] / 'runtime'
INSTALLER = (RUNTIME / 'install_linux400.sh').read_text().rsplit('\nmain "$@"', 1)[0]

spec = importlib.util.spec_from_file_location('installed_database', RUNTIME / 'l400_installed_database.py')
database = importlib.util.module_from_spec(spec)
spec.loader.exec_module(database)


class RuntimeReadiness(unittest.TestCase):
    def notify(self, payload, mode=stat.S_IFSOCK | 0o660, uid=0):
        endpoint = Mock()
        endpoint.lstat.return_value = os.stat_result((mode, 1, 1, 1, uid, 0, 0, 0, 0, 0))
        read, write = os.pipe()
        with os.fdopen(read, 'rb') as stream:
            with os.fdopen(write, 'wb') as sender:
                sender.write(payload)
            database.ready(stream, endpoint)

    def test_stale_listener_alone_never_publishes_a_new_ipl(self):
        self.notify(b'L400READY1\n')
        for payload in (b'', b'L400READY', b'L400READY2\n', b'L400READY1\nextra'):
            with self.subTest(payload=payload), self.assertRaisesRegex(RuntimeError, 'notification'):
                self.notify(payload)
        for mode, uid in ((stat.S_IFREG | 0o660, 0), (stat.S_IFSOCK | 0o666, 0), (stat.S_IFSOCK | 0o660, 1)):
            with self.subTest(mode=mode, uid=uid), self.assertRaisesRegex(RuntimeError, 'socket'):
                self.notify(b'L400READY1\n', mode, uid)


class InstalledRuntimeTests(unittest.TestCase):
    def setUp(self):
        owner = tempfile.TemporaryDirectory()
        self.addCleanup(owner.cleanup)
        self.root = Path(owner.name)
        self.record = self.root / 'calls'
        self.env = dict(PATH=os.environ['PATH'], TARGET_MNT=str(self.root), RECORD=str(self.record))
        for name in ('etc/l400', 'run/l400', 'opt/l400/bin', 'usr/local/bin', 'usr/local/sbin'):
            (self.root / name).mkdir(parents=True)
        (self.root / 'run/l400').chmod(0o755)
        self.boot = self.root / 'run/l400/boot-mode'
        self.boot.write_text('installed\n')
        self.profile = self.root / 'opt/l400/profile'
        self.profile.write_text('artifact_profile=degraded\n')
        (self.profile.parent / 'base-version').write_text('0.3.0\n')
        (self.profile.parent / 'release-version').write_text('0.3.0-alpha.1\n')
        self.inittab = self.root / 'etc/inittab'
        self.inittab.write_text('::sysinit:/sbin/openrc sysinit\n')
        self.program('usr/local/sbin/l400-runtime-installed', 'exit 1')
        self.program('opt/l400/bin/l400-runtime', 'printf "%s\\n" "$@" > "$RECORD"')
        self.program('opt/l400/bin/l400-bootstrap',
                     'for library in QSYS QGPL QUSRSYS; do mkdir "$L400_ROOT/$library"; done')
        database = self.root / 'opt/l400/scripts/runtime/l400_installed_database.py'
        database.parent.mkdir(parents=True)
        (database.parent / 'l400_release.py').write_bytes((RUNTIME / 'l400_release.py').read_bytes())
        database.write_text('import os, sys\nopen(os.environ["RECORD"], "w").write(sys.argv[1])\n')
        for name in ['postgres.id', 'database.conf', 'toolchain.json']:
            (self.root / 'etc/l400' / name).write_text('fixture')

    def program(self, name, content):
        path = self.root / name
        path.write_text('#!/bin/sh\nset -eu\n' + content + '\n')
        path.chmod(0o700)

    def installer(self, action):
        # No real mount, account, disk, external storage or ownership effects.
        source = INSTALLER + '\nchown() { :; }\nhave_cmd() { return 1; }\n' + action
        return subprocess.run(['sh', '-eu', '-c', source], env=self.env,
                              capture_output=True, text=True, timeout=5)

    def prepare(self):
        result = self.installer('bootstrap_l400_root; configure_installed_system')
        self.assertEqual(result.returncode, 0, result.stderr)

    def relocated(self, name):
        # No path override exists in the deployed scripts.
        source = (RUNTIME / name).read_text()
        return re.sub(r'(?<![\w/])/(?:etc/l400|run/l400|opt/l400|var/lib/l400|usr/local/bin/os400-tui|l400)\b',
                      lambda match: str(self.root) + match[0], source)

    def launch(self):
        source = self.relocated('l400-runtime-installed.sh')
        return subprocess.run(['sh', '-eu', '-c', source], env=self.env,
                              capture_output=True, text=True, timeout=5)

    def test_private_catalog_and_unique_init_service(self):
        self.prepare()
        self.assertEqual(stat.S_IMODE((self.root / 'l400').stat().st_mode), 0o700)
        self.assertEqual((self.root / 'l400/VERSION').read_text(), '0.3.0-alpha.1\n')
        self.assertTrue((self.root / 'etc/l400/installed').is_file())
        self.assertEqual(self.installer('configure_installed_system').returncode, 0)
        entry = '::respawn:/usr/local/sbin/l400-runtime-installed'
        self.assertEqual(self.inittab.read_text().splitlines().count(entry), 1)
        result = self.launch()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.record.read_text(), 'serve')
        self.assertEqual((self.root / 'etc/l400/installed').read_text(), 'installed-pg19\n')

    def test_legacy_media_without_public_label_uses_the_numeric_level(self):
        (self.profile.parent / 'release-version').unlink()
        self.prepare()
        self.assertEqual((self.root / 'l400/VERSION').read_text(), '0.3.0\n')

    def test_missing_version_prevents_installation(self):
        for name in ('base-version', 'release-version'):
            (self.profile.parent / name).unlink()
        self.assertNotEqual(self.installer('bootstrap_l400_root; configure_installed_system').returncode, 0)
        self.assertFalse((self.root / 'etc/l400/installed').exists())

    def test_invalid_release_metadata_never_falls_back_to_the_numeric_level(self):
        path = self.profile.parent / 'release-version'
        for value in ['', '0.3.0', '0.4.0\n', '0.3.0\nextra\n', '0.3.0-alpha.0\n']:
            path.write_text(value)
            with self.subTest(value=value):
                self.assertNotEqual(self.installer('register_install_metadata').returncode, 0)
        path.unlink()
        path.symlink_to('base-version')
        self.assertNotEqual(self.installer('register_install_metadata').returncode, 0)
        self.assertFalse((self.root / 'l400/VERSION').exists())

    def test_incomplete_database_is_never_published_or_downgraded(self):
        (self.root / 'etc/l400/toolchain.json').unlink()
        self.assertNotEqual(self.installer('configure_installed_system').returncode, 0)
        marker = self.root / 'etc/l400/installed'
        self.assertFalse(marker.exists())
        self.assertEqual(self.installer('bootstrap_l400_root').returncode, 0)
        for value in ['installed', 'unknown', '']:
            marker.write_text(value)
            self.assertNotEqual(self.launch().returncode, 0)
        self.assertFalse(self.record.exists())

    def test_missing_failed_or_incomplete_bootstrap_is_fatal(self):
        program = self.root / 'opt/l400/bin/l400-bootstrap'
        program.unlink()
        self.assertNotEqual(self.installer('bootstrap_l400_root').returncode, 0)
        for code in ('exit 1', 'exit 0'):
            self.program('opt/l400/bin/l400-bootstrap', code)
            self.assertNotEqual(self.installer('bootstrap_l400_root').returncode, 0)
            (self.root / 'l400').rmdir()

    def test_no_live_runtime_or_reconstruction_of_missing_catalog(self):
        self.prepare()
        self.boot.write_text('live\n')
        self.assertNotEqual(self.launch().returncode, 0)
        self.boot.write_text('installed\n')
        (self.root / 'l400/QGPL').rmdir()
        self.assertNotEqual(self.launch().returncode, 0)
        self.assertFalse(self.record.exists())
        self.assertFalse((self.root / 'l400/QGPL').exists())

    def test_configured_database_and_kernel_dependency_are_not_silently_dropped(self):
        self.prepare()
        (self.root / 'etc/l400/installed').write_text('installed\n')
        (self.root / 'etc/l400/postgres.id').unlink()
        (self.root / 'etc/l400/toolchain.json').unlink()
        self.profile.write_text('artifact_profile=full\n')
        database = self.root / 'etc/l400/database.conf'
        database.write_text('fixture only')
        database.chmod(0o600)
        result = self.launch()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('--require-command-catalog', self.record.read_text().splitlines())
        self.assertEqual(self.record.read_text().splitlines()[-4:], [
            '--kernel-status', str(self.root / 'run/l400/loader-status'),
            '--database-config', str(database)])
        self.record.unlink()
        database.unlink()
        database.symlink_to('missing')
        self.assertNotEqual(self.launch().returncode, 0)
        self.assertFalse(self.record.exists())

    def terminal(self, *args):
        self.program('usr/local/bin/os400-tui',
                     'printf "%s\\n" "$L400_RUNTIME_SOCKET" "$L400_REQUIRE_RUNTIME" "${L400_RUNTIME_FD:-none}" > "$RECORD"')
        source = self.relocated('l400-session.sh').replace('sleep 1', ':')
        env = dict(self.env, L400_NO_TUI='1', L400_RUN_DIR='/invalid', TERM='vt100',
                   L400_RUNTIME_SOCKET='/invalid.sock', L400_RUNTIME_FD='55')
        master, slave = pty.openpty()
        try:
            return subprocess.run(['sh', '-c', source, 'session', *args], env=env,
                                  stdin=slave, stdout=slave, stderr=slave, timeout=5)
        finally:
            os.close(master)
            os.close(slave)

    def test_installed_terminal_requires_socket_and_rejects_shell(self):
        self.prepare()
        self.assertNotEqual(self.terminal().returncode, 0)
        self.assertFalse(self.record.exists())
        with socket.socket(socket.AF_UNIX) as sock:
            path = str(self.root / 'run/l400/runtime.sock')
            sock.bind(path)
            self.assertNotEqual(self.terminal('-c', 'echo escaped > "$RECORD"').returncode, 0)
            self.assertFalse(self.record.exists())
            self.assertEqual(self.terminal().returncode, 0)
            self.assertEqual(self.record.read_text().splitlines(), [path, '1', 'none'])


if __name__ == '__main__':
    unittest.main()
