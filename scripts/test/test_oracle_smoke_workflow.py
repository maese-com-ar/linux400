#!/usr/bin/env python3
"""Offline schema/guard and shell tests. ARM is simulated; no Oracle qualification."""
from pathlib import Path
import subprocess
import tempfile
import unittest
import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / '.github/workflows/setup-branch-protection.yml'


class OracleSmokeTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.document = yaml.load(WORKFLOW.read_text(), Loader=yaml.BaseLoader)
        cls.job = cls.document['jobs']['oracle-smoke']
        cls.script = cls.job['steps'][0]['run']

    def test_single_manual_owner_guarded_job_without_actions_or_token_permissions(self):
        self.assertEqual(set(self.document['on']), {'workflow_dispatch'})
        self.assertEqual(self.document['permissions'], {})
        self.assertEqual(set(self.document['jobs']), {'oracle-smoke'})
        self.assertEqual(self.job['runs-on'], ['oracle-linux400', 'infra-prepared'])
        self.assertEqual(self.job['timeout-minutes'], '2')
        self.assertEqual(len(self.job['steps']), 1)
        self.assertNotIn('uses', self.job['steps'][0])
        for guard in [
            "github.event_name == 'workflow_dispatch'", "github.repository == 'andrescastiglia/linux400'",
            "github.repository_owner == 'andrescastiglia'", "github.actor == 'andrescastiglia'",
            "github.triggering_actor == 'andrescastiglia'",
            "github.ref == 'refs/heads/wip/cloud-f05-writers-2026-10-08'",
            "inputs.confirmation == 'oracle-smoke-reviewed'", "github.sha == inputs.expected_sha",
        ]:
            self.assertIn(guard, self.job['if'])
        self.assertEqual(self.document['on']['workflow_dispatch']['inputs']['confirmation']['default'], 'not-ready')
        self.assertNotIn('||', self.job['if'])
        self.assertNotIn('${{', self.script)
        self.assertEqual(self.job['env']['BASH_ENV'], '/dev/null')
        for forbidden in ['sudo', 'docker', 'checkout', 'curl ', 'wget ', 'eval ', 'secrets.', 'git ', 'cargo ', 'apt-get', 'printenv', 'updateBranchProtection']:
            self.assertNotIn(forbidden, self.script)
        self.assertEqual(subprocess.run(['bash', '-n'], input=self.script, text=True).returncode, 0)

    def run_shell(self, **overrides):
        with tempfile.TemporaryDirectory(prefix='l400-smoke-validation-') as temporary:
            directory = Path(temporary)
            # Sole external command allowed by this fixture; never touches an Oracle host.
            uname = directory / 'uname'
            uname.write_text('#!/bin/sh\n[ "$1" = -m ] || exit 99\nprintf "%s\\n" "$MOCK_MACHINE"\n')
            uname.chmod(0o700)
            env = {
                'PATH': str(directory), 'BASH_ENV': '/dev/null',
                'GITHUB_EVENT_NAME': 'workflow_dispatch', 'GITHUB_REPOSITORY': 'andrescastiglia/linux400',
                'GITHUB_ACTOR': 'andrescastiglia', 'GITHUB_TRIGGERING_ACTOR': 'andrescastiglia',
                'GITHUB_REF': 'refs/heads/wip/cloud-f05-writers-2026-10-08',
                'APPROVED_SHA': 'a' * 40, 'GITHUB_SHA': 'a' * 40, 'GITHUB_WORKFLOW_SHA': 'a' * 40,
                'COORDINATOR_CONFIRMATION': 'oracle-smoke-reviewed', 'RUNNER_OS': 'Linux',
                'RUNNER_ARCH': 'ARM64', 'MOCK_MACHINE': 'aarch64', 'GITHUB_RUN_ID': '123',
                'GITHUB_RUN_ATTEMPT': '1', 'GITHUB_JOB': 'oracle-smoke',
                'GITHUB_WORKFLOW_REF': 'andrescastiglia/linux400/.github/workflows/setup-branch-protection.yml@refs/heads/wip/cloud-f05-writers-2026-10-08',
            }
            env.update(overrides)
            return subprocess.run(['/bin/bash', '--noprofile', '--norc', '-euo', 'pipefail'],
                                  input=self.script, text=True, env=env, capture_output=True, timeout=5)

    def test_safe_commands_print_required_metadata_for_simulated_arm(self):
        result = self.run_shell()
        self.assertEqual(result.returncode, 0, result.stderr)
        for expected in ['repo=andrescastiglia/linux400', 'run=123', 'attempt=1', 'job=oracle-smoke',
                         'runner_arch=ARM64', 'machine=aarch64', 'product_target=x86_64-unknown-linux-musl',
                         'qualification=runner-smoke-only']:
            self.assertIn(expected, result.stdout)

    def test_untrusted_events_identities_refs_and_missing_confirmation_fail_closed(self):
        for key, value in [
            ('GITHUB_EVENT_NAME', 'pull_request'), ('GITHUB_EVENT_NAME', 'pull_request_target'),
            ('GITHUB_REPOSITORY', 'fork/linux400'), ('GITHUB_ACTOR', 'dependabot[bot]'),
            ('GITHUB_TRIGGERING_ACTOR', 'other-maintainer'), ('GITHUB_REF', 'refs/heads/main'),
            ('COORDINATOR_CONFIRMATION', 'not-ready'),
        ]:
            with self.subTest(key=key, value=value):
                result = self.run_shell(**{key: value})
                self.assertNotEqual(result.returncode, 0)
                self.assertNotIn('qualification=runner-smoke-only', result.stdout)

    def test_stale_or_injected_commit_and_wrong_workflow_source_are_rejected(self):
        for overrides in [{'APPROVED_SHA': 'b' * 40}, {'GITHUB_WORKFLOW_SHA': 'b' * 40},
                          {'APPROVED_SHA': '$(touch unsafe)'}, {'APPROVED_SHA': 'a' * 39 + '\n'}]:
            with self.subTest(overrides=overrides):
                self.assertNotEqual(self.run_shell(**overrides).returncode, 0)

    def test_x86_or_wrong_os_is_not_reported_as_arm_success(self):
        for overrides in [{'RUNNER_ARCH': 'X64'}, {'RUNNER_OS': 'Windows'}, {'MOCK_MACHINE': 'x86_64'}]:
            self.assertNotEqual(self.run_shell(**overrides).returncode, 0)


if __name__ == '__main__':
    unittest.main()
