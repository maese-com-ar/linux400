#!/usr/bin/env python3
"""Actual offline Cargo behavior; all dependencies are tiny local fixtures."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'dev'))
from runtime_cargo_selection import command, outputs

class SelectionTests(unittest.TestCase):
    def test_metadata_or_fresh_bit_cannot_replace_missing_rlib(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            meta=root/'library.rmeta'
            meta.write_bytes(b'metadata only')
            message={'reason':'compiler-artifact','fresh':True,'filenames':[str(meta),str(root/'library.rlib')]}
            with self.assertRaises(FileNotFoundError):
                outputs([message],root)

    def test_output_inventory_keeps_build_dirs_deduplicates_and_rejects_escape(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            file=root/'library.rlib'
            file.write_bytes(b'fixture bytes, never executed')
            build=root/'generated'
            build.mkdir()
            messages=[{'reason':'compiler-artifact','filenames':[str(file),str(file)]},
                {'reason':'build-script-executed','out_dir':str(build)}]
            self.assertEqual(outputs(messages,root),{'files':[str(file)],'build_output_dirs':[str(build)]})
            escaped=[{'reason':'compiler-artifact','filenames':[str(root.parent/'outside')]}]
            with self.assertRaises(ValueError):
                outputs(escaped,root)

    def test_filtered_runtime_keeps_unified_dependency_without_building_keeper_bin(self):
        with tempfile.TemporaryDirectory(prefix='l400-cargo-selection-') as tmp:
            root = Path(tmp)
            (root/'Cargo.toml').write_text('[workspace]\nmembers=["shared","keeper","runtime"]\nresolver="2"\n[profile.dev]\ndebug=0\nstrip="debuginfo"\nincremental=false\n')
            for name in ['shared','keeper','runtime']:
                (root/name/'src').mkdir(parents=True)
                (root/name/'Cargo.toml').write_text(f'[package]\nname="{name}"\nversion="0.1.0"\nedition="2024"\n')
            with (root/'shared/Cargo.toml').open('a') as f:
                f.write('[features]\nextra=[]\n')
            (root/'shared/src/lib.rs').write_text('pub fn value()->bool{cfg!(feature="extra")}\n')
            with (root/'keeper/Cargo.toml').open('a') as f:
                f.write('[dependencies]\nshared={path="../shared"}\n[features]\nqualified=["shared/extra"]\n')
            # This target must never compile. Feature unification is needed,
            # but selecting every binary would be a regression in this workflow.
            (root/'keeper/src/main.rs').write_text('compile_error!("keeper binary must stay filtered");\n')
            with (root/'runtime/Cargo.toml').open('a') as f:
                f.write('[dependencies]\nshared={path="../shared"}\n')
            (root/'runtime/src/main.rs').write_text('fn main(){println!("{}",shared::value());}\n')
            env=os.environ.copy()
            env.pop('ORACLE_SSH_PRIVATE_KEY',None)
            env['CARGO_TARGET_DIR']=str(root/'target')
            subprocess.run(['cargo','generate-lockfile','--manifest-path',str(root/'Cargo.toml'),'--offline'],env=env,check=True,capture_output=True)
            cmd=command(root/'Cargo.toml','runtime','runtime','keeper','qualified')
            run=subprocess.run(cmd,env=env,text=True,capture_output=True,timeout=30)
            self.assertEqual(run.returncode,0,run.stderr)
            binary=root/'target/debug/runtime'
            value=subprocess.check_output([str(binary)],env=env,text=True).strip()
            self.assertEqual(value,'true','single-package selection loses the qualified shared dependency features')
            artifacts=[json.loads(line) for line in run.stdout.splitlines() if line.startswith('{')]
            built_bins=[m['target']['name'] for m in artifacts if m.get('reason')=='compiler-artifact' and 'bin' in m['target']['kind']]
            self.assertEqual(built_bins,['runtime'])
            self.assertFalse((root/'target/debug/keeper').exists())

if __name__=='__main__':
    unittest.main()
