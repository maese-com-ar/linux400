"""Exercise the organization workflow with synthetic metadata and a fake host launcher."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import yaml


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from scripts.ci import oracle_ci_selector, oracle_libtest, oracle_runner

WORKFLOW = ROOT / '.github/workflows/oracle-ci.yml'
LAUNCHER = '/usr/local/libexec/linux400-oracle-ci'
BRANCHES = ['wip/cloud-f05-writers-2026-10-08', 'develop', 'testing', 'main']
REPO = 'maese-com-ar/linux400'
SHA, OTHER_SHA = '1' * 40, '2' * 40


def event(workspace, branch='develop'):
    ref = f'refs/heads/{branch}'
    return dict(
        GITHUB_WORKSPACE=str(workspace), GITHUB_SHA=SHA, GITHUB_WORKFLOW_SHA=SHA,
        GITHUB_EVENT_NAME='push', GITHUB_REF=ref,
        GITHUB_REPOSITORY=REPO, GITHUB_REPOSITORY_ID='1197487873',
        GITHUB_JOB='oracle-native', GITHUB_RUN_ATTEMPT='1', GITHUB_RUN_ID='42',
        GITHUB_ACTOR='andrescastiglia', GITHUB_TRIGGERING_ACTOR='andrescastiglia',
        GITHUB_WORKFLOW_REF=f'{REPO}/.github/workflows/oracle-ci.yml@{ref}',
        CI_SOURCE_SHA=SHA, RUNNER_NAME='oracle-maese',
        RUNNER_OS='Linux', RUNNER_ARCH='ARM64', RUNNER_TEMP=str(workspace / 'tmp'),
    )


class NativeTestBatches(unittest.TestCase):
    binary = '/work/l400-0123456789abcdef'
    serial = ['--test-threads=1']

    def test_sealed_execution_requires_an_independent_release_host_pass(self):
        names = oracle_libtest.sealed_execution()
        self.assertIn('service::batch::execution_lifecycle_tests::controlled_native_fixture_obeys_logical_names_under_sealed_execution', names)
        log = ''.join(f'test {name} ... ok\n' for name in names)
        with contextlib.redirect_stdout(io.StringIO()):
            oracle_libtest.verify_release(log, names)
        for altered in ('', log + log, log.replace(' ... ok', ' ... ignored', 1), log.replace(' ... ok', ' ... FAILED', 1)):
            with self.assertRaises(ValueError):
                oracle_libtest.verify_release(altered, names)
        with patch('subprocess.check_output', return_value='a: test\nb: test\n'):
            for stale in (['unknown'], ['a', 'b']):
                with self.assertRaises(ValueError):
                    oracle_libtest.run(self.binary, self.serial, stale)
            with patch('subprocess.run', return_value=SimpleNamespace(stdout='running 1 test', returncode=0)) as execute, \
                    contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(oracle_libtest.run(self.binary, self.serial, ['a']), 0)
                self.assertEqual(execute.call_args.args[0][3:], ['b'])

    def test_every_case_runs_once_including_the_last_singleton(self):
        names = [f'queues::case{i}' for i in range(49)]
        listing = ''.join(f'{name}: test\n' for name in names)
        def complete(command, **kwargs):
            count = len(command) - 3
            return SimpleNamespace(returncode=0, stdout=f'running {count} test' + ('s' if count != 1 else ''))
        with patch('subprocess.check_output', return_value=listing), \
                patch('subprocess.run', side_effect=complete) as execute, \
                contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(oracle_libtest.run(self.binary, self.serial), 0)
        calls = [call.args[0] for call in execute.call_args_list]
        self.assertEqual([len(c) - 3 for c in calls], [24, 24, 1])
        self.assertEqual([n for c in calls for n in c[3:]], names)
        self.assertTrue(all(c[:3] == [self.binary, '--exact', *self.serial] for c in calls))

    def test_refuse_incomplete_ambiguous_filtered_or_failing_batches(self):
        for text in ('', 'a: test\na: test', 'a: benchmark', '--ignored: test'):
            with self.assertRaises(ValueError):
                oracle_libtest.inventory(text)
        with self.assertRaises(ValueError):
            oracle_libtest.run(self.binary, ['--ignored'])
        for status, count in ((0, 0), (1, 1)):
            result = SimpleNamespace(returncode=status, stdout=f'running {count} test')
            with patch('subprocess.check_output', return_value='a: test'), \
                    patch('subprocess.run', return_value=result), \
                    contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                self.assertNotEqual(oracle_libtest.run(self.binary, self.serial), 0)
        with patch('subprocess.call', return_value=14) as execute:
            self.assertEqual(oracle_libtest.run('clc-0123456789abcdef', self.serial), 14)
            execute.assert_called_once_with(['clc-0123456789abcdef', *self.serial])


class OrganizationCI(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.document = yaml.load(WORKFLOW.read_text(), Loader=yaml.BaseLoader)
        cls.job = cls.document['jobs']['oracle-native']
        cls.preflight, cls.checkout, cls.launch, cls.artifact = cls.job['steps']

    def test_workflows_only_handle_authorized_events(self):
        workflows = {path.name: yaml.load(path.read_text(), Loader=yaml.BaseLoader)['on']
                     for path in WORKFLOW.parent.iterdir() if path.suffix.lower() in ('.yml', '.yaml')}
        self.assertEqual(set(workflows), {'oracle-ci.yml', 'setup-branch-protection.yml', 'channels.yml'})
        self.assertEqual(set(workflows['setup-branch-protection.yml']), {'workflow_dispatch'})
        self.assertEqual(workflows['channels.yml'],
                         {'push': {'branches': ['develop', 'testing', 'main'], 'tags': ['v*']}})
        self.assertEqual(workflows['oracle-ci.yml'], {'push': {'branches': BRANCHES}})

    def test_only_trusted_pushes(self):
        self.assertEqual(self.job['env']['CI_SOURCE_SHA'], '${{ github.event.after }}')
        guard = self.job['if']
        for clause in ("github.repository == 'maese-com-ar/linux400'", "github.repository_id == '1197487873'",
                       "github.repository_owner == 'maese-com-ar'", "github.event.repository.private == true",
                       "github.actor == 'andrescastiglia'", "github.triggering_actor == 'andrescastiglia'",
                       "github.event_name == 'push'", "github.event.deleted == false",
                       "github.event.after == github.sha"):
            self.assertIn(clause, guard)
        self.assertEqual(guard.count('github.ref =='), len(BRANCHES))
        for branch in BRANCHES:
            self.assertIn(f"github.ref == 'refs/heads/{branch}'", guard)

    def test_only_oracle_jobs_with_a_single_read_only_checkout(self):
        self.assertEqual(set(self.document['jobs']), {'oracle-native'})
        self.assertEqual(self.job['runs-on'], ['self-hosted', 'Linux', 'ARM64', 'maese-standard-arm64-v1'])
        self.assertEqual(self.document['permissions'], {'contents': 'read'})
        self.assertNotIn('permissions', self.job)
        self.assertEqual(self.checkout['uses'], 'actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1')
        options = self.checkout['with']
        self.assertEqual(options['ref'], '${{ github.sha }}')
        self.assertEqual(options['path'], 'linux400-${{ github.run_id }}-${{ github.run_attempt }}')
        self.assertEqual(options['fetch-depth'], '1')
        for key in ('persist-credentials', 'fetch-tags', 'submodules', 'lfs', 'set-safe-directory'):
            self.assertEqual(options[key], 'false')
        for path in WORKFLOW.parent.glob('*.y*ml'):
            text = path.read_text()
            if path.name == 'channels.yml':
                self.assertEqual(text.count('secrets.'), 2)
                for secret in ('DOCKERHUB_USERNAME', 'DOCKERHUB_TOKEN'):
                    text = text.replace('secrets.' + secret, 'validated')
            for forbidden in ('ubuntu-latest', 'pull_request', 'issue_comment',
                              'secrets.', 'sudo ', 'docker/login-action', 'actions/cache', 'apt-get'):
                self.assertNotIn(forbidden, text, path)
        for step in self.preflight, self.launch, self.artifact:
            self.assertNotIn('${{', step['run'])
            subprocess.run(['bash', '-n'], input=step['run'], text=True, check=True)

    def test_deploy_only_from_new_protected_tags_on_isolated_oracle_runners(self):
        workflow = yaml.load((WORKFLOW.parent / 'channels.yml').read_text(), Loader=yaml.BaseLoader)
        self.assertEqual(workflow['permissions'], {})
        self.assertEqual(set(workflow['jobs']), {'candidate', 'release'})
        for name, job in workflow['jobs'].items():
            release = name == 'release'
            self.assertEqual(job['permissions'], {'contents': 'write' if release else 'read',
                                                  'pull-requests': 'read'})
            guard = job['if']
            for clause in ("github.repository == 'maese-com-ar/linux400'",
                           "github.repository_id == '1197487873'", "github.actor_id == '2077232'",
                           "github.triggering_actor == 'andrescastiglia'", 'github.ref_protected',
                           '!github.event.forced', '!github.event.deleted',
                           "github.ref_type == 'tag'" if release else "github.ref_type == 'branch'"):
                self.assertIn(clause, guard)
            self.assertNotIn('||', guard)
            self.assertEqual('!github.event.created' in guard, not release)
            self.assertIn('github.event.created', guard)
            self.assertEqual(job['runs-on'], ['self-hosted', 'Linux', 'ARM64', 'waimanu-release',
                                               'run-${{ github.run_id }}-${{ github.run_attempt }}'])
            step, = job['steps']
            self.assertEqual(step['run'], 'python3 -IB /opt/waimanu-job/source/scripts/ci/channel_job.py ' + name)
            self.assertEqual(set(step['env']), {'GH_TOKEN', 'DOCKERHUB_USERNAME', 'DOCKERHUB_TOKEN'}
                             if release else {'GH_TOKEN'})
        self.assertNotIn('secrets.', str(workflow['jobs']['candidate']))

    def admit(self, branch='develop', *, quota='200000 100000', memory=4, workers='127\n', **overrides):
        # Run the inline Python verifier against synthetic procfs and cgroups.
        program = self.preflight['run'].split("<<'PY'\n")[1].rsplit('\nPY', 1)[0]
        files = {'status': 'NoNewPrivs: 1\nCapEff: 0', 'cgroup': '0::/oracleci.slice/oracle-ci-maese.service',
                 'cpu.max': quota, 'memory.max': str(memory * 1024**3)}
        with tempfile.TemporaryDirectory() as tmp, contextlib.ExitStack() as stack:
            env = event(Path(tmp), branch)
            env.update(overrides)
            stack.enter_context(patch.dict(os.environ, env, clear=True))
            stack.enter_context(patch('platform.machine', return_value='aarch64'))
            stack.enter_context(patch('os.geteuid', return_value=1001))
            stack.enter_context(patch('subprocess.check_output', side_effect=['ci-maese', 'ci-maese', workers]))
            stack.enter_context(patch.object(Path, 'read_text', lambda path: files[path.name]))
            stack.enter_context(patch.object(Path, 'is_file', return_value=True))
            stack.enter_context(patch.object(Path, 'lstat', return_value=os.stat_result((0o100755, 0, 0, 1, 0, 0, 0, 0, 0, 0))))
            stack.enter_context(patch.object(Path, 'is_symlink', return_value=False))
            stack.enter_context(patch('os.access', return_value=True))
            output = stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
            exec(compile(program, str(WORKFLOW), 'exec'), {})
            return output.getvalue()

    def test_verifier_blocks_wrong_worker_limits_and_stale_source_before_checkout(self):
        for branch in BRANCHES:
            self.assertIn(SHA, self.admit(branch, memory=4))
        self.assertIn(SHA, self.admit(memory=6))
        for change in ({'RUNNER_NAME': 'other'}, {'RUNNER_ARCH': 'X64'}, {'workers': '1\n2\n'},
                       {'quota': '300000 100000'}, {'memory': 7}, {'memory': 3},
                       {'GITHUB_WORKFLOW_SHA': OTHER_SHA}, {'GITHUB_WORKFLOW_REF': 'other'},
                       {'GITHUB_EVENT_NAME': 'pull_request'}, {'GITHUB_EVENT_NAME': 'pull_request_target'},
                       {'branch': 'other'}, {'CI_SOURCE_SHA': OTHER_SHA}, {'GITHUB_RUN_ID': '../x'}):
            with self.subTest(change=change), self.assertRaises(SystemExit):
                self.admit(**change)

    def run_launcher(self, branch='develop', **overrides):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'linux400-42-1/.git').mkdir(parents=True)
            git = root / 'git'
            git.write_text('''#!/bin/sh
case "$*" in
  *"rev-parse --verify HEAD") echo "$ACTUAL";;
  *"status --porcelain --untracked-files=all") echo "$CHANGES";;
  *) exit 72;;
esac
''')
            launcher = root / 'host-check'
            launcher.write_text('''#!/usr/bin/env python3
import json, os, sys
print(json.dumps([sys.argv[1:], dict(os.environ)]))
''')
            for binary in (git, launcher):
                binary.chmod(0o700)
            env = dict(event(root, branch), HOME=tmp, PATH=f"{tmp}:{os.environ['PATH']}", ACTUAL=SHA,
                       CHANGES='', GITHUB_TOKEN='private', ACTIONS_RUNTIME_TOKEN='private',
                       SSH_AUTH_SOCK='private', GITHUB_ENV='private', GH_TOKEN='private')
            env.update(overrides)
            command = self.launch['run'].replace(LAUNCHER, '"$HOME/host-check"')
            return subprocess.run(['bash', '--noprofile', '--norc', '-euo', 'pipefail'], input=command,
                                  capture_output=True, text=True, timeout=10, env=env)

    def test_exact_push_checkout_and_no_credential_inheritance(self):
        for branch in BRANCHES:
            run = self.run_launcher(branch)
            self.assertEqual(run.returncode, 0, run.stderr)
            args, env = json.loads(run.stdout.splitlines()[-1])
            root = Path(env['HOME'])
            self.assertEqual(args, [str(root / 'linux400-42-1'), SHA, str(root / 'tmp')])
            self.assertNotIn('private', env.values())
            self.assertEqual(env['CI_SOURCE_SHA'], SHA)
            self.assertEqual(oracle_runner.event(env, SHA), Path(args[0]).name)
        for change in ({'CHANGES': ' M file'}, {'ACTUAL': OTHER_SHA}, {'CI_SOURCE_SHA': OTHER_SHA}):
            with self.subTest(change=change):
                self.assertNotEqual(self.run_launcher(**change).returncode, 0)

    def test_host_admission_requires_reviewed_push_and_exact_branch(self):
        for branch in BRANCHES:
            data = event(ROOT, branch)
            data['CI_WORKFLOW_REF'] = data['GITHUB_WORKFLOW_REF']
            for key in ('GITHUB_REPOSITORY', 'GITHUB_REPOSITORY_ID', 'GITHUB_JOB', 'GITHUB_ACTOR',
                        'GITHUB_TRIGGERING_ACTOR', 'GITHUB_WORKFLOW_REF', 'GITHUB_WORKFLOW_SHA',
                        'GITHUB_SHA', 'CI_WORKFLOW_REF', 'CI_SOURCE_SHA', 'GITHUB_RUN_ID',
                        'GITHUB_RUN_ATTEMPT', 'GITHUB_REF', 'GITHUB_EVENT_NAME'):
                with self.subTest(key=key, branch=branch), self.assertRaises(SystemExit):
                    oracle_runner.event(dict(data, **{key: 'invalid'}), SHA)
        for name in ('pull_request', 'pull_request_target', 'pull_request_review', 'pull_request_review_comment',
                     'issue_comment', 'workflow_dispatch', 'workflow_run'):
            with self.subTest(event=name), self.assertRaises(SystemExit):
                oracle_runner.event(dict(data, GITHUB_EVENT_NAME=name), SHA)
        other = event(ROOT, 'other')
        other['CI_WORKFLOW_REF'] = other['GITHUB_WORKFLOW_REF']
        with self.assertRaises(SystemExit):
            oracle_runner.event(other, SHA)

    def test_unmapped_host_owner_requires_the_exact_isolated_read_only_bind(self):
        payload = b'{"revision":"test"}'
        digest = hashlib.sha256(payload).hexdigest()

        def trusted(*, path='/platform.json', owner=65534, mode=0o644, flags=os.ST_RDONLY,
                    uid=991, mapping='991 0 1\n', status='CapEff: 000\nNoNewPrivs: 1\n', pin=digest):
            info = SimpleNamespace(st_mode=mode, st_uid=owner)
            proc = {'uid_map': mapping, 'status': status}
            with patch.dict(os.environ, {'ORACLE_CI_MANIFEST_SHA256': pin}), \
                    patch('os.statvfs', return_value=SimpleNamespace(f_flag=flags)), \
                    patch('os.geteuid', return_value=uid), \
                    patch.object(Path, 'read_text', lambda p: proc[p.name]):
                return oracle_ci_selector.trusted_platform_manifest(path, info, payload)

        self.assertTrue(trusted())
        self.assertTrue(trusted(owner=0, path='/opt/manifest', flags=0, pin=''))
        for change in ({'owner': 0, 'mode': 0o664}, {'owner': 991}, {'mode': 0o646}, {'flags': 0},
                       {'path': '/tmp/platform.json'}, {'pin': ''}, {'pin': '0' * 64}, {'uid': 992},
                       {'uid': 0, 'mapping': '0 0 1'}, {'mapping': '991 1000 1'}, {'mapping': '991 0 2'},
                       {'mapping': '991 0 1\n992 1 1'}, {'status': 'CapEff: 01\nNoNewPrivs: 1'},
                       {'status': 'CapEff: 00\nNoNewPrivs: 0'}, {'status': 'NoNewPrivs: 1'}):
            with self.subTest(change=change):
                self.assertFalse(trusted(**change))
