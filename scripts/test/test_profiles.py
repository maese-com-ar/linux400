"""Profile policy using only synthetic entries, never the host account database."""
import json
from pathlib import Path
from types import SimpleNamespace
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime'))
try:
    import l400_profiles as profiles
    import l400_operations as operations
finally:
    sys.path.pop(0)


class Profiles(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        for module, key, value in [
            (profiles, 'HOME', self.root), (profiles, 'PENDING', self.root/'pending'),
            (profiles, 'GROUPS', self.root/'groups'),
            (profiles, 'read_config', lambda path, **kw: path.read_text()),
        ]:
            guard = patch.object(module, key, value)
            guard.start()
            self.addCleanup(guard.stop)
        self.accounts = {k: SimpleNamespace(pw_uid=v) for k, v in [('qsecofr', 0), ('operone', 1100)]}
        self.groups = {k: SimpleNamespace(gr_gid=v) for k, v in [('wheel', 10), ('ops', 1200), ('nobody', 65534)]}

    def new(self, user, role=''):
        with patch('os.path.lexists', return_value=False):
            return profiles.new_plan(user, role, self.accounts, self.groups, {'ops': 1200})

    def test_existing_group_requires_explicit_installation_binding(self):
        self.assertEqual(self.new('opertwo', 'ops'), dict(user='opertwo', role='ops', uid=1201, gid=1200))
        self.assertEqual(self.new('opertwo', 'sales')['gid'], 1202)
        self.assertIsNone(self.new('opertwo')['gid'])
        for user, role in [('opertwo', 'wheel'), ('qsecofr', ''), ('operone', ''), ('badname..', ''),
                           ('operthree', 'operone'), ('opertwo', 'opertwo'), ('wheel', ''),
                           ('opertwo', 'qsecofr'), ('opertwo', 'l400users')]:
            with self.subTest(user=user, role=role), self.assertRaises(ValueError):
                self.new(user, role)

    def test_exhausted_range_never_reuses_an_id(self):
        self.accounts['last'] = SimpleNamespace(pw_uid=59999)
        with self.assertRaises(ValueError):
            self.new('opertwo')

    def test_stale_group_binding_does_not_grant_another_group(self):
        profiles.GROUPS.write_text(json.dumps({'sales': 1101}))
        with patch.object(profiles.grp, 'getgrnam', return_value=SimpleNamespace(gr_gid=1102)):
            with self.assertRaises(ValueError):
                profiles.groups()

    def test_credential_and_other_profile_never_override_pending_plan(self):
        plan = self.new('opertwo', 'ops')
        for extra in [dict(secret='not permitted'), dict(uid=0), dict(gid=True), dict(role='root')]:
            profiles.PENDING.write_text(json.dumps(plan | extra))
            with self.assertRaises(ValueError):
                profiles.pending()
        profiles.PENDING.write_text(json.dumps(plan))
        with (patch.object(profiles, 'verify_platform'), patch.object(profiles, 'credentials') as sent,
              patch.object(profiles, 'provision') as applied):
            for user, role in [('opertwo','sales'), ('operthree', 'ops')]:
                with self.assertRaises(ValueError):
                    profiles.create(user, role, 456)
            sent.assert_not_called()
            applied.assert_not_called()
            self.assertEqual(profiles.pending(), plan)

    def test_secret_socket_rejects_non_socket_or_invalid_pid(self):
        with patch.object(profiles, 'RUN', self.root):
            (self.root / 'profile-999.sock').write_text('untrusted')
            for pid in (999, 1, 0, -1):
                with self.assertRaises(ValueError):
                    profiles.credentials(pid)

    def test_explicit_admin_operation_only_and_no_secret_field_on_control_channel(self):
        valid = dict(OP='NEWPROFILE', PID='111', USER='OPER', GROUP='*NONE', CONFIRM='*YES')
        self.assertEqual(operations.validate(valid, True), 'NEWPROFILE')
        for item in [valid | {'SECRET': 'rejected'}, valid | {'PID': '0'}, valid | {'GROUP': 'QSECOFR'},
                     valid | {'USER': 'ROOT'}, valid | {'CONFIRM': '*NO'}]:
            with self.assertRaises(ValueError):
                operations.validate(item, True)
        for item in [valid, dict(OP='PROFILES')]:
            with self.assertRaises(ValueError):
                operations.validate(item, False)


if __name__ == '__main__':
    unittest.main()
