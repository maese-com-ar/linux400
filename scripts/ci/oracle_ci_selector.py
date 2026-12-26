#!/usr/bin/env python3
"""Pure trusted-push selector; coordinator must run reviewed copy before setup.

Eligibility does not acquire a global lease or authorize runner assignment.
The caller must supply verified GitHub metadata and a root-reviewed manifest.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import sys

REVISION = 'linux400-auto-native-v1'
PROFILE = 'arm64-native-ci'
JOB = 'oracle-native'
WORKFLOW = '.github/workflows/oracle-auto-native.yml'
MANUAL_WORKFLOW = '.github/workflows/setup-branch-protection.yml'
CONFIRMATION = 'linux400-arm64-native-reviewed'
REFS = tuple('refs/heads/' + name for name in (
    'develop', 'testing', 'main', 'wip/cloud-f05-writers-2026-10-08'))
PRODUCT_GATES = ('native-runtime-postgresql', 'cross-x86_64-musl',
                 'rootfs-iso-x86_64', 'boot-x86_64', 'full-enforcement')


def trusted_platform_manifest(path, info, payload):
    """Accept an unmapped host owner only in the launcher's read-only sandbox."""
    if info.st_mode & 0o022:
        return False
    if info.st_uid == 0:
        return True
    if (info.st_uid != 65534 or path != '/platform.json'
            or not os.statvfs(path).f_flag & os.ST_RDONLY
            or hashlib.sha256(payload).hexdigest() != os.environ.get('ORACLE_CI_MANIFEST_SHA256')):
        return False
    # The nested user namespace maps the worker alone. The root-owned file
    # verified by the launcher consequently appears with the overflow UID.
    uid = os.geteuid()
    mappings = Path('/proc/self/uid_map').read_text().splitlines()
    if uid == 0 or len(mappings) != 1 or mappings[0].split() != [str(uid), '0', '1']:
        return False
    status = dict(line.split(':', 1) for line in Path('/proc/self/status').read_text().splitlines() if ':' in line)
    return (status.get('NoNewPrivs', '').strip() == '1'
            and re.fullmatch('0+', status.get('CapEff', '').strip()) is not None)


def native_platform_qualified(manifest):
    return (isinstance(manifest, dict) and manifest.get('revision') == REVISION
            and isinstance(manifest.get('gates'), dict)
            and manifest['gates'].get(PROFILE) == 'qualified')


def select(request, reviewed):
    """Return a candidate only; never interpret repository data as approval."""
    denied = dict(eligible=False, runner_assignment_allowed=False)
    if not isinstance(request, dict) or not isinstance(reviewed, dict):
        return dict(denied, reason='invalid input')
    event = request.get('event')
    if event not in ('push', 'workflow_dispatch'):
        return dict(denied, reason='untrusted event')
    workflow = MANUAL_WORKFLOW if event == 'workflow_dispatch' else WORKFLOW
    expected = dict(event=event, repository='andrescastiglia/linux400',
                    owner='andrescastiglia', actor='andrescastiglia',
                    triggering_actor='andrescastiglia', deleted=False,
                    workflow_path=workflow, job=JOB, revision=REVISION)
    for key, value in expected.items():
        if request.get(key) != value or (key == 'deleted' and request.get(key) is not False):
            return dict(denied, reason='untrusted ' + key)
    if event == 'workflow_dispatch' and (request.get('ref') != REFS[-1]
            or request.get('confirmation') != CONFIRMATION
            or request.get('expected_sha') != request.get('source_sha')):
        return dict(denied, reason='unapproved manual qualification')
    if request.get('ref') not in REFS:
        return dict(denied, reason='unapproved ref')
    if not re.fullmatch(r'[0-9a-f]{40}', str(request.get('source_sha', ''))):
        return dict(denied, reason='invalid source SHA')
    for key in ('run_id', 'run_attempt'):
        value = request.get(key)
        if not isinstance(value, str) or not re.fullmatch(r'[1-9][0-9]*', value):
            return dict(denied, reason='invalid ' + key)
    if reviewed.get('revision') != REVISION or reviewed.get('workflow_path') != workflow:
        return dict(denied, reason='unreviewed contract')
    for key in ('workflow_blob', 'driver_blob', 'selector_blob', 'rust_version_blob'):
        value = request.get(key)
        if not isinstance(value, str) or not re.fullmatch(r'[0-9a-f]{40}', value) or value != reviewed.get(key):
            return dict(denied, reason='unreviewed ' + key)
    if not native_platform_qualified(reviewed):
        return dict(denied, reason='native platform unqualified')
    binding = {key: request[key] for key in ('repository', 'event', 'ref', 'source_sha',
               'run_id', 'run_attempt', 'job', 'revision')}
    return dict(eligible=True, runner_assignment_allowed=False, profile=PROFILE,
                binding=binding, requires_global_lease=True,
                dedupe_key=[request['repository'], request['source_sha'], REVISION],
                product_gates={gate: 'pending' for gate in PRODUCT_GATES})


def main():
    payload = json.load(sys.stdin)
    result = select(payload.get('request'), payload.get('reviewed'))
    print(json.dumps(result, sort_keys=True))
    return 0 if result['eligible'] else 78


if __name__ == '__main__':
    sys.exit(main())
