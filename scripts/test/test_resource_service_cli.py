#!/usr/bin/env python3
"""Actual C ABI3 artifact CLI; compile/link/inspect only, no native entry or runtime.
Requires explicit own fixtures and an already built srv400c. No SDK downloads.
"""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.environ.get('L400_RESOURCE_CLI_FIXTURES'), 'explicit own resource fixture directory required')
class ResourceCLI(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sources = Path(os.environ['L400_RESOURCE_CLI_FIXTURES'])
        cls.binary = Path(os.environ['L400_SRV400C'])
        cls.directory = tempfile.TemporaryDirectory(prefix='resource-cli-')
        cls.addClassCleanup(cls.directory.cleanup)
        cls.root = Path(cls.directory.name)
        cls.config = json.loads((cls.sources / 'config.json').read_text())
        cls.output = cls.root / 'own-resource.pkg'
        result = cls.invoke('compile', '--input', cls.sources / 'own.c', '--config', cls.sources / 'config.json', '--output', cls.output)
        if result.returncode:
            raise AssertionError(result.stderr)
        cls.report = json.loads(result.stdout)
        if os.environ.get('L400_RESOURCE_CLI_EVIDENCE'):
            Path(os.environ['L400_RESOURCE_CLI_EVIDENCE']).write_text(json.dumps(dict(binary_sha256=hashlib.sha256(cls.binary.read_bytes()).hexdigest(), config_sha256=hashlib.sha256((cls.sources / 'config.json').read_bytes()).hexdigest(), source_sha256=hashlib.sha256((cls.sources / 'own.c').read_bytes()).hexdigest(), artifact=cls.report, installed_runtime=False), indent=2) + '\n')

    @classmethod
    def invoke(cls, *args, env=None):
        environment = os.environ.copy()
        environment.pop('L400_TOOLCHAIN_ARTIFACT_ONLY', None)
        if env:
            environment.update(env)
        return subprocess.run([str(cls.binary), 'resources', *map(str, args)], capture_output=True, text=True, env=environment, timeout=60)

    def reject(self, *args, **kwargs):
        result = self.invoke(*args, **kwargs)
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertTrue(result.stderr)
        return result

    def write_config(self, label, config):
        path = self.root / f'{label}.json'
        path.write_text(json.dumps(config))
        return path

    @classmethod
    def image(cls):
        destination = cls.root / 'own-resource-image.bundle'
        if not destination.exists():
            result = cls.invoke('build-image', '--input', cls.output, '--config', cls.sources / 'config.json', '--output', destination)
            if result.returncode:
                raise AssertionError(result.stderr)
            report = json.loads(result.stdout)
            if os.environ.get('L400_RESOURCE_IMAGE_EVIDENCE'):
                Path(os.environ['L400_RESOURCE_IMAGE_EVIDENCE']).write_text(json.dumps(dict(binary_sha256=hashlib.sha256(cls.binary.read_bytes()).hexdigest(), image=report, generated_image_loaded=False), indent=2) + '\n')
        return destination

    def test_image_real_link_and_compiler_free_inspection_preserve_abi3_resources(self):
        image = self.image()
        result = self.invoke('inspect-image', '--input', image, '--config', self.sources / 'config.json', env={'PATH': ''})
        self.assertEqual(result.returncode, 0, result.stderr)
        r = json.loads(result.stdout)
        self.assertEqual((r['language'], r['kind'], r['native_abi']), ('c', 'resource-image', 3))
        self.assertEqual(r['receipt']['manifest']['config'], self.config)
        self.assertEqual(r['receipt']['manifest']['package_sha256'], hashlib.sha256(self.output.read_bytes()).hexdigest())
        self.assertEqual(r['bundle_sha256'], hashlib.sha256(image.read_bytes()).hexdigest())
        self.assertEqual(r['required_symbols'][-1], 'l400_image_resources_export_0')
        for key in ['provenance_verified', 'resources_resolved', 'image_loaded', 'callbacks_executed', 'runtime_activated']:
            self.assertFalse(r[key])
        self.assertEqual(image.stat().st_mode & 0o777, 0o600)
        self.assertEqual(image.stat().st_nlink, 1)
        self.assertFalse(any(k.startswith('user.l400') for k in os.listxattr(image)))

    def test_image_expected_pins_resources_and_state_reject_before_linker_or_output(self):
        image = self.image()
        for change in ['pin', 'display', 'sql', 'state']:
            c = copy.deepcopy(self.config)
            if change == 'pin': c['profile']['imports'][0]['artifact_sha256'] = '0' * 64
            elif change == 'display': c['requirements']['display']['object_id'] = 'other'
            elif change == 'sql': c['requirements']['sql'] = False
            else: c['state']['state_alignment'] = 8
            config = self.write_config('image-expected-' + change, c)
            destination = self.root / ('different-' + change)
            self.reject('build-image', '--input', self.output, '--config', config, '--output', destination, env={'PATH': ''})
            self.assertFalse(destination.exists())
            self.reject('inspect-image', '--input', image, '--config', config, env={'PATH': ''})

    def test_image_corruption_cross_formats_and_execution_options_are_rejected(self):
        image = self.image()
        config = self.sources / 'config.json'
        self.reject('inspect', '--input', image)
        self.reject('inspect-image', '--input', self.output, '--config', config)
        for data in [image.read_bytes()[:-1], image.read_bytes() + b'extra', bytes([0]) + image.read_bytes()[1:]]:
            damaged = self.root / 'damaged-image'
            damaged.write_bytes(data)
            self.reject('inspect-image', '--input', damaged, '--config', config)
        for extra in ['--load', '--run', '--install', '--activate', '--runtime', '--cobc', '--rustc']:
            self.reject('build-image', '--input', self.output, '--config', config, '--output', self.root / 'never-image', extra)
        self.assertFalse((self.root / 'never-image').exists())

    def test_image_existing_outputs_links_and_sources_remain_intact(self):
        image = self.image()
        original = image.read_bytes()
        config = self.sources / 'config.json'
        self.reject('build-image', '--input', self.output, '--config', config, '--output', image)
        link = self.root / 'image-link'
        link.symlink_to(image)
        self.reject('build-image', '--input', self.output, '--config', config, '--output', link)
        self.assertTrue(link.is_symlink())
        package_link = self.root / 'package-link'
        package_link.symlink_to(self.output)
        destination = self.root / 'linked-image'
        self.reject('build-image', '--input', package_link, '--config', config, '--output', destination)
        self.assertFalse(destination.exists())
        self.assertEqual(image.read_bytes(), original)
        self.assertFalse(list(self.root.glob('.srv400c-resources-*')))

    def test_image_external_dependency_or_initializer_fails_without_partial_output(self):
        config = self.sources / 'config.json'
        for label, prefix in [('external', 'extern void own_missing(void);void own_external(void){own_missing();}'), ('initializer', 'static void __attribute__((constructor)) own_init(void){}')]:
            source = self.root / (label + '-image.c')
            source.write_text(prefix + '\n' + (self.sources / 'own.c').read_text())
            package = self.root / (label + '-image.pkg')
            result = self.invoke('compile', '--input', source, '--config', config, '--output', package)
            self.assertEqual(result.returncode, 0, result.stderr)
            destination = self.root / (label + '-image.bundle')
            self.reject('build-image', '--input', package, '--config', config, '--output', destination)
            self.assertFalse(destination.exists())
        self.assertFalse(list(self.root.glob('.srv400c-resources-*')))

    def test_real_compile_and_inspect_preserve_all_contracts_as_unactivated_data(self):
        r = self.report
        self.assertEqual((r['language'], r['kind'], r['native_abi']), ('c', 'resource-package', 3))
        self.assertEqual(r['config'], self.config)
        self.assertEqual(r['artifact_sha256'], hashlib.sha256(self.output.read_bytes()).hexdigest())
        self.assertEqual(r['source_sha256'], hashlib.sha256((self.sources / 'own.c').read_bytes()).hexdigest())
        self.assertEqual(r['required_symbols'], ['l400_service_state_init_v1', 'l400_service_state_dispose_v1', 'resource_root'])
        for key in ['provenance_verified', 'resources_resolved', 'module_executed', 'runtime_activated']:
            self.assertFalse(r[key])
        checked = self.invoke('inspect', '--input', self.output, '--config', self.sources / 'config.json')
        self.assertEqual(checked.returncode, 0, checked.stderr)
        self.assertEqual(json.loads(checked.stdout), r)
        self.assertEqual(self.output.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.output.stat().st_nlink, 1)
        self.assertFalse(any(key.startswith('user.l400') for key in os.listxattr(self.output)))

    def test_check_config_is_compiler_free_and_does_not_resolve_resources(self):
        result = self.invoke('check-config', '--config', self.sources / 'config.json', env={'PATH': ''})
        self.assertEqual(result.returncode, 0, result.stderr)
        r = json.loads(result.stdout)
        self.assertTrue(r['valid'])
        self.assertFalse(r['compiler_executed'])
        self.assertFalse(r['resources_resolved'])
        self.assertFalse(r['runtime_activated'])

    def test_incompatible_configuration_rejected_before_compiler_or_publication(self):
        for mutation in ['version', 'language', 'descriptor', 'profile', 'resources', 'display', 'pin', 'state', 'unknown']:
            c = copy.deepcopy(self.config)
            if mutation == 'version': c['config_version'] = 99
            elif mutation == 'language': c['language'] = 'cobol'
            elif mutation == 'descriptor': c['descriptor']['descriptor_version'] = 2
            elif mutation == 'profile': c['profile']['context'] = 'borrowed-imports-v1'
            elif mutation == 'resources': c['requirements'] = dict(sql=False, display=None)
            elif mutation == 'display': c['requirements']['display']['manifest_sha256'] = 'invalid'
            elif mutation == 'pin': del c['profile']['imports'][0]['artifact_sha256']
            elif mutation == 'state': c['state']['state_bytes'] = 0
            else: c['activate'] = True
            path = self.write_config(mutation, c)
            self.reject('check-config', '--config', path)
            destination = self.root / f'{mutation}.pkg'
            self.reject('compile', '--input', self.sources / 'own.c', '--config', path, '--output', destination, env={'PATH': ''})
            self.assertFalse(destination.exists())

    def test_expected_config_comparison_rejects_valid_but_different_pins_or_resources(self):
        for mutation in ['pin', 'display', 'sql', 'state', 'version']:
            c = copy.deepcopy(self.config)
            if mutation == 'pin': c['profile']['imports'][0]['artifact_sha256'] = '0' * 64
            elif mutation == 'display': c['requirements']['display']['object_id'] = 'other-display'
            elif mutation == 'sql': c['requirements']['sql'] = False
            elif mutation == 'state': c['state']['state_bytes'] = 8
            else: c['descriptor']['exports'][0]['semantic_version'] += 1
            path = self.write_config('expected-' + mutation, c)
            self.assertEqual(self.invoke('check-config', '--config', path).returncode, 0)
            self.reject('inspect', '--input', self.output, '--config', path)

    def test_missing_callbacks_exports_and_wrong_c_signatures_never_publish_partial(self):
        original = (self.sources / 'own.c').read_text()
        for label, source in [('missing', original.replace('uint32_t resource_root(', 'uint32_t other_root(')), ('callback', original.replace('uint32_t l400_service_state_init_v1(', 'uint32_t other_init(')), ('signature', original.replace('const l400_service_resources_host_v1 *h', 'const void *h')), ('syntax', 'not C;')]:
            path = self.root / f'{label}.c'
            path.write_text(source)
            destination = self.root / f'{label}-compile.pkg'
            self.reject('compile', '--input', path, '--config', self.sources / 'config.json', '--output', destination)
            self.assertFalse(destination.exists())
        self.assertFalse(list(self.root.glob('.srv400c-resources-*')))

    def test_existing_outputs_and_links_are_preserved(self):
        original = self.output.read_bytes()
        self.reject('compile', '--input', self.sources / 'own.c', '--config', self.sources / 'config.json', '--output', self.output)
        self.assertEqual(self.output.read_bytes(), original)
        link = self.root / 'existing-link'
        link.symlink_to(self.output)
        self.reject('compile', '--input', self.sources / 'own.c', '--config', self.sources / 'config.json', '--output', link)
        self.assertTrue(link.is_symlink())
        self.assertEqual(self.output.read_bytes(), original)
        source_link = self.root / 'source-link'
        source_link.symlink_to(self.sources / 'own.c')
        self.reject('compile', '--input', source_link, '--config', self.sources / 'config.json', '--output', self.root / 'linked.pkg')
        self.assertFalse((self.root / 'linked.pkg').exists())

    def test_corruption_and_runtime_or_other_language_options_are_rejected(self):
        bad = bytearray(self.output.read_bytes())
        bad[-1] ^= 1
        damaged = self.root / 'corrupted.pkg'
        damaged.write_bytes(bad)
        self.reject('inspect', '--input', damaged)
        for extra in ['--activate', '--install', '--load', '--run', '--emit', '--cobc', '--rustc']:
            self.reject('compile', '--input', self.sources / 'own.c', '--config', self.sources / 'config.json', '--output', self.root / 'unpublished.pkg', extra)
        self.assertFalse((self.root / 'unpublished.pkg').exists())

    def test_abi2_package_path_remains_separate_and_buildable(self):
        config = copy.deepcopy(self.config)
        descriptor = config['descriptor']
        descriptor['descriptor_version'] = 2
        descriptor['abi'] = 'l400-service-borrowed-imports-v1'
        descriptor['exports'][0]['context'] = 'borrowed-imports-v1'
        old = dict(config_version=1, construction=dict(language='c', plan=dict(descriptor=descriptor, profile=dict(profile_version=1, context='borrowed-imports-v1', imports=[]), state=config['state'])))
        old_config = self.write_config('abi2', old)
        original = (self.sources / 'own.c').read_text()
        source = self.root / 'abi2.c'
        source.write_text('#include <stddef.h>\n' + original[:original.index('uint32_t resource_root(')] + 'uint32_t resource_root(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h){(void)s;(void)c;(void)h;return 0;}\n')
        repo = Path(__file__).resolve().parents[2]
        output = self.root / 'abi2.pkg'
        result = subprocess.run([str(self.binary), 'borrowed', 'compile', '--input', str(source), '--config', str(old_config), '--output', str(output), '-I', str(repo / 'libl400/include')], capture_output=True, text=True, timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)['descriptor']['descriptor_version'], 2)
        self.reject('inspect', '--input', output)
        old['construction']['plan']['profile'] = dict(profile_version=2, context='borrowed-resources-v1', imports=[])
        wrong = self.write_config('abi2-wrong-profile', old)
        result = subprocess.run([str(self.binary), 'borrowed', 'check-config', '--config', str(wrong)], capture_output=True, text=True, timeout=60)
        self.assertNotEqual(result.returncode, 0)


if __name__ == '__main__':
    unittest.main(verbosity=2)
