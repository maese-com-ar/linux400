"""Exercise version retention, isolated search, metadata and the deployment archive offline."""
from hashlib import sha256
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build
from oracle import publish
import versions


def locations(xml):
    return {item[0].text for item in ET.fromstring(xml)}


class Editions(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        cls.source = build.generate()
        # Test-only archived editions have distinct content and publication labels.
        cls.ga = cls.edition('v1.10.0')
        cls.old = cls.edition('v1.9.0-ga', legacy=True)
        cls.beta = cls.edition('v2.0.0-beta.1')
        cls.alfa = cls.edition('v3.0.0-alfa.10', '3.0.0-alpha.10')
        cls.superseded = cls.edition('v3.0.0-alfa.9')
        cls.inputs = [cls.old, cls.superseded, cls.alfa, cls.beta, cls.ga]
        cls.tags = ['v1.10.0-ga', 'v1.9.0-ga', 'v2.0.0-beta.1', 'v3.0.0-alfa.10']
        cls.combined = versions.combine(cls.inputs)
        cls.manifest = json.loads(cls.combined['versions.json'])

    @classmethod
    def edition(cls, tag, label=None, legacy=False):
        label = label or versions.parse_tag(tag).version
        files = {}
        for name, data in cls.source.items():
            if name.endswith(('.html', '.json')):
                data = data.replace(build.RELEASE.encode(), label.encode())
            if legacy and name.endswith('.html'):
                data = data.replace(build.BADGE.encode(), b'')
                data = data.replace(build.support_links().encode(), versions.LEGACY_SPONSOR.encode())
            files[name] = data
        archive = cls.root / (tag + '.tar')
        build.bundle(files, archive)
        return tag, sha256(archive.read_bytes()).hexdigest(), archive

    def test_support_links_in_current_and_retained_editions(self):
        for name, data in self.combined.items():
            if name.endswith('.html'):
                with self.subTest(name=name):
                    footer = data.decode().split('<footer>')[1].split('</footer>')[0]
                    self.assertEqual(footer.count(build.support_links()), 1)
                    self.assertNotIn(versions.LEGACY_SPONSOR, footer)
        self.assertEqual(sha256(self.old[2].read_bytes()).hexdigest(), self.old[1])

    def test_distroscope_only_on_library_home_pages(self):
        homes = {'index.html'} | {f'versions/{tag}/index.html' for tag in self.tags}
        for files, expected in [(self.source, {'index.html'}), (self.combined, homes)]:
            for name, data in files.items():
                if name.endswith('.html'):
                    footer = data.decode().split('<footer>')[1].split('</footer>')[0]
                    self.assertEqual(data.count(build.DISTROSCOPE.encode()), int(name in expected), name)
                    self.assertEqual(footer.count(build.BADGE), int(name in expected), name)
        self.assertIn('aria-label="Waimanu Linux analysed by DistroScope"', build.BADGE)
        self.assertIn('<svg ', build.BADGE)
        self.assertNotIn('src=', build.BADGE)

    def test_footer_update_preserves_manual_examples(self):
        example = '<pre>' + versions.LEGACY_SPONSOR + '</pre>'
        page = build.page('/', 'WL-0001', 'Guide', 'Guide', example)
        old = page.replace(build.support_links(), versions.LEGACY_SPONSOR)
        self.assertEqual(versions.render(old, build.RELEASE, '/', '', '', ''), page)

    def test_selection_and_previous_manifest(self):
        self.assertEqual(self.manifest['default'], self.tags[0])
        self.assertEqual([item['tag'] for item in self.manifest['versions']], self.tags)
        beta, _ = versions.select([self.beta, self.alfa], None)
        self.assertEqual(beta['default'], self.beta[0])
        for remove in (self.ga, self.old, self.beta, self.alfa):
            with self.subTest(remove=remove[0]), self.assertRaises(ValueError):
                versions.select([item for item in self.inputs if item != remove], self.manifest)
        with self.assertRaises(ValueError):
            versions.select([self.ga, ('v1.10.0-ga', *self.ga[1:])], None)
        with self.assertRaises(ValueError):
            versions.select([*self.inputs[:-1], ('v1.10.0', '0'*64, self.ga[2])], self.manifest)
        next_beta = ('v2.0.0-beta.10', '1'*64, 'next.tar')
        updated, _ = versions.select([next_beta, *self.inputs], self.manifest)
        self.assertEqual(updated['versions'][2]['tag'], next_beta[0])

    def test_nested_navigation_and_search(self):
        for tag in self.tags:
            prefix = f'/versions/{tag}'
            canonical = '' if tag == self.tags[0] else prefix
            def read(name):
                return self.combined[prefix[1:] + '/' + name].decode()
            index = json.loads(read('search.json'))
            self.assertEqual(len(index), 209)
            self.assertTrue(all(row['url'].startswith(prefix + '/') for row in index))
            self.assertIn(f'fetch("{prefix}/search.json")', read('library.js'))
            path = '/commands/wrkactjob/'
            self.assertEqual(next(row['url'] for row in index if row['title'] == 'WRKACTJOB'), prefix + path)
            body = read('commands/wrkactjob/index.html')
            for target in self.tags:
                self.assertIn(f'href="/versions/{target}{path}"', body)
            self.assertNotIn(self.superseded[0], body)
            self.assertIn(f'<summary>Versions · {tag}</summary>', body)
            self.assertIn(f'action="{prefix}/search/"', body)
            self.assertIn(f'href="{prefix}/library.css"', body)
            self.assertIn(f'src="{prefix}/emblem.svg"', body)
            self.assertIn(f'property="og:url" content="{build.BASE}{canonical}{path}"', body)
            data = json.loads(body.partition('type="application/ld+json">')[2].partition('</script>')[0])
            self.assertEqual(data['url'], build.BASE + canonical + path)
            self.assertEqual(data['isPartOf']['url'], build.BASE + canonical + '/')
            self.assertEqual(data['image'], build.BASE + prefix + '/emblem.png')
            self.assertEqual(data['version'].replace('-alpha.', '-alfa.'), versions.parse_tag(tag).version)
            for name in ('index.html', '404.html', 'search/index.html', 'manuals/wl-1000/index.html'):
                self.assertIn(f'<summary>Versions · {tag}</summary>', read(name))

    def test_sitemap_and_verification(self):
        unique = set()
        for tag in self.tags:
            urls = locations(self.combined[f'versions/{tag}/sitemap.xml'])
            self.assertEqual(len(urls), 211)
            self.assertTrue(unique.isdisjoint(urls))
            unique.update(urls)
        self.assertEqual(unique, locations(self.combined['sitemap.xml']))
        self.assertIn(build.BASE + '/', unique)
        self.assertNotIn(build.BASE + '/versions/' + self.tags[0] + '/', unique)
        self.assertEqual([name for name, data in self.combined.items() if versions.MARKER.encode() in data],
                         ['index.html'])

    def test_reproducible_and_publishable(self):
        first, second = self.root / 'first.tar', self.root / 'second.tar'
        build.bundle(self.combined, first)
        build.bundle(versions.combine(reversed(self.inputs), self.manifest), second)
        self.assertEqual(first.read_bytes(), second.read_bytes())
        directory = self.root / 'stage'
        directory.mkdir()
        publish.stage(io.BytesIO(first.read_bytes()), directory, {}, combined=True)
        self.assertEqual(list(publish.versions(directory)), self.tags)

    def test_missing_command_falls_back_to_the_edition_home(self):
        command = 'commands/example/index.html'
        sites = {self.tags[0]: ('1.10.0', {command: b''}), self.tags[1]: ('1.9.0', {})}
        links = versions.selector(sites, self.tags[0], command)
        self.assertIn('href="/versions/v1.10.0-ga/commands/example/"', links)
        self.assertIn('href="/versions/v1.9.0-ga/"', links)
        self.assertNotIn('href="/versions/v1.9.0-ga/commands/example/"', links)

    def test_input_boundaries(self):
        with self.assertRaises(ValueError):
            versions.combine([(self.ga[0], '0' * 64, self.ga[2])])
        with self.assertRaises(ValueError):
            versions.combine([('v1.0.0', *self.ga[1:])])
        with self.assertRaises(ValueError):
            versions.combine([self.alfa, (self.superseded[0], '0' * 64, self.superseded[2])])
        for tag in ('../archive', 'v1.0.0-alpha.3', 'v1.0.0-beta.0', 'v1.0.0-ga/'):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                versions.combine([(tag, *self.ga[1:])])
        unsafe = self.root / 'unsafe.tar'
        build.bundle({'../private': b'not a library member'}, unsafe)
        with self.assertRaises(ValueError):
            versions.combine([('v1.0.0', sha256(unsafe.read_bytes()).hexdigest(), unsafe)])


if __name__ == '__main__':
    unittest.main()
