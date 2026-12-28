"""Offline acceptance checks against a real build, with an isolated publication root."""
import io
import json
import os
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build
import library
from oracle import deploy, publish

SHA = 'a' * 40


class Library(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = root = Path(temp.name)
        previous = root / 'releases' / ('b'*40 + '-1-1')
        previous.mkdir(parents=True)
        (previous / 'index.html').write_text('previous')
        self.old = str(previous.relative_to(root))
        (root / 'current').symlink_to(self.old)
        for key, value in [('ROOT', root), ('CONFIG', root / 'verification.json')]:
            replacement = patch.object(publish, key, value)
            replacement.start()
            self.addCleanup(replacement.stop)

    def test_indexable_pages_and_search(self):
        with tarfile.open(fileobj=io.BytesIO(ARCHIVE), mode='r:') as archive:
            def read(name):
                return archive.extractfile(name).read().decode()
            index = json.loads(read('search.json'))
            self.assertNotRegex(read('search.json'), r'(?i)IBM|AS/400|iSeries')
            self.assertEqual(len(index), 209)
            self.assertEqual(len({r['url'] for r in index}), 209)
            self.assertIn('JOB', next(r['text'] for r in index if r['title'] == 'WRKACTJOB'))
            self.assertEqual(read('robots.txt').splitlines()[-1], 'Sitemap: ' + build.BASE + '/sitemap.xml')
            sitemap = ET.fromstring(read('sitemap.xml'))
            locations = {item[0].text for item in sitemap}
            self.assertEqual(len(locations), 211)
            self.assertEqual(locations, {build.BASE + '/', build.BASE + '/commands/'}
                             | {build.BASE + item['url'] for item in index})
            titles, descriptions = set(), set()
            for key in archive.getnames():
                if not key.endswith('.html'):
                    continue
                text = read(key)
                titles.add(text.split('<title>')[1].split('</title>')[0])
                descriptions.add(text.split('name="description" content="')[1].split('"')[0])
                self.assertIn('name="twitter:card"', text)
                self.assertIn('property="og:title"', text)
                footer = text.split('<footer>')[1].split('</footer>')[0]
                for url, label in [('https://github.com/sponsors/andrescastiglia', 'GitHub Sponsors'),
                                   ('https://patreon.maese.com.ar', 'Patreon')]:
                    self.assertEqual(text.count(f'href="{url}"'), 1)
                    self.assertIn(f'<a href="{url}">{label}</a>', footer)
                if key in ('404.html', 'search/index.html'):
                    self.assertIn('noindex,follow', text)
                else:
                    data = json.loads(text.split('type="application/ld+json">')[1].split('</script>')[0])
                    self.assertIn(data['url'], locations)
                    self.assertEqual(data['version'], build.RELEASE)
                if key.startswith('commands/') and key != 'commands/index.html':
                    for section in ('Authority', 'Parameters', 'Examples', 'Scope and limitations'):
                        self.assertIn('<h2>' + section + '</h2>', text)
            self.assertEqual((len(titles), len(descriptions)), (213, 213))

    def test_editorial_metadata_and_attribution(self):
        published = '2026-12-27T02:23:08Z'
        with tarfile.open(fileobj=io.BytesIO(ARCHIVE), mode='r:') as archive:
            for key in archive.getnames():
                if not key.endswith('.html'):
                    continue
                with self.subTest(page=key):
                    text = archive.extractfile(key).read().decode()
                    head, body = text.split('</head>')
                    if key in ('index.html', 'manuals/wl-1000/index.html'):
                        self.assertEqual(body.count(build.ABOUT), 1)
                        self.assertEqual(body.count(build.IBM_NOTICE), 1)
                        self.assertIn('purely visual inspiration from IBM® AS/400 and IBM® iSeries', body)
                        self.assertIn('not intended for production use', body)
                        body = body.replace(build.ABOUT, '').replace(build.IBM_NOTICE, '')
                    self.assertNotRegex(head + body, r'(?i)IBM|AS/400|iSeries')
                    if key in ('404.html', 'search/index.html'):
                        self.assertNotRegex(head, r'name="(author|date|publishdate)"|published_time|datePublished')
                        self.assertNotIn('class="byline"', body)
                        continue
                    for name, value in [('author', 'Andrés Castiglia'), ('date', '2026-12-27'),
                                        ('publishdate', '2026-12-27')]:
                        self.assertEqual(head.count(f'<meta name="{name}"'), 1)
                        self.assertIn(f'<meta name="{name}" content="{value}">', head)
                    data = json.loads(head.split('type="application/ld+json">')[1].split('</script>')[0])
                    self.assertEqual(data['author'], {'@type': 'Person', 'name': 'Andrés Castiglia'})
                    self.assertEqual(data['datePublished'], published)
                    self.assertEqual(head.count('property="article:published_time"'), int(key != 'index.html'))
                    if key != 'index.html':
                        self.assertIn(f'property="article:published_time" content="{published}"', head)
                    self.assertEqual(body.count('By Andrés Castiglia · Published '
                                                f'<time datetime="{published}">27 December 2026</time>'), 1)

    def test_release_links(self):
        target = 'https://github.com/maese-com-ar/linux400/releases'
        self.assertEqual(target, build.DOWNLOADS)
        library.safe(f'[GitHub Releases]({target})')
        for extra in ('/tree/main', '/releases/extra', '/releases?private', '/releases.evil'):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                library.safe('[Link](https://github.com/maese-com-ar/linux400' + extra + ')')
        with tarfile.open(fileobj=io.BytesIO(ARCHIVE), mode='r:') as archive:
            for key in archive.getnames():
                if key.endswith('.html'):
                    text = archive.extractfile(key).read().decode()
                    self.assertEqual(text.count(f'href="{target}"'),
                                     2 if key in ('manuals/wl-2000/index.html', 'manuals/wl-9000/index.html') else 1)
                    self.assertNotIn('linux400-releases', text)

    def test_merge_and_event(self):
        pr = dict(merged_at='now', merge_commit_sha=SHA, user=dict(login='andrescastiglia'),
                  base=dict(ref='main', repo=dict(full_name=deploy.REPO)),
                  head=dict(ref='testing', repo=dict(full_name=deploy.REPO)))
        self.assertTrue(deploy.approved_merge(pr, SHA))
        for key, value in [('merged_at', None), ('merge_commit_sha', 'b'*40),
                           ('head', dict(ref='testing', repo=dict(full_name='fork/project'))),
                           ('head', dict(ref='develop', repo=dict(full_name=deploy.REPO)))]:
            self.assertFalse(deploy.approved_merge({**pr, key: value}, SHA))
        claims = dict(sha=SHA, workflow_sha=SHA, event_name='push', repository=deploy.REPO,
                      repository_visibility='private', repository_id='1197487873', actor='andrescastiglia',
                      repository_owner='maese-com-ar', repository_owner_id='348812789',
                      actor_id='2077232', runner_environment='self-hosted', ref=deploy.MAIN,
                      workflow_ref=deploy.REPO + '/.github/workflows/oracle-ci.yml@' + deploy.MAIN,
                      run_id='2', run_attempt='1')
        self.assertEqual(publish.identify(claims), (SHA, (2, 1)))
        for key in claims:
            with self.subTest(key=key), self.assertRaises(ValueError):
                publish.identify({**claims, key: 'invalid'})

    def test_rejection_and_rollback(self):
        def failing(path):
            self.assertTrue((path / 'commands/wrkactjob/index.html').exists())
            raise RuntimeError('simulated origin failure')
        with self.assertRaises(RuntimeError):
            publish.publish(ARCHIVE, SHA, (2, 1), failing)
        self.assertEqual(os.readlink(self.root / 'current'), self.old)
        publish.CONFIG.write_text(json.dumps({'google-site-verification': 'test_id_01', 'msvalidate.01': '0123ABCD'}))
        publish.publish(ARCHIVE, SHA, (2, 2), lambda path: self.assertTrue((path / 'sitemap.xml').exists()))
        self.assertEqual(os.readlink(self.root / 'previous'), self.old)
        text = (self.root / 'current/index.html').read_text()
        self.assertIn('name="google-site-verification" content="test_id_01"', text)
        self.assertIn('name="msvalidate.01" content="0123ABCD"', text)
        with self.assertRaises(ValueError):
            publish.publish(ARCHIVE, SHA, (2, 2), lambda _: None)
        publish.activate(self.old, lambda path: self.assertEqual((path / 'index.html').read_text(), 'previous'))
        self.assertEqual(os.readlink(self.root / 'current'), self.old)

    def test_archive_boundary(self):
        with self.assertRaises(ValueError):
            publish.inject(b'<!-- verification -->', {'msvalidate.01': '"><script>'})
        for name, kind in [('../escape', tarfile.REGTYPE), ('index.html', tarfile.SYMTYPE),
                           ('scripts/private.py', tarfile.REGTYPE)]:
            stream = io.BytesIO()
            with tarfile.open(fileobj=stream, mode='w') as bundle:
                member = tarfile.TarInfo(name)
                member.size, member.type = 1, kind
                bundle.addfile(member, io.BytesIO(b'x'))
            with self.assertRaises(ValueError):
                publish.stage(stream.getvalue(), self.root, {})


if __name__ == '__main__':
    ARCHIVE = Path(sys.argv.pop(1)).read_bytes()
    unittest.main()
