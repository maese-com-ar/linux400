#!/usr/bin/env python3
"""Admission boundaries for the unactivated Oracle CI proposal."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
import sys
sys.path.insert(0, str(ROOT))
from scripts.ci.oracle_ci_selector import (select, native_platform_qualified,
    REVISION, PROFILE, WORKFLOW, MANUAL_WORKFLOW, CONFIRMATION, JOB, REFS, PRODUCT_GATES)



class OracleAutomaticContract(unittest.TestCase):
    def request_and_review(self):
        request = dict(event='push', repository='andrescastiglia/linux400',
            owner='andrescastiglia', actor='andrescastiglia',
            triggering_actor='andrescastiglia', deleted=False,
            workflow_path=WORKFLOW, job=JOB, revision=REVISION,
            ref=REFS[0], source_sha='a'*40, run_id='123', run_attempt='1',
            workflow_blob='b'*40, driver_blob='c'*40, selector_blob='d'*40,
            rust_version_blob='e'*40)
        reviewed = {key: request[key] for key in ('revision', 'workflow_path',
                    'workflow_blob', 'driver_blob', 'selector_blob', 'rust_version_blob')}
        reviewed['gates'] = {PROFILE: 'qualified'}
        return request, reviewed

    def test_all_exact_refs_select_native_with_product_gates_pending(self):
        request, reviewed = self.request_and_review()
        for ref in REFS:
            with self.subTest(ref=ref):
                request['ref'] = ref
                result = select(request, reviewed)
                self.assertTrue(result['eligible'])
                self.assertFalse(result['runner_assignment_allowed'])
                self.assertTrue(result['requires_global_lease'])
                self.assertEqual(result['product_gates'], {g:'pending' for g in PRODUCT_GATES})
                self.assertEqual(result['binding']['source_sha'], request['source_sha'])

    def test_untrusted_events_identities_refs_revisions_and_blobs_rejected(self):
        request, reviewed = self.request_and_review()
        bad = dict(event='pull_request_target', repository='fork/linux400',
            owner='fork', actor='fork', triggering_actor='fork', deleted=True,
            workflow_path='unreviewed.yml', job='test', revision='old',
            ref='refs/heads/other', source_sha='A'*40, run_id='0', run_attempt='0',
            workflow_blob='e'*40, driver_blob='e'*40, selector_blob='e'*40,
            rust_version_blob='f'*40)
        for key, value in bad.items():
            with self.subTest(key=key):
                result = select(dict(request, **{key:value}), reviewed)
                self.assertFalse(result['eligible'])
                self.assertFalse(result['runner_assignment_allowed'])
        self.assertFalse(select(dict(request, event='pull_request'), reviewed)['eligible'])
        self.assertFalse(select(dict(request, deleted=0), reviewed)['eligible'])
        for key in ('revision', 'workflow_blob', 'driver_blob', 'selector_blob', 'rust_version_blob'):
            self.assertFalse(select(request, dict(reviewed, **{key:'unreviewed'}))['eligible'])
            self.assertFalse(select(request, {k:v for k,v in reviewed.items() if k != key})['eligible'])
            self.assertFalse(select({k:v for k,v in request.items() if k != key}, reviewed)['eligible'])

    def test_only_native_qualification_required_but_cannot_qualify_product(self):
        request, reviewed = self.request_and_review()
        reviewed['gates'].update({g:'blocked' for g in PRODUCT_GATES})
        self.assertTrue(native_platform_qualified(reviewed))
        self.assertTrue(select(request, reviewed)['eligible'])
        reviewed['gates'][PROFILE] = 'pending'
        self.assertFalse(native_platform_qualified(reviewed))
        self.assertFalse(select(request, reviewed)['eligible'])
        self.assertFalse(native_platform_qualified(None))

    def test_native_driver_never_executes_missing_product_adapters(self):
        driver = (ROOT / 'scripts/ci/oracle_auto_ci.sh').read_text()
        for name in ['oracle_cross_x86.sh', 'oracle_rootfs_iso_x86.sh',
                     'oracle_boot_x86.sh', 'oracle_full_gate.sh']:
            self.assertNotIn(name, driver)
        self.assertIn('promotion_allowed=False', driver)
        self.assertIn('CARGO_NET_OFFLINE=true', driver)
        proposal = (ROOT / 'scripts/ci/proposals/oracle-auto-ci.yml').read_text()
        self.assertIn('name: Oracle ARM64 native checks (no product gates)', proposal)
        self.assertNotIn('name: Tests + smoke', proposal)

    def test_manual_qualification_requires_exact_wip_sha_and_confirmation(self):
        request, reviewed = self.request_and_review()
        request.update(event='workflow_dispatch', ref=REFS[-1],
            workflow_path=MANUAL_WORKFLOW, confirmation=CONFIRMATION,
            expected_sha=request['source_sha'])
        reviewed['workflow_path'] = MANUAL_WORKFLOW
        self.assertTrue(select(request, reviewed)['eligible'])
        for key, value in [('ref', REFS[0]), ('confirmation', 'not-ready'),
                           ('expected_sha', 'f'*40), ('workflow_path', WORKFLOW)]:
            with self.subTest(key=key):
                self.assertFalse(select(dict(request, **{key:value}), reviewed)['eligible'])

    def test_manual_workflow_has_no_push_and_preserves_small_job(self):
        workflow = (ROOT / MANUAL_WORKFLOW).read_text()
        self.assertNotIn('  push:', workflow)
        self.assertIn('  oracle-rust-native:', workflow)
        self.assertIn('  oracle-native:', workflow)
        self.assertIn('default: not-ready', workflow)
        self.assertIn("inputs.confirmation == 'linux400-arm64-native-reviewed'", workflow)
        self.assertIn('github.sha == inputs.expected_sha', workflow)
        self.assertNotRegex(workflow, r'(?m)^\s+[a-z-]+:\s*write\s*$')

    def test_missing_platform_manifest_blocks_before_cargo(self):
        with tempfile.TemporaryDirectory() as tmp:
            scratch = Path(tmp)
            rustc = scratch / 'rustc'
            rustc.write_text('#!/bin/sh\nprintf "release: $MOCK_RUST\\nhost: aarch64-unknown-linux-gnu\\n"\n')
            rustc.chmod(0o700)
            cargo = scratch / 'cargo'
            marker = scratch / 'cargo-ran'
            cargo.write_text(f'#!/bin/sh\nif [ "$1" = --version ]; then printf "cargo $MOCK_CARGO (fixture)\\n"; else touch "{marker}"; fi\n')
            cargo.chmod(0o700)
            sha = subprocess.check_output(['git', '-C', str(ROOT), 'rev-parse', 'HEAD'], text=True).strip()
            env = dict(os.environ, ORACLE_CI_SANDBOX_CONTRACT='linux400-auto-native-v1',
                       ORACLE_CI_ROOT_MANIFEST_REVISION='linux400-auto-native-v1',
                       ORACLE_CI_PLATFORM_MANIFEST=str(scratch / 'missing.json'),
                       RUSTC_BIN=str(rustc), CARGO_BIN=str(cargo))
            env.pop('PYTHONDONTWRITEBYTECODE', None)
            env['PYTHONPYCACHEPREFIX'] = str(scratch / 'bytecode')
            pin = (ROOT / "scripts/ci/rust.version").read_text().strip()
            command = ['bash', str(ROOT / 'scripts/ci/oracle_auto_ci.sh'), str(ROOT), sha, str(scratch)]
            for compiler, tool in (("1.99.0", pin), (pin + "-nightly", pin), (pin, "1.99.0"), (pin, pin + "-beta")):
                with self.subTest(rustc=compiler, cargo=tool):
                    result = subprocess.run(command, env=dict(env, MOCK_RUST=compiler, MOCK_CARGO=tool),
                                            text=True, capture_output=True, timeout=10)
                    self.assertEqual(result.returncode, 1, result.stderr)
                    self.assertFalse(marker.exists())
            result = subprocess.run(command, env=dict(env, MOCK_RUST=pin, MOCK_CARGO=pin),
                                    text=True, capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 78, result.stderr)
            self.assertIn('GATE BLOCKED', result.stderr)
            self.assertFalse((scratch / 'bytecode').exists())
            self.assertFalse(marker.exists())

    def test_smokes_reuse_one_grouped_build_and_exact_terminal_artifact(self):
        driver = (ROOT / 'scripts/ci/oracle_auto_ci.sh').read_text()
        self.assertEqual(driver.count('"$CARGO_BIN" build '), 1)
        self.assertIn('--workspace --exclude l400-ebpf --lib --bins --examples', driver)
        self.assertIn('export L400_TEST_PREBUILT=1 L400_TEST_BIN_DIR="$CARGO_TARGET_DIR/debug"', driver)
        self.assertIn('--binary "$L400_TEST_BIN_DIR/os400-tui"', driver)

    def test_forks_and_pull_requests_have_no_runner_job_in_first_phase(self):
        proposal = (ROOT / 'scripts/ci/proposals/oracle-auto-ci.yml').read_text()
        self.assertNotIn('pull_request:', proposal)
        self.assertNotIn('pull_request_target:', proposal)
        self.assertIn("github.event_name == 'push'", proposal)
        self.assertIn("github.repository == 'andrescastiglia/linux400'", proposal)
        self.assertIn("github.triggering_actor == 'andrescastiglia'", proposal)
        self.assertIn('persist-credentials: false', proposal)
        self.assertIn('contents: read', proposal)
        self.assertNotRegex(proposal, r'(?m)^\s+[a-z-]+:\s*write\s*$')
        for branch in ['develop', 'testing', 'main', 'wip/cloud-f05-writers-2026-10-08']:
            self.assertIn(f"github.ref == 'refs/heads/{branch}'", proposal)


if __name__ == '__main__':
    unittest.main()
