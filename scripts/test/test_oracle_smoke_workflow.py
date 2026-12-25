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
        cls.job = cls.document['jobs']['oracle-rust-native']
        cls.script = cls.job['steps'][0]['run']

    def test_explicit_manual_owner_guarded_profiles_with_read_only_permissions(self):
        self.assertEqual(set(self.document['on']), {'workflow_dispatch'})
        self.assertEqual(self.document['permissions'], {'contents':'read'})
        self.assertEqual(set(self.document['jobs']), {
            'oracle-rust-native', 'oracle-native', 'oracle-maese-smoke', 'oracle-standard-checks',
        })
        self.assertIn("inputs.confirmation == 'linux400-arm64-native-reviewed'", self.document['jobs']['oracle-native']['if'])
        self.assertNotIn('linux400-arm64-native-reviewed', self.job['if'])
        self.assertEqual(self.job['runs-on'], ['oracle-linux400', 'infra-prepared'])
        self.assertEqual(self.job['timeout-minutes'], '5')
        self.assertEqual(len(self.job['steps']), 3)
        self.assertNotIn('uses', self.job['steps'][0])
        checkout=self.job['steps'][1]
        self.assertEqual(checkout['uses'],'actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1')
        self.assertEqual(checkout['with']['ref'],'${{ inputs.expected_sha }}')
        self.assertEqual(checkout['with']['repository'],'andrescastiglia/linux400')
        self.assertEqual(checkout['with']['persist-credentials'],'false')
        self.assertEqual(checkout['with']['submodules'],'false')
        self.assertEqual(checkout['with']['lfs'],'false')
        self.assertIn('-u ACTIONS_RUNTIME_TOKEN',self.job['steps'][2]['run'])
        self.assertNotIn('oracle-ci-sandbox', self.job['steps'][2]['run'])
        for guard in [
            "github.event_name == 'workflow_dispatch'", "github.repository == 'andrescastiglia/linux400'",
            "github.repository_owner == 'andrescastiglia'", "github.actor == 'andrescastiglia'",
            "github.triggering_actor == 'andrescastiglia'",
            "github.ref == 'refs/heads/wip/cloud-f05-writers-2026-10-08'",
            "inputs.confirmation == 'linux400-rust-native-reviewed'", "github.sha == inputs.expected_sha",
        ]:
            self.assertIn(guard, self.job['if'])
        self.assertEqual(self.document['on']['workflow_dispatch']['inputs']['confirmation']['default'], 'not-ready')
        self.assertNotIn('||', self.job['if'])
        self.assertNotIn('${{', self.script)
        self.assertEqual(self.job['env']['BASH_ENV'], '/dev/null')
        for forbidden in ['sudo', 'docker', 'checkout', 'curl ', 'wget ', 'eval ', 'secrets.', 'git ', 'cargo ', 'apt-get', 'printenv', 'updateBranchProtection']:
            self.assertNotIn(forbidden, self.script)
        self.assertEqual(subprocess.run(['bash', '-n'], input=self.script, text=True).returncode, 0)

    def test_each_job_is_bound_to_its_repository_confirmation_and_exact_sha(self):
        confirmations = {
            'oracle-rust-native': 'linux400-rust-native-reviewed',
            'oracle-native': 'linux400-arm64-native-reviewed',
            'oracle-maese-smoke': 'oracle-maese-smoke',
            'oracle-standard-checks': 'oracle-maese-contracts',
        }
        inputs = self.document['on']['workflow_dispatch']['inputs']
        self.assertCountEqual(inputs['confirmation']['options'], ['not-ready', *confirmations.values()])
        self.assertEqual(inputs['expected_sha']['required'], 'true')
        for name, confirmation in confirmations.items():
            with self.subTest(name=name):
                job = self.document['jobs'][name]
                org = confirmation.startswith('oracle-maese-')
                owner = 'maese-com-ar' if org else 'andrescastiglia'
                repo = owner + '/linux400'
                branch = 'refs/heads/wip/cloud-f05-writers-2026-10-08'
                required = [
                    "github.event_name == 'workflow_dispatch'", f"github.repository == '{repo}'",
                    f"github.repository_owner == '{owner}'", "github.actor == 'andrescastiglia'",
                    "github.triggering_actor == 'andrescastiglia'", f"github.ref == '{branch}'",
                    f"inputs.confirmation == '{confirmation}'", "inputs.expected_sha != ''",
                    "github.sha == inputs.expected_sha",
                ]
                if org:
                    required.extend(["github.repository_id == '1197487873'",
                                     f"github.workflow_ref == '{repo}/.github/workflows/{WORKFLOW.name}@{branch}'"])
                self.assertCountEqual([part.strip() for part in job['if'].split('&&')], required)
                self.assertEqual(job.get('permissions', self.document['permissions']), {'contents': 'read'})
                self.assertEqual(job['runs-on'], ['self-hosted', 'Linux', 'ARM64', 'maese-standard-arm64-v1']
                                 if org else ['oracle-linux400', 'infra-prepared'])
                actions = [step for step in job['steps'] if 'uses' in step]
                if name == 'oracle-maese-smoke':
                    self.assertEqual(actions, [])
                    self.assertEqual(len(job['steps']), 1)
                    self.assertIn('os.geteuid() != 0', job['steps'][0]['run'])
                    continue
                self.assertEqual(len(actions), 1)
                checkout, = actions
                self.assertEqual(checkout['uses'], 'actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1')
                self.assertEqual(checkout['with']['repository'], '${{ github.repository }}' if org else repo)
                self.assertEqual(checkout['with']['ref'], '${{ github.sha }}' if org else '${{ inputs.expected_sha }}')
                for option in ('persist-credentials', 'submodules', 'lfs'):
                    self.assertEqual(checkout['with'][option], 'false')

    def run_shell(self, **overrides):
        with tempfile.TemporaryDirectory(prefix='l400-smoke-validation-') as temporary:
            directory = Path(temporary)
            # Sole external command allowed by this fixture; never touches an Oracle host.
            uname = directory / 'uname'
            uname.write_text('#!/bin/sh\n[ "$1" = -m ] || exit 99\nprintf "%s\\n" "$MOCK_MACHINE"\n')
            uname.chmod(0o700)
            helper=directory/'rustc-fixture'
            helper.write_text('#!/bin/sh\nexit 99\n')
            helper.chmod(0o700)
            env = {
                'PATH': str(directory), 'BASH_ENV': '/dev/null',
                'GITHUB_EVENT_NAME': 'workflow_dispatch', 'GITHUB_REPOSITORY': 'andrescastiglia/linux400',
                'GITHUB_ACTOR': 'andrescastiglia', 'GITHUB_TRIGGERING_ACTOR': 'andrescastiglia',
                'GITHUB_REF': 'refs/heads/wip/cloud-f05-writers-2026-10-08',
                'APPROVED_SHA': 'a' * 40, 'GITHUB_SHA': 'a' * 40, 'GITHUB_WORKFLOW_SHA': 'a' * 40,
                'COORDINATOR_CONFIRMATION': 'linux400-rust-native-reviewed', 'RUNNER_OS': 'Linux',
                'RUNNER_ARCH': 'ARM64', 'MOCK_MACHINE': 'aarch64', 'GITHUB_RUN_ID': '123',
                'GITHUB_RUN_ATTEMPT': '1', 'GITHUB_JOB': 'oracle-rust-native',
                'ORACLE_CI_SANDBOX_CONTRACT':'linux400-rust-common-v1','RUSTC_BIN':str(helper),
                'GITHUB_WORKFLOW_REF': 'andrescastiglia/linux400/.github/workflows/setup-branch-protection.yml@refs/heads/wip/cloud-f05-writers-2026-10-08',
            }
            env.update(overrides)
            return subprocess.run(['/bin/bash', '--noprofile', '--norc', '-euo', 'pipefail'],
                                  input=self.script, text=True, env=env, capture_output=True, timeout=5)

    def test_safe_commands_print_required_metadata_for_simulated_arm(self):
        result = self.run_shell()
        self.assertEqual(result.returncode, 0, result.stderr)
        for expected in ['repo=andrescastiglia/linux400', 'run=123', 'attempt=1', 'job=oracle-rust-native',
                         'runner_arch=ARM64', 'machine=aarch64', 'product_target=x86_64-unknown-linux-musl',
                         'qualification=native-test-preflight-only']:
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
                self.assertNotIn('qualification=native-test-preflight-only', result.stdout)

    def test_stale_or_injected_commit_and_wrong_workflow_source_are_rejected(self):
        for overrides in [{'APPROVED_SHA': 'b' * 40}, {'GITHUB_WORKFLOW_SHA': 'b' * 40},
                          {'APPROVED_SHA': '$(touch unsafe)'}, {'APPROVED_SHA': 'a' * 39 + '\n'}]:
            with self.subTest(overrides=overrides):
                self.assertNotEqual(self.run_shell(**overrides).returncode, 0)

    def test_sandbox_contract_missing_or_invalid_is_rejected_before_checkout(self):
        self.assertNotEqual(self.run_shell(ORACLE_CI_SANDBOX_CONTRACT='invalid').returncode,0)
        self.assertNotEqual(self.run_shell(RUSTC_BIN='/nonexistent/rustc').returncode,0)

    def test_native_step_keeps_failure_logs_and_rejects_empty_success(self):
        for mode in ['ok','fail','empty']:
            with self.subTest(mode=mode), tempfile.TemporaryDirectory(prefix='l400-ci-step-') as temporary:
                base=Path(temporary);source=base/'source';(source/'scripts/ci').mkdir(parents=True);scratch=base/'scratch';scratch.mkdir()
                entry=source/'scripts/ci/oracle_rust_native_contracts.sh'
                entry.write_text("#!/bin/bash\n[[ -z \"${GITHUB_TOKEN+x}\" && -z \"${ACTIONS_RUNTIME_TOKEN+x}\" ]] || exit 88\ncase \"$MOCK_MODE\" in\nfail) echo failure-out; echo failure-err >&2; exit 9;;\nempty) exit 0;;\nesac\nprintf 'source_sha=%s\nnative_test_target=aarch64-unknown-linux-gnu\nqualification=shared-policy-unit-tests-only\n4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n' \"$2\"\n")
                env={'PATH':'/usr/bin:/bin','BASH_ENV':'/dev/null','MOCK_MODE':mode,'GITHUB_WORKSPACE':str(source),'RUNNER_TEMP':str(scratch),'APPROVED_SHA':'a'*40,'GITHUB_TOKEN':'synthetic','ACTIONS_RUNTIME_TOKEN':'synthetic'}
                result=subprocess.run(['/bin/bash','--noprofile','--norc','-euo','pipefail'],input=self.job['steps'][2]['run'],cwd=source,text=True,env=env,capture_output=True,timeout=5)
                if mode=='ok': self.assertEqual(result.returncode,0,result.stdout+result.stderr)
                else: self.assertNotEqual(result.returncode,0)
                if mode=='fail':
                    self.assertEqual(result.returncode,9)
                    self.assertIn('failure-out',result.stdout);self.assertIn('failure-err',result.stdout)

    def test_x86_or_wrong_os_is_not_reported_as_arm_success(self):
        for overrides in [{'RUNNER_ARCH': 'X64'}, {'RUNNER_OS': 'Windows'}, {'MOCK_MACHINE': 'x86_64'}]:
            self.assertNotEqual(self.run_shell(**overrides).returncode, 0)


if __name__ == '__main__':
    unittest.main()
