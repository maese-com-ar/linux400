#!/usr/bin/env python3
"""Negative compiler-profile checks against explicit own prepared fixtures."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class Profiles(unittest.TestCase):
    def setUp(self):
        self.directory = Path(os.environ['L400_SERVICE_LANGUAGE_FIXTURES'])
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.output = Path(self.temp.name) / 'new.srvpkg'
        self.manifest = json.loads((self.directory / 'manifest.json').read_text())

    def command(self, lang):
        cmd = self.manifest[lang]['command'].copy()
        cmd[cmd.index('--output') + 1] = str(self.output)
        return cmd

    def rejected(self, cmd):
        env = os.environ.copy()
        env['L400_TOOLCHAIN_ARTIFACT_ONLY'] = '1'
        r = subprocess.run(cmd, env=env, capture_output=True)
        self.assertNotEqual(r.returncode, 0, r.stdout.decode(errors='replace'))
        self.assertFalse(self.output.exists())
        self.assertTrue(r.stderr)

    def change_config(self, lang, edit):
        cfg = json.loads((self.directory / f'{lang}.json').read_text())
        edit(cfg)
        path = Path(self.temp.name) / 'bad.json'
        path.write_text(json.dumps(cfg))
        cmd = self.command(lang)
        cmd[cmd.index('--service-config') + 1] = str(path)
        return cmd

    def test_cobol_missing_module_never_publishes(self):
        path = Path(self.temp.name) / 'unrelated.cob'
        path.write_text('       >>SOURCE FORMAT FREE\nidentification division.\nprogram-id. UNRELATED.\nprocedure division.\ngoback.\nend program UNRELATED.\n')
        cmd = self.command('cobol')
        cmd[cmd.index('--input') + 1] = str(path)
        self.rejected(cmd)

    def test_cobol_ordered_modules_and_conflicting_modes(self):
        cmd = self.change_config('cobol', lambda c: c['bindings']['exports'].reverse())
        self.rejected(cmd)
        self.rejected(self.command('cobol') + ['--module'])
        self.rejected(self.command('cobol') + ['--source-format', 'fixed'])
        alias = Path(self.temp.name) / 'alias.cob'
        alias.symlink_to(self.directory / 'cobol.source')
        cmd = self.command('cobol')
        cmd[cmd.index('--input') + 1] = str(alias)
        self.rejected(cmd)

    def test_rpg_full_signature_and_pinned_frontend(self):
        def wrong(c):
            c['descriptor']['exports'][0]['parameters'][1]['mode'] = 'copy_out'
        self.rejected(self.change_config('rpg', wrong))
        cmd = self.command('rpg')
        cmd[cmd.index('--frontend-sha256') + 1] = '0' * 64
        self.rejected(cmd)

    def test_rpg_unknown_and_repeated_options(self):
        self.rejected(self.command('rpg') + ['--module', 'yes'])
        self.rejected(self.command('rpg') + ['--mode', 'capture'])

    def test_cobol_standalone_output_is_private_catalog_package(self):
        env = os.environ.copy()
        env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY', None)
        r = subprocess.run(self.command('cobol'), env=env, capture_output=True)
        self.assertEqual(r.returncode, 0, r.stderr.decode(errors='replace'))
        self.assertEqual(os.getxattr(self.output, 'user.l400.objtype'), b'*FILE')
        self.assertEqual(os.getxattr(self.output, 'user.l400.objattr'), b'SRVPKG')
        self.assertEqual(self.output.stat().st_mode & 0o777, 0o600)
        self.assertIn(b'*PUBLIC', os.getxattr(self.output, 'user.l400.auth.manifest'))
        self.assertIn(b'*EXCLUDE', os.getxattr(self.output, 'user.l400.auth.manifest'))

    def test_existing_outputs_are_preserved_for_both_languages(self):
        self.output.write_bytes(b'unique-fixture-sentinel')
        for lang in ['cobol', 'rpg']:
            env = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY='1')
            r = subprocess.run(self.command(lang), env=env, capture_output=True)
            self.assertNotEqual(r.returncode, 0)
            self.assertEqual(self.output.read_bytes(), b'unique-fixture-sentinel')


if __name__ == '__main__':
    unittest.main()
