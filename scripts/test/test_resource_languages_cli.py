#!/usr/bin/env python3
"""Actual RPG/COBOL profile3 artifact commands; never map or invoke images.
Requires an explicit already-built srv400c and existing project toolchain.
"""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.environ.get('L400_SRV400C'), 'explicit existing srv400c required')
class ResourceLanguagesCLI(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.repo = Path(__file__).resolve().parents[2]
        cls.binary = Path(os.environ['L400_SRV400C'])
        cls.directory = tempfile.TemporaryDirectory(prefix='resource-languages-cli-')
        cls.addClassCleanup(cls.directory.cleanup)
        cls.root = Path(cls.directory.name)
        cls.configs = {}
        cls.sources = {
            'rpg': cls.repo / 'libl400/src/service/activation/binder/rpg/resources/program.rpgle',
            'cobol': cls.repo / 'libl400/src/service/activation/binder/image/resources/cobol/program.cob',
        }
        cls.packages, cls.images, cls.reports = {}, {}, {}
        cls.frontend = Path(os.environ['L400_RESOURCE_RPG_FRONTEND'])
        cls.native = ['--rustc', os.environ['RUSTC'], '--frontend-rlib', str(cls.frontend),
                      '--frontend-dependencies', str(cls.frontend.parent),
                      '--frontend-sha256', hashlib.sha256(cls.frontend.read_bytes()).hexdigest()]
        for lang in cls.sources:
            config = cls.repo / 'scripts/test/fixtures/resource_cli' / (lang + '.json')
            cls.configs[lang] = config
            package, image = cls.root / (lang + '.pkg'), cls.root / (lang + '.image')
            result = cls.invoke('compile', '--input', cls.sources[lang], '--config', config,
                                '--output', package, *cls.tools(lang))
            if result.returncode:
                raise AssertionError(result.stderr)
            cls.reports[lang] = json.loads(result.stdout)
            cls.packages[lang] = package
            result = cls.invoke('build-image', '--input', package, '--config', config,
                                '--output', image, *cls.image_tools(lang))
            if result.returncode:
                raise AssertionError(result.stderr)
            cls.images[lang] = image
        if os.environ.get('L400_RESOURCE_LANGUAGES_EVIDENCE'):
            Path(os.environ['L400_RESOURCE_LANGUAGES_EVIDENCE']).write_text(json.dumps({
                'binary_sha256': hashlib.sha256(cls.binary.read_bytes()).hexdigest(),
                'packages': cls.reports,
                'source_sha256': {k: hashlib.sha256(v.read_bytes()).hexdigest() for k, v in cls.sources.items()},
                'images': {k: hashlib.sha256(v.read_bytes()).hexdigest() for k, v in cls.images.items()},
                'images_loaded': False, 'resources_resolved': False, 'runtime_installed': False,
            }, indent=2) + '\n')

    @classmethod
    def tools(cls, lang):
        return cls.native if lang == 'rpg' else ['--cobc', os.environ['COBC']]

    @classmethod
    def image_tools(cls, lang):
        return cls.native if lang == 'rpg' else []

    @classmethod
    def invoke(cls, *args, env=None):
        environment = os.environ.copy()
        environment.pop('L400_TOOLCHAIN_ARTIFACT_ONLY', None)
        if env:
            environment.update(env)
        return subprocess.run([str(cls.binary), 'resources', *map(str, args)],
                              capture_output=True, text=True, env=environment, timeout=60)

    def reject(self, *args, **kwargs):
        r = self.invoke(*args, **kwargs)
        self.assertNotEqual(r.returncode, 0, r.stdout)
        self.assertTrue(r.stderr)
        return r

    def config(self, lang, name, mutate):
        c = json.loads(self.configs[lang].read_text())
        mutate(c)
        path = self.root / (lang + '-' + name + '.json')
        path.write_text(json.dumps(c))
        return path

    def test_real_packages_inspect_without_compilers_and_preserve_language_contracts(self):
        for lang in self.sources:
            with self.subTest(lang=lang):
                config = json.loads(self.configs[lang].read_text())
                report = self.reports[lang]
                self.assertEqual((report['language'], report['kind'], report['native_abi']), (lang, 'resource-package', 3))
                self.assertEqual(report['config'], config)
                self.assertEqual(report['source_sha256'], hashlib.sha256(self.sources[lang].read_bytes()).hexdigest())
                self.assertEqual(report['artifact_sha256'], hashlib.sha256(self.packages[lang].read_bytes()).hexdigest())
                result = self.invoke('inspect', '--input', self.packages[lang], '--config', self.configs[lang], env={'PATH': ''})
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(result.stdout), report)
                result = self.invoke('inspect', '--input', self.packages[lang], env={'PATH': ''})
                self.assertEqual(result.returncode, 0, result.stderr)
                for key in ['provenance_verified', 'resources_resolved', 'module_executed', 'runtime_activated']:
                    self.assertFalse(report[key])
                self.assertEqual(self.packages[lang].stat().st_mode & 0o777, 0o600)
                self.assertFalse(any(k.startswith('user.l400') for k in os.listxattr(self.packages[lang])))

    def test_real_images_are_unloaded_data_with_expected_contracts_and_hashes(self):
        for lang in self.sources:
            with self.subTest(lang=lang):
                result = self.invoke('inspect-image', '--input', self.images[lang], '--config', self.configs[lang], env={'PATH': ''})
                self.assertEqual(result.returncode, 0, result.stderr)
                r = json.loads(result.stdout)
                self.assertEqual((r['language'], r['kind'], r['native_abi']), (lang, 'resource-image', 3))
                self.assertEqual(r['receipt']['manifest']['config'], json.loads(self.configs[lang].read_text()))
                self.assertEqual(r['receipt']['manifest']['package_sha256'], hashlib.sha256(self.packages[lang].read_bytes()).hexdigest())
                self.assertEqual(r['bundle_sha256'], hashlib.sha256(self.images[lang].read_bytes()).hexdigest())
                self.assertEqual(len(r['required_symbols']), 4)
                for key in ['provenance_verified', 'resources_resolved', 'image_loaded', 'callbacks_executed', 'runtime_activated']:
                    self.assertFalse(r[key])
                self.assertEqual(self.images[lang].stat().st_mode & 0o777, 0o600)
                self.assertFalse(any(k.startswith('user.l400') for k in os.listxattr(self.images[lang])))

    def test_config_validation_is_compiler_free_and_rejects_wrong_versions_and_fields(self):
        for lang in self.sources:
            result = self.invoke('check-config', '--config', self.configs[lang], env={'PATH': ''})
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(json.loads(result.stdout)['compiler_executed'])
            for key, value in [('config_version', 99), ('language', 'unknown'), ('activate', True)]:
                path = self.config(lang, key, lambda c, k=key, v=value: c.__setitem__(k, v))
                self.reject('check-config', '--config', path, env={'PATH': ''})
                dest = self.root / (lang + '-bad-config.pkg')
                self.reject('compile', '--input', self.sources[lang], '--config', path, '--output', dest, *self.tools(lang), env={'PATH': ''})
                self.assertFalse(dest.exists())

    def test_valid_but_different_pins_resources_and_signatures_reject_before_build(self):
        mutations = {
            'pin': lambda c: c['profile']['imports'][0].__setitem__('artifact_sha256', '0' * 64),
            'sql': lambda c: c['requirements'].__setitem__('sql', False),
            'display': lambda c: c['requirements']['display'].__setitem__('object_id', 'other'),
            'signature': lambda c: c['descriptor']['exports'][0].__setitem__('semantic_version', 2),
        }
        for lang in self.sources:
            for name, mutate in mutations.items():
                with self.subTest(lang=lang, change=name):
                    config = self.config(lang, name, mutate)
                    self.assertEqual(self.invoke('check-config', '--config', config, env={'PATH': ''}).returncode, 0)
                    self.reject('inspect', '--input', self.packages[lang], '--config', config, env={'PATH': ''})
                    self.reject('inspect-image', '--input', self.images[lang], '--config', config, env={'PATH': ''})
                    dest = self.root / (lang + '-bad-' + name + '.image')
                    rejected = self.reject('build-image', '--input', self.packages[lang], '--config', config, '--output', dest, *self.image_tools(lang), env={'PATH': ''})
                    self.assertIn('differ', rejected.stderr.lower())
                    self.assertFalse(dest.exists())
        self.assertFalse(list(self.root.glob('.srv400c-resources-*')))

    def test_existing_destinations_and_symlinks_are_preserved(self):
        for lang in self.sources:
            p, image = self.packages[lang], self.images[lang]
            original = (p.read_bytes(), image.read_bytes())
            self.reject('compile', '--input', self.sources[lang], '--config', self.configs[lang], '--output', p, *self.tools(lang))
            self.reject('build-image', '--input', p, '--config', self.configs[lang], '--output', image, *self.image_tools(lang))
            link = self.root / (lang + '-link')
            link.symlink_to(image)
            self.reject('build-image', '--input', p, '--config', self.configs[lang], '--output', link, *self.image_tools(lang))
            self.assertTrue(link.is_symlink())
            self.assertEqual((p.read_bytes(), image.read_bytes()), original)
            source_link = self.root / (lang + '-source-link')
            source_link.symlink_to(self.sources[lang])
            dest = self.root / (lang + '-from-link.pkg')
            self.reject('compile', '--input', source_link, '--config', self.configs[lang], '--output', dest, *self.tools(lang))
            self.assertFalse(dest.exists())
        self.assertFalse(list(self.root.glob('.srv400c-resources-*')))

    def test_cross_languages_packages_images_and_corruption_do_not_fall_through(self):
        for lang, other in [('rpg', 'cobol'), ('cobol', 'rpg')]:
            self.reject('inspect', '--input', self.packages[lang], '--config', self.configs[other])
            self.reject('inspect-image', '--input', self.images[lang], '--config', self.configs[other])
            self.reject('inspect', '--input', self.images[lang])
            self.reject('inspect-image', '--input', self.packages[lang], '--config', self.configs[lang])
            for source in [self.packages[lang], self.images[lang]]:
                bad = self.root / (lang + '-corrupt')
                data = bytearray(source.read_bytes())
                data[-1] ^= 1
                bad.write_bytes(data)
                if source == self.packages[lang]:
                    self.reject('inspect', '--input', bad)
                else:
                    self.reject('inspect-image', '--input', bad, '--config', self.configs[lang])

    def test_wrong_missing_and_cross_language_tools_never_publish(self):
        for lang in self.sources:
            dest = self.root / (lang + '-wrong-tools.pkg')
            self.reject('compile', '--input', self.sources[lang], '--config', self.configs[lang], '--output', dest)
            wrong = ['--cobc', '/missing'] if lang == 'rpg' else self.native
            self.reject('compile', '--input', self.sources[lang], '--config', self.configs[lang], '--output', dest, *wrong)
            self.assertFalse(dest.exists())
        wrong_native = copy.copy(self.native)
        wrong_native[-1] = '0' * 64
        dest = self.root / 'rpg-wrong-frontend.pkg'
        self.reject('compile', '--input', self.sources['rpg'], '--config', self.configs['rpg'], '--output', dest, *wrong_native)
        self.assertFalse(dest.exists())
        self.assertFalse(list(self.root.glob('.srv400c-resources-*')))

    def test_real_compiler_failures_missing_modules_and_rpg_signatures_do_not_publish(self):
        for lang in self.sources:
            source = self.root / ('bad-' + self.sources[lang].name)
            if lang == 'rpg':
                source.write_text(self.sources[lang].read_text().replace('packed(18:2)', 'packed(17:2)'))
            else:
                source.write_text(self.sources[lang].read_text().replace('RESRUN', 'MISSINGRUN'))
            dest = self.root / (lang + '-bad-source.pkg')
            self.reject('compile', '--input', source, '--config', self.configs[lang], '--output', dest, *self.tools(lang))
            self.assertFalse(dest.exists())
        self.assertFalse(list(self.root.glob('.srv400c-resources-*')))

    def test_execution_installation_and_runtime_flags_remain_unavailable(self):
        for lang in self.sources:
            for flag in ['--load', '--run', '--install', '--activate', '--runtime']:
                dest = self.root / (lang + '-forbidden.image')
                self.reject('build-image', '--input', self.packages[lang], '--config', self.configs[lang], '--output', dest, *self.image_tools(lang), flag)
                self.assertFalse(dest.exists())


if __name__ == '__main__':
    unittest.main(verbosity=2)
