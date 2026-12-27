"""Exercise rescue prompts without attaching disks or changing an installation."""
from contextlib import redirect_stdout
import io
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime'))
import l400_recovery as recovery
import l400_service_ptf as ptf


class RescueMenu(unittest.TestCase):
    def setUp(self):
        self.enterContext(patch.object(recovery, 'rescue_only'))
        self.enterContext(patch.object(recovery, 'run', return_value=''))
        self.enterContext(patch.object(recovery.os, 'isatty', return_value=True))
        self.output = self.enterContext(redirect_stdout(io.StringIO()))

    def test_verify_requires_only_the_backup_volume(self):
        with (patch('builtins.input', side_effect=['verify', '/backup', 'f' * 64]) as prompts,
              patch.object(recovery.getpass, 'getpass', return_value='identity'),
              patch.object(recovery, 'recover', return_value={}) as recover):
            recovery.console()
        self.assertEqual(prompts.call_args_list[0].args[0], 'SAVSYS / VERIFY / RSTSYS / UPDSYS (Enter to cancel): ')
        self.assertEqual(recover.call_args.args[:4], (None, Path('/backup'), 'f' * 64, 'identity'))
        self.assertIn('VERIFY completed.', self.output.getvalue())

    def test_ptf_timing_must_match_the_confirmation(self):
        for action in ('APYPTF', 'RMVPTF'):
            for timing in ('NOW', 'IPL'):
                confirmation = f'{action} /disk FIX1 {timing}'
                with (self.subTest(action=action, timing=timing),
                      patch('builtins.input', side_effect=[action, '/disk', 'FIX1', timing, confirmation]) as prompts,
                      patch.object(recovery, 'inspect_device'), patch.object(ptf, 'show'),
                      patch.object(ptf, 'offline') as offline):
                    ptf.console()
                    self.assertEqual(prompts.call_args_list[-2].args[0], 'NOW or IPL: ')
                    self.assertEqual(prompts.call_args.args[0], f'Type {confirmation} to confirm: ')
                    offline.return_value.__enter__.return_value.change.assert_called_once_with(
                        action, 'FIX1', timing == 'IPL')
