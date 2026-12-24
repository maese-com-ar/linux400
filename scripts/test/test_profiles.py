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


    def test_only_the_bound_uid_and_confirmed_operation_are_accepted(self):
        fields = dict(USER='OPERATOR', UID='1001', CONFIRM='*YES')
        for op in profiles.CHANGES:
            valid = fields | {'OP': op}
            if op == 'RESETPWD':
                valid['PID'] = '2002'
            self.assertEqual(operations.validate(valid, True), op)
            for bad in [dict(UID='0'), dict(UID='60000'), dict(UID='01001'), dict(USER='QSECOFR'),
                        dict(CONFIRM='*NO'), dict(PWD='never'), dict(PID='0'), dict(UID='1e4')]:
                with self.subTest(op=op, bad=bad), self.assertRaises(ValueError):
                    operations.validate(valid | bad, True)
            with self.assertRaises(ValueError):
                operations.validate(valid, False)

    def test_managed_lock_external_lock_and_retirement_are_distinct(self):
        token = '$6$test$' + ('x' * 86)
        self.assertEqual(profiles.status(token), 'ENABLED')
        self.assertEqual(profiles.status(profiles.DISABLED + token), 'DISABLED')
        self.assertEqual(profiles.status(profiles.RETIRED), 'RETIRED')
        with (patch.object(profiles, 'verify_platform'),
              patch.object(profiles, 'population', return_value=self.accounts),
              patch.object(profiles.access, 'run') as applied,
              patch.object(profiles, 'credentials') as read):
            for value in ('!' + token, '*', '!!', profiles.DISABLED + 'x', profiles.RETIRED):
                with patch.object(profiles, 'shadow', return_value=value):
                    for op in profiles.CHANGES:
                        with self.assertRaises(ValueError):
                            profiles.change(op, 'operone', 1100, 123 if op == 'RESETPWD' else None)
            with patch.object(profiles, 'shadow', return_value=token):
                for op in profiles.CHANGES:
                    for name, uid in [('qsecofr', 0), ('operone', 1101), ('new', 1100)]:
                        with self.assertRaises(ValueError):
                            profiles.change(op, name, uid, 123 if op == 'RESETPWD' else None)
            read.assert_not_called()
            applied.assert_not_called()

    def test_change_rechecks_account_before_activation_and_does_not_force_unlock(self):
        token = '$6$test$' + ('a' * 86)
        with (patch.object(profiles, 'verify_platform'),
              patch.object(profiles, 'population', return_value=self.accounts),
              patch.object(profiles.access, 'run') as applied,
              patch.object(profiles, 'credentials', return_value=token),
              patch.object(profiles, 'shadow', side_effect=[token, '!' + token])):
            with self.assertRaises(ValueError):
                profiles.change('RESETPWD', 'operone', 1100, 99)
            applied.assert_not_called()


if __name__ == '__main__':
    unittest.main()
