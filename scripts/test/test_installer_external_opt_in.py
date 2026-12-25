"""Synthetic main flow: no disk, account, network, mount, or credential action."""
import os
from pathlib import Path
import subprocess
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'runtime/install_linux400.sh'
SOURCE = SCRIPT.read_text()
DEFINITIONS = SOURCE[:SOURCE.rindex('\nmain "$@"')]


class ExternalSetupTests(unittest.TestCase):
    def run_main(self, option, profile="artifact_profile=degraded"):
        environment = dict(os.environ)
        environment['TEST_PROFILE'] = profile
        environment.pop('SETUP_MEGA_IO', None)
        if option is not None:
            environment['SETUP_MEGA_IO'] = option
        # Every effectful function is stubbed. Only actual main control flow and
        # option parsing run; these printed successes do not qualify a product.
        fixture = DEFINITIONS + '''
require_root() { :; }
require_device() { :; }
cat() { [ "$1" = /opt/l400/profile ] && echo "$TEST_PROFILE"; }
read_admin_password() { echo ASK_PASSWORD; }
install_admin_password() { :; }
provision_terminals() { :; }
resolve_parts() { EFI_PART=/dev/TESTONLY1; ROOT_PART=/dev/TESTONLY2; }
format_parts() { :; }
mount_target() { :; }
copy_rootfs() { :; }
bootstrap_l400_root() { :; }
install_boot_assets() { :; }
provision_database() { :; }
configure_installed_system() { :; }
cleanup_mounts() { :; }
setup_mega_io() { printf 'EXTERNAL_OPT_IN_CALLED\\n'; }
main /dev/TESTONLY
'''
        return subprocess.run(['/bin/sh', '-eu', '-c', fixture], env=environment,
                              capture_output=True, text=True, timeout=5)

    def test_default_and_explicit_off_never_request_external_account_setup(self):
        for option in (None, '0'):
            result = self.run_main(option)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertNotIn('EXTERNAL_OPT_IN_CALLED', result.stdout)

    def test_explicit_opt_in_calls_optional_setup_once_not_twice(self):
        result = self.run_main('1')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.count('EXTERNAL_OPT_IN_CALLED'), 1)

    def test_unknown_profile_stops_before_password_or_partitioning(self):
        for profile in ("", "full", "artifact_profile=other"):
            result = self.run_main('1', profile)
            self.assertNotEqual(result.returncode, 0)
            self.assertNotIn('ASK_PASSWORD', result.stdout)
            self.assertNotIn('EXTERNAL_OPT_IN_CALLED', result.stdout)


if __name__ == '__main__':
    unittest.main()
