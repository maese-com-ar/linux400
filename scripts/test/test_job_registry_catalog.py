#!/usr/bin/env python3
"""Actual cohort CLI with exact own definition data, no installed catalog/runtime."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--evidence', type=Path, required=True)
a = p.parse_args()
a.evidence.mkdir(parents=True, exist_ok=False)
fixtures = Path(__file__).resolve().parents[2] / 'libl400/tests/fixtures'
source = json.loads((fixtures / 'job-registry-catalog-cohort.json').read_text())
old = json.loads((fixtures / 'job-registry-cohort.json').read_text())
binary = a.binary.resolve()
cases = []


def run(label, args, data=None, ok=True):
    payload = b'' if data is None else json.dumps(data).encode()
    r = subprocess.run([str(binary), *map(str, args)], input=payload,
                       capture_output=True, timeout=15)
    cases.append(dict(label=label, rc=r.returncode,
                      input_sha256=hashlib.sha256(payload).hexdigest(),
                      output_sha256=hashlib.sha256(r.stdout).hexdigest(),
                      stderr=r.stderr.decode()))
    assert (r.returncode == 0) if ok else (r.returncode == 2 and not r.stdout), cases[-1]
    return json.loads(r.stdout) if ok else None


def files(root):
    return {str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in root.rglob('*') if p.is_file()}


with tempfile.TemporaryDirectory(prefix='cohort-catalog-') as tmp:
    root = Path(tmp) / 'own package'
    first = run('existing-three-document-package', ['--package-new', root], old)
    initial = files(root / first['selection']['generation'])
    choice = first['selection']
    full = run('same-selector-upgrade-with-catalog',
               ['--package-replace', root, choice['revision'], choice['generation']], source)
    candidate = full['candidate']
    assert candidate['candidate_version'] == 2
    definitions = json.loads(candidate['catalog'])
    assert sorted(definitions, key=lambda d: d['reference']['spec']) == definitions
    for definition in json.loads(source['catalog']):
        assert definition in definitions  # raw payload strings and every pin preserved
        assert hashlib.sha256(definition['payload'].encode()).hexdigest() == definition['reference']['digest']
    assert candidate['output_sha256']['catalog'] == hashlib.sha256(candidate['catalog'].encode()).hexdigest()
    assert candidate['input_sha256']['catalog'] == hashlib.sha256(source['catalog'].encode()).hexdigest()
    assert len(files(root / full['selection']['generation'])) == 5
    assert files(root / choice['generation']) == initial
    assert run('inspect-complete-selected-catalog', ['--package-inspect', root]) == full
    snapshot = json.loads(candidate['scheduler'])
    assert snapshot['jobs']['3']['policy']['class']['spec'] == 'APP/RTGCLS'
    assert snapshot['cursors']['2']['template']['admission']['policy']['class']['spec'] == 'APP/RTGCLS'
    before = files(root)
    bad = dict(source, catalog='[]')
    new = Path(tmp) / 'invalid-must-not-exist'
    run('missing-definitions-before-root-create', ['--package-new', new], bad, False)
    assert not new.exists()
    choice = full['selection']
    run('invalid-replacement-preserves-selected-set',
        ['--package-replace', root, choice['revision'], choice['generation']], bad, False)
    assert files(root) == before
    run('catalog-scope-cannot-be-silently-dropped',
        ['--package-replace', root, choice['revision'], choice['generation']], old, False)
    assert files(root) == before
    # Explicit rejection of history sidecars. Not an opaque archive/copier that
    # could be used to substitute for the excluded history/recovery operation.
    run('history-not-an-accepted-input-field', ['--package-new', new],
        dict(source, history='own synthetic unsupported value'), False)
    assert not new.exists() and files(root) == before
    run('legacy-cold-conversion-with-new-parser', ['--cold-candidate'], old)
    converted = run('cold-catalog-conversion', ['--cold-candidate'], source)
    assert converted == candidate
    # Data failure only: no crashes, signals, reopening after failure or repair.
    with (root / choice['generation'] / 'catalog.json').open('ab') as f:
        f.write(b' ')
    run('modified-selected-catalog-rejected', ['--package-inspect', root], ok=False)
    (a.evidence / 'selected-catalog.json').write_text(json.dumps(full, indent=2) + '\n')

(a.evidence / 'cli-verified.json').write_text(json.dumps(dict(
    PASS=len(cases), cases=cases, binary=str(binary),
    binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
    scope='Existing artifact package and selector, real CLI/definition validators, synthetic data only; no history/runtime'), indent=2) + '\n')
print(json.dumps(dict(PASS=len(cases))))
