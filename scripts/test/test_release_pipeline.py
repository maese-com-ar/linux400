"""Exercise the station transaction with local files and simulated external services."""
import fcntl
from hashlib import sha256
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'ci'))
import channels
import release_pipeline as pipeline

SHA = 'a' * 40
REL = channels.parse_tag('v1.2.3')
DIGEST = 'sha256:' + 'b' * 64
SITE = b'standalone edition'
SITE_PIN = sha256(SITE).hexdigest()
LIBRARY = b'combined editions'
PIN = sha256(LIBRARY).hexdigest()


class ReleasePipeline(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.addCleanup(os.umask, os.umask(0o077))
        self.enterContext(patch.dict(os.environ, {'HOME': str(root)}, clear=True))
        self.enterContext(patch.object(subprocess, 'Popen', side_effect=AssertionError('Unexpected process')))
        self.enterContext(patch.object(socket.socket, 'connect', side_effect=AssertionError('Unexpected connection')))
        self.opt = SimpleNamespace(repo=root / 'repo', station=root / 'station', state=root / 'state',
                                   oracle='fixture-host')
        self.opt.state.mkdir()
        self.work = self.opt.state / SHA
        self.package = self.work / 'package'
        self.build = self.work / 'build'
        self.site = self.work / 'site.tar'
        self.store = self.opt.state / 'library'
        self.heads = dict(main=SHA, testing='c' * 40, develop='d' * 40)
        self.trace = []
        self.fail = None
        self.dirty = False
        self.remote_tag = False
        self.previous = 'releases/maintenance'
        self.visible = dict(tag=REL.canonical, sha256=SITE_PIN)
        self.enterContext(patch.object(subprocess, 'run', side_effect=self.command))
        self.enterContext(patch.object(subprocess, 'check_output', side_effect=self.output))
        self.enterContext(patch.object(pipeline, 'git', side_effect=self.git))
        self.enterContext(patch.object(pipeline, 'serve', side_effect=self.serve))
        self.enterContext(patch.object(pipeline, 'sign', side_effect=self.sign))
        self.admission = self.enterContext(patch.object(pipeline, 'source_checks'))
        self.api = self.enterContext(patch.object(pipeline, 'api', side_effect=AssertionError('Unexpected API')))

    def event(self, name):
        self.trace.append(name)
        if self.fail == name:
            self.fail = None
            raise subprocess.CalledProcessError(1, name)

    def git(self, repo, operation, *args):
        if repo == self.opt.repo:
            if operation == 'ls-remote':
                self.assertEqual(args, ('git@github.com:' + channels.REPO + '.git', 'refs/tags/' + REL.tag))
                return 'existing' if self.remote_tag else ''
            self.assertEqual(operation, 'rev-parse')
            return self.heads[args[0].removeprefix('origin/')]
        self.assertEqual(repo, self.build / 'source')
        if operation == 'status':
            self.assertEqual(args, ('--porcelain',))
            return ' M input' if self.dirty else ''
        self.assertEqual((operation, *args), ('rev-parse', 'HEAD'))
        return SHA

    def serve(self, job):
        self.assertEqual((job.repo, job.sha, job.oracle), (self.opt.repo, SHA, self.opt.oracle))
        if job.package is None:
            self.assertEqual(job.ref, REL.branch)
            self.event('candidate')
            result = dict(tag=REL.tag, branch=REL.branch, source=SHA)
        else:
            self.assertTrue(self.remote_tag)
            self.assertEqual((job.ref, job.package), (REL.tag, self.package))
            self.event('publish')
            result = pipeline.inspect_package(self.package, REL, SHA)
        job.output.write_text(json.dumps(dict(result=result, run='9-2')))

    def sign(self, args):
        self.assertFalse(self.remote_tag)
        self.assertEqual((args.repo, args.candidate, args.package),
                         (self.opt.repo, self.work / 'candidate.json', self.package))
        self.event('sign')
        self.remote_tag = True

    def stage_assets(self, destination):
        assets = destination / 'assets'
        assets.mkdir(parents=True)
        names = ['GUIDE.md', 'compose.yaml', 'l400-ptf-server', 'l400-ptf-create']
        names.extend(f'linux400-{REL.version}-{suffix}' for suffix in
                     ('full-x86_64.iso', 'degraded-x86_64.iso', 'notices.zip', 'sources.zip'))
        hashes = {}
        for name in names:
            (assets / name).write_bytes(name.encode())
            hashes[name] = sha256(name.encode()).hexdigest()
        sums = ''.join(f'{pin}  {name}\n' for name, pin in hashes.items())
        (assets / 'SHA256SUMS').write_text(sums)
        hashes['SHA256SUMS'] = sha256(sums.encode()).hexdigest()
        record = dict(source_commit=SHA, release_tag=REL.tag, version=REL.version, assets_sha256=hashes,
                      docker=dict(repository=channels.IMAGE, scout=dict(age_cves=0), digest=DIGEST))
        (destination / 'repository').mkdir()
        (destination / 'repository/manifest.json').write_text(json.dumps(record))

    def output(self, args, **options):
        if args[0] == 'ssh':
            self.assertEqual(args, ['ssh', self.opt.oracle, 'sudo -n readlink /srv/waimanu/current'])
            self.assertTrue(options['text'])
            return self.previous + '\n'
        if args[0] == 'curl':
            self.assertIn('=https', args)
            self.assertIn('--fail', args)
            self.assertEqual(args[-1], 'https://waimanu.maese.com.ar/versions.json?release=' + PIN)
            self.event('verify')
            return json.dumps(dict(versions=[self.visible])).encode()
        archive = self.build / 'container' / f'linux400-{REL.version}-ssh-amd64.docker.tar.gz'
        self.assertEqual(args[:-1], [sys.executable, '-IB', pipeline.HERE / 'docker_release.py',
                                     'prepare', archive, REL.version, SHA])
        self.event('image')
        args[-1].write_bytes(b'local image')
        return DIGEST + '\n'

    def command(self, args, *, check, env=None, stdin=None, timeout=None):
        self.assertTrue(check)
        if args[0] == 'git':
            branch = args[-1].split('/')[-1]
            self.assertEqual(tuple(args[1:]), ('-C', self.opt.repo, 'fetch', '--quiet', '--no-tags', 'origin',
                                               f'refs/heads/{branch}:refs/remotes/origin/{branch}'))
            self.event('fetch ' + branch)
        elif args[0] == 'ssh':
            self.assertEqual(args[1], self.opt.oracle)
            self.assertIn('set -o pipefail', args[2])
            self.assertTrue(args[2].endswith(f'--install-reviewed {SHA} {PIN} {self.previous}'))
            self.assertEqual(stdin.read(), LIBRARY)
            self.assertIsNotNone(timeout)
            self.event('install')
            self.previous = f'releases/reviewed-{SHA}-{PIN}'
        elif args[0] == sys.executable:
            self.assertEqual(args[1], '-IB')
            command = args[2].name
            values = dict(zip(args[3::2], args[4::2]))
            if command == 'public_alpha.py':
                self.assertEqual(env['WAIMANU_RELEASE_TAG'], REL.tag)
                self.assertEqual(args[2], self.build / 'source/scripts/build/public_alpha.py')
                self.assertEqual((values['--release-tag'], values['--source-commit'], values['--docker-digest']),
                                 (REL.tag, SHA, DIGEST))
                self.event('assets')
                self.stage_assets(values['--output'])
            elif command == 'site_release.py':
                self.assertEqual(values['--store'], self.store)
                if '--commit' in values:
                    self.assertEqual((values['--commit'], values['--sha256']), (REL.tag, PIN))
                    self.event('commit')
                else:
                    self.assertEqual(env['WAIMANU_RELEASE_TAG'], REL.tag)
                    self.assertEqual((values['--tag'], values['--single'], values['--sha256']),
                                     (REL.tag, self.site, SITE_PIN))
                    self.event('library')
                    values['--output'].write_bytes(LIBRARY)
            else:
                self.assertEqual(command, 'retire_previews.py')
                self.assertEqual(tuple(args[3:]), ('--repo', channels.REPO, '--tag', REL.tag,
                                                   '--sha', SHA, '--backup', self.work / 'backup', '--apply'))
                self.event('retire')
        else:
            self.assertEqual(args[0].parent, self.opt.station)
            action = args[0].name
            self.assertIn(action, ('qualify', 'build', 'resume'))
            path = self.site if action == 'qualify' else self.build
            self.assertEqual(tuple(args[1:]), (REL.tag, SHA, path, REL.branch))
            if action == 'qualify':
                self.site.write_bytes(SITE)
            elif action == 'build':
                self.build.mkdir()
            self.event(action)
            if action != 'qualify':
                (self.build / 'progress').write_text(f'utc READY {REL.tag} {SHA}\n')

    def pipeline(self):
        pipeline.pipeline(self.opt, REL.branch, SHA)

    def cli(self, *args):
        argv = ['release_pipeline.py', '--repo', str(self.opt.repo), '--state', str(self.opt.state),
                '--station', str(self.opt.station), '--oracle', self.opt.oracle, *args]
        with patch.object(sys, 'argv', argv):
            pipeline.main()

    def test_atomic_prepare_reuse_and_asset_verification(self):
        self.work.mkdir()
        self.site.write_bytes(SITE)
        args = self.build, self.work, self.site, REL, SHA, self.store
        self.dirty = True
        with self.assertRaisesRegex(ValueError, 'clean build'):
            pipeline.prepare(*args)
        self.assertFalse(self.trace)
        self.dirty = False
        self.fail = 'library'
        with self.assertRaises(subprocess.CalledProcessError):
            pipeline.prepare(*args)
        self.assertEqual(list(self.work.iterdir()), [self.site])
        self.assertEqual(pipeline.prepare(*args), self.package)
        self.assertEqual((self.package / 'assets/site.tar').read_bytes(), SITE)
        self.trace.clear()
        self.assertEqual(pipeline.prepare(*args), self.package)
        (self.package / 'assets/site.tar').write_bytes(b'unqualified')
        with self.assertRaisesRegex(ValueError, 'Packaged site differs'):
            pipeline.prepare(*args)
        (self.package / 'assets/site.tar').write_bytes(SITE)
        (self.package / 'assets/GUIDE.md').write_text('changed')
        with self.assertRaises(ValueError):
            pipeline.prepare(*args)
        self.assertFalse(self.trace)

    def test_deploy_confirms_public_canonical_tag_and_original_site_digest(self):
        (self.package / 'assets').mkdir(parents=True)
        (self.package / 'library.tar').write_bytes(LIBRARY)
        (self.package / 'assets/site.tar').write_bytes(SITE)
        args = self.opt.oracle, SHA, self.package, self.store, REL
        self.previous = 'releases/unsafe path'
        with self.assertRaisesRegex(ValueError, 'Invalid previous'):
            pipeline.deploy(*args)
        self.previous = 'releases/maintenance'
        self.fail = 'install'
        with self.assertRaises(subprocess.CalledProcessError):
            pipeline.deploy(*args)
        self.assertEqual(self.trace, ['install'])
        for tag, pin in ((REL.tag, SITE_PIN), (REL.canonical, PIN)):
            self.visible = dict(tag=tag, sha256=pin)
            with self.assertRaisesRegex(ValueError, 'unavailable'):
                pipeline.deploy(*args)
        self.assertEqual(self.trace, ['install', 'install', 'verify', 'verify'])
        self.visible = dict(tag=REL.canonical, sha256=SITE_PIN)
        pipeline.deploy(*args)
        self.assertEqual(self.trace[-2:], ['verify', 'commit'])
        self.assertEqual(self.trace.count('install'), 2)

    def test_main_lease_and_explicit_completion(self):
        with self.assertRaisesRegex(ValueError, 'Invalid host alias'):
            self.cli('--oracle', 'invalid host')
        with (self.opt.state / 'lease').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            with self.assertRaises(BlockingIOError):
                self.cli('--branch', REL.branch)
        self.assertFalse(self.trace)
        self.cli('--branch', REL.branch)
        self.admission.assert_called_once_with(self.opt.repo, SHA)
        self.assertEqual(self.trace, ['fetch main', 'candidate', 'qualify', 'build', 'image', 'assets',
                                      'library', 'sign', 'publish', 'install', 'verify', 'commit', 'retire'])
        self.assertEqual((self.work / 'complete').read_text().strip(), REL.tag)
        self.trace.clear()
        self.cli('--branch', REL.branch)
        self.assertEqual(self.trace, ['fetch main'])
        self.api.assert_not_called()

    def test_timer_filters_workflow_actor_and_job_status(self):
        def runs(endpoint):
            sha = endpoint.split('head_sha=')[1].split('&')[0]
            branch = next(k for k, v in self.heads.items() if v == sha)
            repo = dict(id=channels.REPO_ID)
            owner = dict(id=channels.OWNER_ID)
            run = dict(path=pipeline.FLOW, head_sha=sha, event='push', head_branch=branch, status='queued',
                       repository=repo, head_repository=repo, actor=owner, triggering_actor=owner)
            if branch == 'develop':
                return dict(workflow_runs=[dict(run, actor=dict(id=7)), dict(run, path='other.yml')])
            return dict(workflow_runs=[dict(run, status='completed' if branch == 'testing' else 'in_progress')])
        self.api.side_effect = runs
        self.cli()
        self.assertEqual(self.trace[:3], ['fetch develop', 'fetch testing', 'fetch main'])
        self.assertEqual(self.api.call_count, 3)
        self.admission.assert_called_once_with(self.opt.repo, SHA)
        self.assertTrue((self.work / 'complete').exists())

    def test_interrupted_build_resumes_without_requesting_a_second_tag(self):
        self.fail = 'build'
        with self.assertRaises(subprocess.CalledProcessError):
            self.pipeline()
        self.assertFalse((self.work / 'built').exists())
        for branch in ('develop', 'testing'):
            other = self.opt.state / self.heads[branch]
            other.mkdir()
            (other / 'complete').write_text('earlier release')
        self.cli()
        self.api.assert_not_called()
        self.assertEqual(self.trace.count('candidate'), 1)
        self.assertEqual(self.trace.count('qualify'), 2)
        self.assertEqual(self.trace.count('resume'), 1)
        self.assertEqual((self.work / 'qualified').read_text(), SITE_PIN)

    def test_recover_after_package_tag_origin_and_retirement_interruptions(self):
        for name in ('library', 'publish', 'verify', 'retire'):
            self.fail = name
            with self.subTest(failure=name), self.assertRaises(subprocess.CalledProcessError):
                self.pipeline()
            self.assertFalse((self.work / 'complete').exists())
            if name == 'verify':
                self.assertNotIn('commit', self.trace)
                self.assertNotIn('retire', self.trace)
        self.pipeline()
        for action in ('candidate', 'qualify', 'build', 'sign', 'install'):
            self.assertEqual(self.trace.count(action), 1, action)
        self.assertEqual(self.trace.count('publish'), 2)
        self.assertEqual(self.trace.count('retire'), 2)
        self.assertEqual((self.work / 'complete').read_text().strip(), REL.tag)

    def test_built_marker_alone_does_not_qualify_an_interrupted_station(self):
        self.build.mkdir(parents=True)
        (self.work / 'built').write_text(SHA)
        (self.build / 'progress').write_text(f'utc READY {REL.tag} {SHA}\nutc STOP releaseReady\n')
        with self.assertRaisesRegex(ValueError, 'qualification gate'):
            self.pipeline()
        self.assertEqual(self.trace, ['candidate', 'qualify'])
        self.assertFalse((self.work / 'qualified').exists())
        self.assertFalse(self.package.exists())

    def test_stale_branch_or_wrong_channel_stops_before_qualification(self):
        with self.assertRaisesRegex(ValueError, 'Refresh local branch'):
            pipeline.pipeline(self.opt, REL.branch, 'e' * 40)
        self.work.mkdir()
        for tag, sha in [('v1.2.3-beta.1', SHA), (REL.tag, 'f' * 40)]:
            (self.work / 'candidate.json').write_text(json.dumps(dict(result=dict(tag=tag, source=sha))))
            with self.assertRaisesRegex(ValueError, 'Unexpected tag request'):
                self.pipeline()
        self.assertFalse(self.trace)


if __name__ == '__main__':
    unittest.main()
