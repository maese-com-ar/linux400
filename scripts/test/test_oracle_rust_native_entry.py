#!/usr/bin/env python3
"""Sandbox entry preflight/control tests; mock ARM compiler never qualifies Oracle."""
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT=Path(__file__).resolve().parents[2]
ENTRY=ROOT/'scripts/ci/oracle_rust_native_contracts.sh'

class EntryTest(unittest.TestCase):
    def run_entry(self, case='ok'):
        with tempfile.TemporaryDirectory(prefix='l400-entry-contract-') as temporary:
            base=Path(temporary); source=base/'source'; source.mkdir(); scratch=base/'scratch';scratch.mkdir();bin_dir=base/'bin';bin_dir.mkdir()
            subprocess.run(['git','init','-q',str(source)],check=True)
            (source/'fixture').write_text('trusted synthetic source\n')
            subprocess.run(['git','-C',str(source),'add','fixture'],check=True)
            subprocess.run(['git','-C',str(source),'-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','fixture'],check=True)
            sha=subprocess.check_output(['git','-C',str(source),'rev-parse','HEAD'],text=True).strip()
            for name,text in [('uname','printf aarch64'),('id','printf 1000')]:
                p=bin_dir/name;p.write_text('#!/bin/sh\n'+text+'\n');p.chmod(0o700)
            compiler=bin_dir/'rustc-fixture'
            compiler.write_text('''#!/bin/sh
if [ "$1" = -vV ]; then printf 'release: %s\nhost: %s\n' "$MOCK_RELEASE" "${MOCK_HOST:-aarch64-unknown-linux-gnu}"; exit; fi
[ "${MOCK_COMPILE_FAIL:-0}" = 0 ] || exit 17
while [ "$1" != -o ]; do shift; done
shift
printf '#!/bin/sh\nif [ "$1" = --list ]; then printf "policy::tests::exact_types_and_formats: test\\npolicy::tests::identity_numbers_never_saturate: test\\npolicy::tests::owner_user_group_public_precedence: test\\npolicy::tests::malformed_or_failed_group_lookup_denies: test\\n"; exit; fi\nexit %s\n' "${MOCK_TEST_EXIT:-0}" > "$1"
chmod 700 "$1"
''');compiler.chmod(0o700)
            env={'PATH':str(bin_dir)+':/usr/bin:/bin','ORACLE_CI_SANDBOX_CONTRACT':'linux400-rust-common-v1','RUSTC_BIN':str(compiler)}
            env['MOCK_RELEASE']=(ENTRY.parent/'rust.version').read_text().strip()
            if case=='sha':sha='0'*40
            if case=='contract':env['ORACLE_CI_SANDBOX_CONTRACT']='invalid'
            if case=='old-rust':env['MOCK_RELEASE']='1.99.0'
            if case=='preview':env['MOCK_RELEASE']+='-nightly'
            if case=='x86':env['MOCK_HOST']='x86_64-unknown-linux-gnu'
            if case=='compile':env['MOCK_COMPILE_FAIL']='1'
            if case=='test':env['MOCK_TEST_EXIT']='7'
            if case=='dirty':(source/'fixture').write_text('dirty')
            return subprocess.run(['/bin/bash',str(ENTRY),str(source),sha,str(scratch)],env=env,text=True,capture_output=True,timeout=5)

    def test_success_reaches_test_execution_for_simulated_arm_contract(self):
        result=self.run_entry();self.assertEqual(result.returncode,0,result.stderr)
        self.assertIn('qualification=shared-policy-unit-tests-only',result.stdout)

    def test_invalid_source_platform_or_failed_compile_test_cannot_succeed(self):
        for case in ['sha','contract','x86','dirty','compile','test','old-rust','preview']:
            with self.subTest(case=case):
                result=self.run_entry(case);self.assertNotEqual(result.returncode,0)
                self.assertNotIn('qualification=shared-policy-unit-tests-only',result.stdout)

if __name__=='__main__': unittest.main()
