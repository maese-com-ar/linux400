#!/usr/bin/env python3
"""Prepare an unsigned preview of the Waimanu Linux® distribution from a clean Linux/400 checkout."""
import argparse
import ctypes
import html
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'scripts/build/preview'
CHECKER = ROOT / 'scripts/build/verify_terminal_archive.py'
sys.path[:0] = [str(ROOT / 'scripts/build'), str(ROOT / 'scripts/test')]
import candidate_dependencies
import candidate_live
import candidate_review
import container_receipt
import container_security
import media_inventory
from media_inventory import digest, require
from release_version import versions, public_tag
from test_ci_iso_install import verify_receipt
import verify_terminal_archive
from workday_review import evidence_file, record_snapshot, validate_candidate
from workday_sheet import worksheet


def checkout(commit):
    def git(*args):
        return subprocess.check_output(['git', '--no-replace-objects', *args],
                                       cwd=ROOT, text=True, timeout=60).strip()
    require(git('rev-parse', 'HEAD') == commit and not git('status', '--porcelain'),
            'Use the unmodified source checkout for the requested commit')


def directory(path):
    require(path.is_dir() and not path.is_symlink(), f'Expected a build directory for {path.name}')
    return path


def medium(workspace, profile, base, candidate, *, rc=False, previous=None):
    stage = directory(workspace / profile)
    version = candidate['version']
    commit = candidate['source_commit']
    sha = candidate['media_sha256'][profile]
    iso = stage / f'linux400-{version}-{profile}-x86_64.iso'
    if rc:
        location = directory(directory(stage / 'rc-evidence') / version)
        record, original, _, summary = candidate_review.receipt(location, profile)
        require(original == iso and record['version'] == version and record['source_commit'] == commit
                and record['iso_sha256'] == sha and summary is not None and record['inventory'] is not None,
                f'{profile} RC does not match the supplied preview pins')
        info = record['inventory']
        install = directory(location / 'install-qemu')
        live = record['live']
    else:
        info, _ = record_snapshot(stage / 'components.json')
        summary = media_inventory.review(info, profile, version, commit, sha)
        install = directory(stage / 'install')
    require(info['runtime_version'] == base and not summary['tools_to_review'],
            f'Check {profile} runtime and tool versions')
    require(not any(token in json.dumps(info) for token in ('/home/', '/tmp/', '/root/', 'PRIVATE KEY')),
            'Unexpected private data in the inventory')
    if not rc:
        verify_receipt(install, iso, sha, commit, require_kernel=profile == 'full',
                       require_terminals=True, require_recovery=True, require_maintenance=True,
                       require_console=True)
    installed, report_digest = record_snapshot(install / 'summary.json')
    candidate_review.verify_platform(info['host_tools'], installed)
    if not rc:
        live = candidate_live.review(stage, profile, iso, info, installed)
    require(live and (profile == 'full' or 'postgres' in live), 'Missing live boot')
    summary.update(live={k: v['summary_sha256'] for k, v in live.items()},
                   boot_stages=installed['completed_stages'], install_report_sha256=report_digest,
                   kernel_required=profile == 'full', console=True, terminal_dimensions=['80x24', '132x27'],
                   offline_recovery=True, patch_cycle=True, rc_gates=rc)
    if previous:
        inputs = [directory(stage / 'upgrade'), *previous]
        result = candidate_review.transition(inputs, profile, info)
        require(result['before'] == result['rollback'] and result['after']['upgrade'] == 'CONFIRMED'
                and re.fullmatch('[0-9a-f]{64}', result['application']),
                f'Incomplete {profile} upgrade or rollback observations')
        summary['upgrade'] = result
    return iso, info, summary


def previous_media(full, degraded):
    if full is None and degraded is None:
        return dict(full=None, degraded=None)
    require(full and degraded and len(full) == len(degraded) == 3
            and full[2] == degraded[2] and full[1] != degraded[1],
            'Supply both prior images with independent digests and a common revision')
    return dict(full=full, degraded=degraded)


def terminal(workspace, candidate, image, archive):
    stage = directory(workspace / 'container')
    version = candidate['version']
    filename = stage / f'linux400-{version}-ssh-amd64.docker.tar.gz'
    report = verify_terminal_archive.verify(filename, archive, image, candidate['source_commit'], version)
    container_security.inspect_export(filename, report['layers'])
    scan, _ = record_snapshot(stage / 'scout/receipt.json')
    container_security.review(scan, image)
    require(digest(stage / 'scout/report.sarif') == scan['report_sha256'], 'Changed Docker Scout report')
    report['scout'] = scan
    built, first = record_snapshot(stage / 'built.json')
    loaded, second = record_snapshot(stage / 'reloaded.json')
    checks = container_receipt.check_pair(built, loaded, image, archive, version)
    report.update(checks=checks, checker_sha256=digest(CHECKER), exercises_sha256=[first, second])
    return filename, report


def save(folder, name, value):
    if not isinstance(value, str):
        value = json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False)
    with (folder / name).open('x', encoding='utf-8') as output:
        output.write(value.rstrip() + '\n')


def duplicate(folder, source, expected):
    with evidence_file(source) as data, (folder / source.name).open('xb') as output:
        shutil.copyfileobj(data, output, 1024 ** 2)
    require(digest(folder / source.name) == expected, f'Changed artifact {source.name}')


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.files = set()

    def handle_starttag(self, tag, attrs):
        if tag == 'a':
            target = dict(attrs)['href']
            require(re.fullmatch('[A-Za-z0-9][A-Za-z0-9._+-]*', target), 'Expected a local file')
            self.files.add(target)


