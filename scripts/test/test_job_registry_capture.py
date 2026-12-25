#!/usr/bin/env python3
"""Whole read-only source capture to the existing artifact package on own fixtures."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--evidence', type=Path, required=True)
a = p.parse_args()
a.evidence.mkdir(parents=True, exist_ok=False)
binary = a.binary.resolve()
source = json.loads((Path(__file__).resolve().parents[2] /
                    'libl400/tests/fixtures/job-registry-catalog-cohort.json').read_text())
cases = []


def run(label, args, data=None, ok=True):
    payload = b'' if data is None else json.dumps(data).encode()
    r = subprocess.run([str(binary), *map(str, args)], input=payload,
                       capture_output=True, timeout=30)
    cases.append(dict(label=label, rc=r.returncode,
                      input_sha256=hashlib.sha256(payload).hexdigest(),
                      output_sha256=hashlib.sha256(r.stdout).hexdigest(),
                      stderr=r.stderr.decode()))
    assert (r.returncode == 0) if ok else (r.returncode == 2 and not r.stdout), cases[-1]
    return json.loads(r.stdout) if ok else None


def write(path, data):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'wb') as f:
        f.write(data)


def attrs(path, kind, object_id):
    for key, value in {'user.l400.objtype': kind, 'user.l400.id': object_id,
                       'user.l400.auth': '*PUBLIC:*USE'}.items():
        os.setxattr(path, key, value.encode())  # own synthetic catalog only


def files(root):
    return {str(f.relative_to(root)): hashlib.sha256(f.read_bytes()).hexdigest()
            for f in root.rglob('*') if f.is_file()}


with tempfile.TemporaryDirectory(prefix='complete-cohort-cli-') as tmp:
    tmp = Path(tmp)
    root = tmp / 'source with space'
    for path in [root, root/'APP', root/'QSYS', root/'.scheduler', root/'.scheduler/logs']:
        path.mkdir(mode=0o755 if path == root else 0o700)
    # Own synthetic root under a private0700 TempDir parent; no host/source
    # configuration or inherited umask is changed by the collector itself.
    os.chmod(root, 0o755)
    assert root.stat().st_mode & 0o777 == 0o755
    for lib in ['APP', 'QSYS']:
        attrs(root/lib, '*LIB', 'lib-'+lib)
    for d in json.loads(source['catalog']):
        path = root/d['reference']['spec']
        write(path, d['payload'].encode())
        attrs(path, d['kind'], d['reference']['id'])
    for name, kind, object_id in [('SBS', '*SBSD', 'sid'), ('WORK', '*JOBQ', 'qid')]:
        path = root/'QSYS'/name
        write(path, b'own synthetic object')
        attrs(path, kind, object_id)
    meta = (root/'.scheduler').stat()
    source['directory'] = dict(domain=str(root/'.scheduler'), device=meta.st_dev, inode=meta.st_ino)
    sessions = json.loads(source['sessions'])
    sessions.update(device=meta.st_dev, inode=meta.st_ino)
    source['sessions'] = json.dumps(sessions)
    pools = json.loads(source['pools'])
    pools['domain'] = str(root/'.scheduler')
    source['pools'] = json.dumps(pools)
    logs = root/'.scheduler/logs'
    header = dict(version=1, number=3, session='0123456789abcdef0123456789abcdef', events=[])
    write(logs/'3.events.json', json.dumps(header).encode())
    write(logs/'3.log', b'own final observation\n')
    native = b'raw\x00\xffnative output\n'
    write(logs/'3.0123456789abcdef0123456789abcdef.native-output', native)
    before = files(root)
    package = tmp/'package'
    legacy = run('old-package-no-source-extension', ['--package-new', package], source)
    assert 'source' not in legacy
    old_generation = files(package/legacy['selection']['generation'])
    choice = legacy['selection']
    first = run('whole-source-replacement-on-same-selector',
                ['--package-replace-capture', package, choice['revision'], choice['generation'], root], source)
    assert first['candidate']['candidate_version'] == 2
    assert files(root) == before  # no source writer or metadata setter in capture
    assert files(package/choice['generation']) == old_generation
    choice = first['selection']
    generation = package/choice['generation']
    manifest = json.loads((generation/'manifest.json').read_text())
    assert manifest['version'] == 3
    entry = first['source']['entries']['external/3.0123456789abcdef0123456789abcdef.native-output']
    assert entry['uid'] == os.geteuid() and entry['mode'] & 0o777 == 0o600
    assert (generation/'source-blobs'/entry['sha256']).read_bytes() == native
    assert run('inspect-standalone-archive', ['--package-inspect', package]) == first
    stable = files(package)
    run('no-silent-source-scope-downgrade', ['--package-replace', package, choice['revision'], choice['generation']], source, False)
    assert files(package) == stable
    inside = root/'must-not-create'
    run('destination-cannot-modify-source', ['--package-capture', inside, root], source, False)
    assert not inside.exists() and files(root) == before
    fresh = tmp/'fresh'
    created = run('new-complete-package', ['--package-capture', fresh, root], source)
    assert created['source'] == first['source']
    os.setxattr(root/'APP/DESC', 'user.l400.auth', b'*PUBLIC:*EXCLUDE')
    denied = tmp/'denied-must-not-exist'
    run('actual-current-identity-use-denied', ['--package-capture', denied, root], source, False)
    assert not denied.exists()
    os.setxattr(root/'APP/DESC', 'user.l400.auth', b'*PUBLIC:*USE')
    write(logs/'.job-history-page-123.tmp', b'own unknown transient entry')
    run('unknown-external-entry-kept-and-rejected', ['--package-capture', denied, root], source, False)
    assert not denied.exists() and (logs/'.job-history-page-123.tmp').read_bytes() == b'own unknown transient entry'
    assert run('frozen-package-does-not-re-read-changed-source', ['--package-inspect', package]) == first
    # No retry/recovery on a corrupted package; a single read must fail closed.
    blob = next((fresh/created['selection']['generation']/'source-blobs').iterdir())
    with blob.open('ab') as f:
        f.write(b' ')
    run('corrupt-frozen-source-blob', ['--package-inspect', fresh], ok=False)
    for name in ['.catalog-stage', '.catalog-pending', '.catalog-audit', '.jobs']:
        assert not (root/name).exists()
    (a.evidence/'complete-selection.json').write_text(json.dumps(first, indent=2)+'\n')

(a.evidence/'cli-verified.json').write_text(json.dumps(dict(
    PASS=len(cases), cases=cases, binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
    scope='Own source catalog/private files and candidate artifact packages only; no Session, operational writer, installed runtime or recovery'), indent=2)+'\n')
print(json.dumps(dict(PASS=len(cases))))
