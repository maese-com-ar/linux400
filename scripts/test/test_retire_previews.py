"""Synthetic public release, registry, recovery and retry tests. Never contact external systems."""
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from urllib.parse import unquote

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'ci'))
import retire_previews as policy

TAG = 'v0.3.0-alfa.3'
SHA = 'c' * 40
OLD_VERSION = '0.3.0-alfa.2'
OLD = 'v' + OLD_VERSION
OLD_ID = 122
OLD_REF = 'b' * 40
NEW_VERSION = '0.3.0-alfa.3'


def digest(data):
    return 'sha256:' + hashlib.sha256(data).hexdigest()


class Recovery(unittest.TestCase):
    def test_restore_isolated_synthetic_git_tag(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            folder = root / 'evidence'
            folder.mkdir()
            external = policy.external

            def git(*args):
                return external(['git', '-c', 'user.name=Fixture', '-c', 'user.email=test@example.invalid',
                                 *args], root).decode().strip()

            git('init', '--quiet')
            (root / 'manifest.json').write_bytes(b'{}')
            git('add', 'manifest.json')
            git('commit', '--quiet', '-m', 'Local synthetic fixture')
            git('tag', '-a', OLD, '-m', 'Local annotated preview')
            tag = dict(sha=git('rev-parse', OLD), object=dict(sha=git('rev-parse', 'HEAD')))

            def local_only(command, directory):
                local = [str(root) if value == f'https://github.com/{policy.REPO}.git' else value
                         for value in command]
                self.assertFalse(any('://' in value for value in local))
                return external(local, directory)

            with patch.object(policy, 'external', local_only):
                policy.git_bundle(folder, dict(repo=policy.REPO, tag=OLD), tag)
                self.assertTrue((folder / 'tag.bundle').is_file())


class Retirement(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / 'private'
        self.args = SimpleNamespace(repo=policy.REPO, tag=TAG, sha=SHA, backup=self.root, apply=False)
        self.images = {OLD_VERSION: b'old', NEW_VERSION: b'new', 'alfa': b'new', 'preview': b'new'}
        self.files, self.releases, self.tags = {}, {}, {}
        self.create(policy.REPO, TAG, 123, 'a' * 40)
        self.create(policy.REPO, OLD, OLD_ID, OLD_REF)
        self.site = dict(default=TAG, versions=[dict(tag=TAG, path=f'/versions/{TAG}/',
                                                     sha256=digest(self.files[TAG]['site.tar'])[7:])])
        self.deleted = []
        self.extra = []
        self.interrupt = False
        environment = patch.dict(os.environ, {}, clear=True)
        environment.start()
        self.addCleanup(environment.stop)
        for name, method in [('api', self.api), ('request', self.request), ('git_bundle', self.bundle),
                             ('skopeo', self.skopeo), ('gh', self.gh), ('hub_access', lambda: 'synthetic')]:
            replacement = patch.object(policy, name, side_effect=method)
            replacement.start()
            self.addCleanup(replacement.stop)
        browser = patch.object(policy, 'build_opener')
        browser.start().return_value.open.side_effect = self.open_asset
        self.addCleanup(browser.stop)
        calls = patch.object(policy.subprocess, 'check_output', side_effect=AssertionError('Unexpected process'))
        calls.start()
        self.addCleanup(calls.stop)

    def create(self, repo, tag, rid, ref):
        kind, version = policy.coordinate(repo, tag)
        files = self.files[tag] = {n: n.encode() for n in policy.expected_assets(version)
                                   if n not in ('SHA256SUMS', 'manifest.json', 'site.tar')}
        files['SHA256SUMS'] = ''.join(f'{digest(b)[7:]}  {n}\n' for n, b in files.items()).encode()
        manifest = policy.encode(dict(release_tag=tag, version=version, source_commit=SHA,
                                      docker=dict(repository=policy.IMAGE, digest=digest(self.images[version]),
                                                  scout=dict(age_cves=0)),
                                      assets_sha256={k: digest(v)[7:] for k, v in files.items()}))
        files.update({'manifest.json': manifest, 'site.tar': tag.encode()})
        assets = [dict(name=k, id=i, state='uploaded', size=len(v), digest=digest(v),
                       browser_download_url=f'https://github.com/{repo}/releases/download/{tag}/{k}')
                  for i, (k, v) in enumerate(files.items(), start=1)]
        self.releases[repo, tag] = dict(id=rid, tag_name=tag, assets=assets, draft=False, published_at='now',
                                        body='Original notes', prerelease=kind.channel != 'ga')
        self.tags[repo, tag] = dict(tag=tag, sha=ref, verification=dict(verified=True),
                                    object=dict(type='commit', sha=SHA))

    def api(self, repo, path, optional=False):
        self.assertEqual(repo, policy.REPO)
        if path == '':
            return dict(id=policy.REPO_ID, full_name=policy.REPO, private=False)
        if path.startswith('/releases?'):
            return [item for (name, _), item in self.releases.items() if name == repo] + self.extra
        if path.startswith('/releases/tags/'):
            return self.releases.get((repo, unquote(path.split('/tags/')[1])))
        if path.startswith('/releases/'):
            return next((r for (name, _), r in self.releases.items()
                         if name == repo and r['id'] == int(path.split('/')[-1])), None)
        if path.startswith('/git/ref/tags/'):
            name = path.split('/tags/')[1]
            tag = self.tags.get((repo, name))
            return dict(ref='refs/tags/' + name, object=dict(type='tag', sha=tag['sha'])) if tag else None
        if path.startswith('/git/tags/'):
            return next(t for t in self.tags.values() if t['sha'] == path.split('/')[-1])
        self.fail(path)

    def open_asset(self, url, timeout):
        tag, name = url.split('/download/')[1].rsplit('/', 1)
        stream = io.BytesIO(self.files[tag][name])
        stream.status = 200
        return stream

    def bundle(self, folder, info, tag):
        (folder / 'tag.bundle').write_bytes(policy.encode(tag))

    def skopeo(self, *args):
        if args[0] == 'list-tags':
            return policy.encode(dict(Repository='docker.io/' + policy.IMAGE, Tags=list(self.images)))
        if args[0] == 'copy':
            directory = Path(args[-1].removeprefix('dir:'))
            directory.mkdir()
            (directory / 'manifest.json').write_bytes(b'old')
            return b''
        self.assertEqual(args[0], 'inspect')
        if args[-1].startswith('dir:'):
            return (Path(args[-1][4:]) / 'manifest.json').read_bytes()
        return self.images[args[-1].split(':')[-1]]

    def request(self, url, **kwargs):
        if url == policy.LIBRARY:
            return self.site
        self.assertEqual(kwargs, dict(method='DELETE', token='synthetic'))
        self.assertEqual(url, policy.HUB + '/namespaces/acastiglia/repositories/linux400/tags/' + OLD_VERSION)
        self.deleted.append('image')
        self.images.pop(OLD_VERSION)

    def gh(self, resource, *args):
        if resource == 'user':
            return policy.encode(dict(login=policy.OWNER))
        if not args:
            return policy.encode(dict(permissions=dict(push=True)))
        self.assertEqual(args, ('--method', 'DELETE'))
        prefix = 'repos/' + policy.REPO
        if resource == prefix + '/releases/' + str(OLD_ID):
            self.deleted.append('release')
            del self.releases[policy.REPO, OLD]
            if self.interrupt:
                raise TimeoutError('simulated lost response')
        else:
            self.assertEqual(resource, prefix + '/git/refs/tags/' + OLD)
            self.deleted.append('tag')
            del self.tags[policy.REPO, OLD]
        return b''

    def run_policy(self):
        with patch('builtins.print'):
            policy.run(self.args)

    def test_dry_run_backup_and_exact_retry_after_failure(self):
        self.extra = [dict(tag_name=t, draft=False, prerelease=True)
                      for t in ['v1.0.0', 'v1.0.0-ga', 'v0.1.0-beta.1', 'ptf-123', 'unrelated']]
        self.run_policy()
        policy.hub_access.assert_not_called()
        self.assertEqual(self.deleted, [])
        directory = self.root / 'verified' / 'evidence' / OLD_VERSION
        for name in ('tag.bundle', 'release.json', 'tag.json', 'assets/SHA256SUMS', 'image/manifest.json'):
            self.assertTrue((directory / name).is_file())
        self.args.apply = self.interrupt = True
        with self.assertRaises(TimeoutError):
            self.run_policy()
        self.assertEqual(self.deleted, ['release'])
        self.run_policy()
        self.run_policy()
        self.assertEqual(self.deleted, ['release', 'tag', 'image'])
        self.assertIn((policy.REPO, TAG), self.releases)
        self.assertIn(NEW_VERSION, self.images)

    def test_replacement_unavailable_or_corrupt(self):
        self.args.apply = True
        for item, key, value in [(self.images, 'preview', b'wrong'), (self.images, NEW_VERSION, b'wrong'),
                                 (self.site['versions'][0], 'sha256', '0' * 64),
                                 (self.files[TAG], 'GUIDE.md', b'corrupt'),
                                 (self.files[OLD], 'GUIDE.md', b'corrupt'),
                                 (self.tags[policy.REPO, TAG]['verification'], 'verified', False),
                                 (self.tags[policy.REPO, OLD]['verification'], 'verified', False),
                                 (self.files[TAG], 'site.tar', b'changed')]:
            with self.subTest(field=key), patch.dict(item, {key: value}), self.assertRaises(ValueError):
                self.run_policy()
        self.assertEqual(self.deleted, [])
        policy.hub_access.assert_not_called()

    def test_changed_backup_or_repointed_tag_blocks_apply(self):
        self.run_policy()
        self.args.apply = True
        with patch.dict(self.tags[policy.REPO, OLD], sha='9' * 40), self.assertRaises(ValueError):
            self.run_policy()
        (self.root / 'verified' / 'evidence' / OLD_VERSION / 'tag.bundle').write_bytes(b'corrupt')
        with self.assertRaisesRegex(ValueError, 'backup hashes'):
            self.run_policy()
        self.assertEqual(self.deleted, [])

    def test_orphan_tags_and_newer_previews(self):
        self.args.apply = True
        del self.releases[policy.REPO, OLD]
        self.extra = [dict(tag_name='v0.3.0-alfa.4', draft=False, prerelease=True)]
        with self.assertRaisesRegex(ValueError, 'Newer'):
            self.run_policy()
        self.extra.clear()
        self.run_policy()
        self.assertEqual(self.deleted, [])
        self.assertIn((policy.REPO, OLD), self.tags)
        self.assertIn(OLD_VERSION, self.images)

    def test_full_release_never_retires_previews(self):
        with patch.object(policy, 'api', return_value=list(self.releases.values())):
            self.assertEqual(list(policy.candidates(policy.parse_tag('v0.3.0'))), [])

    def test_source_channel_selection_and_unexpected_assets(self):
        previous = 'v0.3.0-alfa.1'
        self.images[previous[1:]] = b'previous'
        self.create(policy.REPO, previous, 456, 'e' * 40)
        selected = list(policy.candidates(policy.parse_tag(TAG)))
        self.assertEqual({info['tag'] for info in selected}, {previous, OLD})
        self.releases[policy.REPO, previous]['assets'][0]['browser_download_url'] = 'https://example.invalid/'
        with self.assertRaisesRegex(ValueError, 'download URL'):
            self.run_policy()
        self.assertEqual(self.deleted, [])

    def test_site_asset_and_github_release_redirect(self):
        info = policy.identity(policy.REPO, self.releases[policy.REPO, TAG])
        origin = policy.Request(info['assets']['site.tar']['url'])
        redirect = policy.OnlyAssets().redirect_request
        url = 'https://release-assets.githubusercontent.com/github-production-release-asset/test'
        self.assertEqual(redirect(origin, None, 302, '', {}, url).full_url, url)
        for unexpected in ('http://release-assets.githubusercontent.com/test', 'https://example.invalid/test'):
            with self.assertRaises(ValueError):
                redirect(origin, None, 302, '', {}, unexpected)

    def test_reject_other_repositories_before_lookup(self):
        self.args.repo = 'other/project'
        with self.assertRaises(ValueError):
            self.run_policy()
        policy.api.assert_not_called()

    def test_no_github_job(self):
        with patch.dict(os.environ, GITHUB_ACTIONS='true'), self.assertRaises(ValueError):
            self.run_policy()
        policy.api.assert_not_called()


if __name__ == '__main__':
    unittest.main()