def write_assets(folder, candidate, verification, inputs, artifacts):
    version, commit = candidate['version'], candidate['source_commit']
    container = verification['tests']['docker']
    cards = []
    for source, sha, title, description in artifacts:
        duplicate(folder, source, sha)
        size = (folder / source.name).stat().st_size / 1048576
        kind, category = ('ISO', 'Boot media') if source.suffix == '.iso' else ('Archive', 'Container')
        cards.append(f'<article><span class="label">{category}</span><h2>{title}</h2>'
                     f'<p>{description}</p><a class="file" href="{html.escape(source.name)}" download>'
                     f'Save {kind}<span class="mono">{size:.1f} MiB</span></a>'
                     f'<code>SHA-256<br>{sha}</code></article>')
    compose = ROOT / 'compose.yaml'
    duplicate(folder, compose, digest(compose))
    duplicate(folder, CHECKER, container['checker_sha256'])
    for profile, inventory in inputs.items():
        save(folder, f'components-{profile}.json', inventory)
    save(folder, 'candidate.json', candidate)
    save(folder, 'verification.json', verification)
    save(folder, 'operator-review.html', worksheet(candidate))
    setup = (ASSETS / 'setup.txt').read_text(encoding='utf-8')
    logo = ROOT / 'branding/waimanu-linux.svg'
    duplicate(folder, logo, digest(logo))
    save(folder, 'README.md', setup.format(version=version, tip=commit, docker=artifacts[-1][0].name,
                                          image_id=container['image_id'], archive_hash=container['archive_sha256']))
    index = (ASSETS / 'index.html').read_text(encoding='utf-8')
    page = index.replace('__TIP__', commit).replace('__VERSION__', version).replace('__CARDS__', '\n'.join(cards))
    save(folder, 'index.html', page)
    links = Links()
    links.feed(page)
    links.close()
    files = sorted(folder.iterdir())
    require(links.files == {p.name for p in files if p.name != 'index.html'} | {'SHA256SUMS'},
            'The preview index must link exactly the delivered files')
    save(folder, 'SHA256SUMS', ''.join(f'{digest(p)}  {p.name}\n' for p in files))


def publish(folder, destination):
    """Atomic on Linux. Never replace even an empty directory created during validation."""
    rename = ctypes.CDLL(None, use_errno=True).renameat2
    rename.argtypes = (ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint)
    if rename(-100, os.fsencode(folder), -100, os.fsencode(destination), 1):  # AT_FDCWD, RENAME_NOREPLACE
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error), str(destination))


def prepare(args):
    workspace = directory(args.workspace).resolve(strict=True)
    require(not os.path.lexists(args.output), 'Preserve the existing destination')
    destination = directory(args.output.parent).resolve(strict=True) / args.output.name
    checkout(args.source_commit)
    base, version = versions(ROOT)
    public_tag(version)  # Validate both prereleases and numeric GA labels.
    candidate = dict(version=version, source_commit=args.source_commit,
                     media_sha256=dict(full=args.full_sha256, degraded=args.degraded_sha256))
    validate_candidate(candidate)
    verification = dict(scope='Private preview. Independent review and release approval pending.',
                        tests={}, platform='linux/amd64', maintenance_level=base)
    previous = previous_media(args.upgrade_full, args.upgrade_degraded)
    inputs, artifacts = {}, []
    for profile, description in (
            ('full', 'UEFI boot and installation with ZFS and kernel enforcement.'),
            ('degraded', 'UEFI boot and installation with runtime controls and a live PostgreSQL demo.')):
        iso, inputs[profile], verification['tests'][profile] = medium(
            workspace, profile, base, candidate, rc=args.rc, previous=previous[profile])
        artifacts.append((iso, candidate['media_sha256'][profile], profile.title(), description))
    require(all(inputs['full'][k] == inputs['degraded'][k] for k in ('cargo', 'rustc', 'rpg_manifest_sha256')),
            'Mixed toolchains')
    verification['dependencies'] = candidate_dependencies.review(
        args.dependencies, args.dependencies_sha256, candidate, inputs)
    archive, verification['tests']['docker'] = terminal(workspace, candidate, args.image_id, args.archive_sha256)
    artifacts.append((archive, args.archive_sha256, 'Docker over SSH',
                      'Degraded terminal with key-based access, a local database and persistent volumes.'))
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix='.linux400-preview-') as tmp:
        out = Path(tmp)
        write_assets(out, candidate, verification, inputs, artifacts)
        require(all(p.is_file() and not p.is_symlink() and p.stat().st_mode & 0o077 == 0 for p in out.iterdir()),
                'Expected private regular files')
        checksum = digest(out / 'SHA256SUMS')
        checkout(args.source_commit)
        publish(out, destination)
    return checksum


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--rc', action='store_true',
                        help='Replay the complete build_release_rc.sh evidence for both profiles')
    for profile in ('full', 'degraded'):
        parser.add_argument('--upgrade-' + profile, nargs=3, metavar=('OLD_ISO', 'SHA256', 'COMMIT'),
                            help='Check the upgrade and rollback from this prior installation image')
    for option in ('workspace', 'output', 'dependencies'):
        parser.add_argument('--' + option, type=Path, required=True)
    for option in ('source-commit', 'full-sha256', 'degraded-sha256', 'image-id', 'archive-sha256',
                   'dependencies-sha256'):
        parser.add_argument('--' + option, required=True)
    args = parser.parse_args()
    try:
        print(prepare(args), ' SHA256SUMS')
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as error:
        parser.error(f'Private preview rejected ({error})')


if __name__ == '__main__':
    main()
