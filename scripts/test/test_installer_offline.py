"""Exercise the installer entry point with only local, synthetic resources."""
from pathlib import Path
import subprocess
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'runtime/install_linux400.sh'
SOURCE = SCRIPT.read_text()
DEFINITIONS = SOURCE[:SOURCE.rindex('\nmain "$@"')]


class OfflineInstallerTests(unittest.TestCase):
    def run_main(self, profile):
        # No executable search path or stdin. Stub all disk, account and
        # database operations. Full alone must check the storage preflight.
        fixture = DEFINITIONS + '''
require_root() { :; }
require_device() { :; }
cat() { [ "$1" = /opt/l400/profile ] && echo "$TEST_PROFILE"; }
lsblk() { echo disk; }
python3() {
    [ "$*" = "-I /opt/l400/scripts/runtime/l400_installed_storage.py preflight" ] || exit 2
    echo STORAGE
}
read_admin_password() { echo ASK_PASSWORD; }
install_admin_password() { :; }
provision_terminals() { echo LOCAL_OPERATORS; }
resolve_parts() { EFI_PART=/dev/TESTONLY1; ROOT_PART=/dev/TESTONLY2; }
format_parts() { :; }
mount_target() { :; }
copy_rootfs() { :; }
bootstrap_l400_root() { :; }
install_boot_assets() { :; }
provision_database() { :; }
configure_installed_system() { :; }
cleanup_mounts() { :; }
main /dev/TESTONLY
'''
        return subprocess.run(['/bin/sh', '-eu', '-c', fixture],
                              env={'TEST_PROFILE': profile, 'PATH': '/dev/null'},
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=5)

    def test_only_local_accounts_are_provisioned(self):
        for profile in ('dev', 'degraded', 'full'):
            with self.subTest(profile=profile):
                result = self.run_main('artifact_profile=' + profile)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stderr, '')
                expected = ['STORAGE'] if profile == 'full' else []
                self.assertEqual(result.stdout.splitlines(), expected + [
                    'ASK_PASSWORD', 'LOCAL_OPERATORS', '=== Waimanu Linux instalado ===',
                    'Disco : /dev/TESTONLY', 'EFI   : /dev/TESTONLY1', 'Root  : /dev/TESTONLY2',
                ])

    def test_no_downloads_or_prompts_for_external_credentials(self):
        self.assertNotRegex(SOURCE, r'Ingrese sus credenciales de |\b(?:pip3?|curl|wget)\b')

    def test_unknown_profile_stops_before_password_or_partitioning(self):
        for profile in ('', 'full', 'artifact_profile=other'):
            result = self.run_main(profile)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('Perfil del medio desconocido', result.stderr)
            self.assertEqual(result.stdout, '')


if __name__ == '__main__':
    unittest.main()
