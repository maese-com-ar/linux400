"""Prepare a versioned archive offline. Commit its digest only after the origin check succeeds."""
import argparse
from contextlib import redirect_stdout
import fcntl
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[1] / 'web'))

from channels import parse_tag, retention
import versions
from library import require
from oracle.publish import COMBINED_LIMIT, LIMIT, validate_retention, validate_versions


def read(path, limit):
    require(not path.is_symlink() and path.is_file(), f'Missing regular file: {path.name}')
    with path.open('rb') as stream:
        data = stream.read(limit + 1)
    require(0 < len(data) <= limit, f'Invalid size: {path.name}')
    return data


def replace(path, data):
    with tempfile.TemporaryDirectory(dir=path.parent) as scratch:
        temp = Path(scratch) / 'new'
        temp.write_bytes(data)
        temp.replace(path)


def load_state(path, sites):
    if not os.path.lexists(path):
        require(not any(sites.iterdir()), 'Release state missing. Restore it before preparing another release.')
        return dict(committed=None, pending=None)
    state = json.loads(read(path, 2 * 1024**2))
    require(isinstance(state, dict) and set(state) == {'committed', 'pending'}
            and any(record is not None for record in state.values()), 'Invalid release state')
    known = {}
    for key in ('committed', 'pending'):
        record = state[key]
        if record is None:
            continue
        require(isinstance(record, dict) and set(record) == {'tag', 'sha256', 'manifest'}
                and re.fullmatch('[0-9a-f]{64}', record['sha256']), 'Invalid release record')
        catalog = validate_versions(record['manifest'])
        require(record['tag'] in catalog, 'Release missing from catalog')
        validate_retention(catalog, known)
        known.update(catalog)
    for tag, digest in known.items():
        data = read(sites / f'{tag}.tar', LIMIT)
        require(sha256(data).hexdigest() == digest, 'Stored edition changed: ' + tag)
    require(all(path.stem in known for path in sites.glob('*-ga.tar')), 'Untracked GA edition')
    return state


def prepare(args, state, sites, tag):
    require(not args.output.is_symlink(), 'Invalid output')
    output = args.output.resolve()
    require(output != args.single.resolve() and output != sites.parent / 'state.json'
            and not output.is_relative_to(sites), 'Output conflicts with release inputs')
    single = read(args.single, LIMIT)
    require(sha256(single).hexdigest() == args.sha256, 'Single-site SHA-256 mismatch')
    committed, pending = state['committed'], state['pending']
    previous = committed['manifest'] if committed else None
    retained = validate_versions(previous) if previous else {}
    repeat = pending or (committed if committed and committed['tag'] == tag else None)
    if repeat:
        require(repeat['tag'] == tag and validate_versions(repeat['manifest'])[tag] == args.sha256,
                'Different release pending or previously published')
    if tag not in retained:
        stale = retention(parse_tag(tag), [parse_tag(old) for old in retained])
        for old in stale:
            del retained[old.canonical]
    else:
        require(repeat and retained[tag] == args.sha256, 'Already published edition')
    editions = [(old, digest, sites / f'{old}.tar') for old, digest in retained.items() if old != tag]
    with tempfile.TemporaryDirectory(dir=output.parent) as scratch:
        source = Path(scratch) / 'single.tar'
        source.write_bytes(single)
        # Leave stdout for the exact digest consumed by the operator.
        with redirect_stdout(sys.stderr):
            files = versions.combine([*editions, (tag, args.sha256, source)], previous)
        manifest = json.loads(files['versions.json'])
        require(validate_versions(manifest) == {**retained, tag: args.sha256}, 'Unexpected combined editions')
        archive = Path(scratch) / 'combined.tar'
        versions.build.bundle(files, archive)
        digest = sha256(read(archive, COMBINED_LIMIT)).hexdigest()
        record = dict(tag=tag, sha256=digest, manifest=manifest)
        require(not repeat or repeat == record, 'Rebuilt archive differs from the recorded release')
        if output.exists():
            accepted = {digest, committed['sha256']} if committed else {digest}
            require(sha256(read(output, COMBINED_LIMIT)).hexdigest() in accepted, 'Unrecognized output file')
        if not repeat:
            replace(sites / f'{tag}.tar', single)
            state['pending'] = record
            save(sites.parent, state)
        archive.replace(output)
    return digest


def save(store, state):
    replace(store / 'state.json', (json.dumps(state, sort_keys=True, indent=2) + '\n').encode())


def run(args):
    tag = parse_tag(args.tag or args.commit).canonical
    require(re.fullmatch('[0-9a-f]{64}', args.sha256), 'Invalid SHA-256')
    args.store.mkdir(mode=0o700, parents=True, exist_ok=True)
    directory = os.open(args.store, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
        store = args.store.resolve()
        sites = store / 'sites'
        require(not sites.is_symlink(), 'Invalid archive directory')
        sites.mkdir(mode=0o700, exist_ok=True)
        state = load_state(store / 'state.json', sites)
        if args.tag:
            return prepare(args, state, sites, tag)
        record = state['pending'] or state['committed']
        require(record and record['tag'] == tag and record['sha256'] == args.sha256,
                'Deployment does not match prepared archive')
        if state['pending']:
            save(store, dict(committed=record, pending=None))
        return record['sha256']
    finally:
        os.close(directory)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--store', required=True, type=Path, help='Dedicated private release store')
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--tag', help='Prepare this tag for publication')
    mode.add_argument('--commit', help='Confirm publication of this prepared tag')
    parser.add_argument('--single', type=Path, help='Reviewed single-edition tar')
    parser.add_argument('--output', type=Path, help='Destination of the combined tar')
    parser.add_argument('--sha256', required=True, help='Single-site digest for --tag, combined digest for --commit')
    args = parser.parse_args()
    if args.tag is not None and not (args.single and args.output):
        parser.error('--tag requires --single and --output')
    if args.commit is not None and (args.single or args.output):
        parser.error('--commit accepts only --store and --sha256')
    try:
        print(run(args))
    except (ValueError, OSError, KeyError, TypeError, tarfile.TarError) as error:
        parser.error(str(error))


if __name__ == '__main__':
    main()
