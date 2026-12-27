#!/usr/bin/env python3
"""Package reviewed notices and third-party source inputs for a Linux/400 release."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/build'))
import media_inventory
from media_inventory import digest, require
from private_preview import checkout, publish, validate_candidate
from release_version import versions

LIMIT = 2_000_000_000
LOCAL = ('LICENSE', 'NOTICE')
LICENSE = 'Apache-2.0'
APORTS = 'https://gitlab.alpinelinux.org/alpine/aports/-/archive'
PIN_FILE = Path(__file__).with_name('distribution_sources.json')
LEAF = re.compile(r'[a-zA-Z0-9_][a-zA-Z0-9@.+_~-]{0,254}')
NOTICE = re.compile(r'^(?:LICEN[CS]E|COPYING|COPYRIGHT|NOTICE)(?:[_.-]|$)', re.I)


def encoded(value):
    return (json.dumps(value, sort_keys=True, indent=2) + '\n').encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def regular(path, limit):
    require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= limit,
            f'Invalid input {path.name}')
    return path


def obtain(cache, name, url, pin, fetch):
    """Only fetch reviewed inputs. Never execute a recipe or use credentials."""
    require(LEAF.fullmatch(name) and re.fullmatch('[0-9a-f]{64}|[0-9a-f]{128}', pin), 'Invalid source pin')
    path = cache / name
    algorithm = 'sha512' if len(pin) == 128 else 'sha256'

    def check(file):
        with regular(file, 512 * 1024**2).open('rb') as src:
            require(hashlib.file_digest(src, algorithm).hexdigest() == pin, f'Changed source {name}')

    if not os.path.lexists(path) and fetch:
        cache.mkdir(parents=True, exist_ok=True)
        # A redirect would hand an approved request to an unreviewed origin.
        class Direct(urllib.request.HTTPRedirectHandler):
            def redirect_request(self, *args):
                return None

        with tempfile.NamedTemporaryFile(dir=cache) as tmp:
            with urllib.request.build_opener(Direct()).open(url, timeout=120) as response:
                require(response.status == 200, f'Incomplete source {name}')
                while chunk := response.read(1024**2):
                    require(tmp.tell() + len(chunk) <= 512 * 1024**2, f'Source too large {name}')
                    tmp.write(chunk)
            tmp.flush()
            check(Path(tmp.name))
            os.link(tmp.name, path)
    check(path)
    return path


def recipe_inputs(file, key, revision):
    """Parse literal checksums only. Local patches travel with the pinned recipe."""
    prefix = 'aports-' + revision + '-' + key.replace('/', '-') + '/' + key + '/'
    local = {}
    with tarfile.open(file, 'r|gz') as tar:
        for item in tar:
            if not item.isfile():
                continue
            leaf = item.name.removeprefix(prefix)
            require(item.name.startswith(prefix) and '..' not in leaf.split('/') and leaf not in local
                    and item.size <= 8 * 1024**2, f'Unexpected recipe entry for {key}')
            local[leaf] = tar.extractfile(item).read()
    recipe = local['APKBUILD'].decode()
    fields = re.findall(r'^sha512sums="([^"]*)"$', recipe, re.M)
    if not fields and key in ('main/krb5-conf', 'main/alpine-base'):
        require('source=' not in recipe and 'sha512sums=' not in recipe, 'Changed static package')
        return {}
    require(len(fields) == 1, f'Expected literal checksums in {key}')
    external = {}
    for line in fields[0].strip().splitlines():
        match = re.fullmatch(r'([a-f0-9]{128})  (.+)', line)
        require(match and LEAF.fullmatch(match[2]) and match[2] not in external,
                f'Unsupported input in {key}')
        pin, name = match.groups()
        if name in local:
            require(hashlib.sha512(local[name]).hexdigest() == pin, f'Changed patch {name}')
        else:
            external[name] = pin
    return external


def repositories(cache, digests):
    require(set(digests) == {'main', 'community'}, 'Expected both repository indexes')
    result = {}
    for repo, expected in digests.items():
        index = cache / repo / 'x86_64/APKINDEX.tar.gz'
        require(digest(index) == expected, f'Incorrect APK index {repo}')
        with tarfile.open(index, 'r:gz', ignore_zeros=True) as tar:
            records = tar.extractfile('APKINDEX').read().decode().strip().split('\n\n')
        for record in records:
            fields = dict(line.split(':', 1) for line in record.splitlines())
            key = fields['P'], fields['V']
            require(key not in result, f'Ambiguous repository for {key[0]}')
            result[key] = repo, fields
    return result


def alpine_inputs(pair, apk_cache, cache, pins, fetch, sources):
    index = repositories(apk_cache, pair['full']['alpine']['indexes_sha256'])
    packages, recipes, distfiles = {}, {}, {}
    for profile, inventory in pair.items():
        for role, rows in sorted(inventory['alpine']['packages'].items()):
            for pkg in rows:
                identifier = pkg['name'], pkg['version']
                repo, record = index[identifier]
                require(all(pkg[field] == record[token] for field, token in
                            [('arch', 'A'), ('origin', 'o'), ('license', 'L'), ('source_commit', 'c')]),
                        f'Package metadata mismatch for {pkg["name"]}')
                key = repo + '/' + pkg['origin']
                version, revision, pin = pins[key]
                require(LEAF.fullmatch(pkg['origin']) and (version, revision) ==
                        (pkg['version'], pkg['source_commit']), f'Review updated aports recipe for {key}')
                if identifier not in packages:
                    binary = apk_cache / repo / 'x86_64' / ('-'.join(identifier) + '.apk')
                    packages[identifier] = dict(name=pkg['name'], version=version, recipe=key,
                                                license=pkg['license'], sha256=digest(binary), used_by=[])
                packages[identifier]['used_by'].append(profile + '/' + role)
                if key == 'main/linux-firmware':
                    require(pkg['name'] == 'linux-firmware-none', 'Unreviewed firmware payload')
                if key in recipes:
                    continue
                url = f'{APORTS}/{revision}/aports-{revision}.tar.gz?path={key}'
                leaf = f'{revision}-{repo}-{pkg["origin"]}.tar.gz'
                recipe = obtain(cache / 'recipes', leaf, url, pin, fetch)
                inputs = recipe_inputs(recipe, key, revision)
                # This empty metapackage ships no firmware files.
                if key == 'main/linux-firmware':
                    with tarfile.open(binary, 'r:gz', ignore_zeros=True) as tar:
                        require(all(m.name == '.PKGINFO' or m.name.startswith('.SIGN.') for m in tar),
                                'Unexpected data in the empty firmware package')
                    inputs = {}
                for name, checksum in inputs.items():
                    require(distfiles.setdefault(name, checksum) == checksum, f'Conflicting distfiles for {name}')
                sources['recipes/' + leaf] = recipe, pin
                recipes[key] = dict(url=url, archive=leaf, sources=inputs)
    for name, pin in sorted(distfiles.items()):
        url = f'https://distfiles.alpinelinux.org/distfiles/v3.25/{name}'
        path = obtain(cache / 'distfiles', name, url, pin, fetch)
        sources['distfiles/' + name] = path, digest(path)
    return dict(packages=[packages[key] for key in sorted(packages)], recipes=recipes)


def notice(docs, data):
    require(0 < len(data) < 20 * 1024**2 and b'\0' not in data, 'Invalid notice content')
    key = 'notices/' + sha(data) + '.txt'
    docs[key] = data
    return key


def crate_notices(file, key, docs):
    result = {}
    extra = {'fxhash-0.2.1': {'lib.rs'}, 'r-efi-7.2.0': {'AUTHORS', 'README.md'}}.get(key, set())
    with tarfile.open(file, 'r|gz') as tar:
        for item in tar:
            name = item.name.removeprefix(key + '/')
            if not item.isfile() or (not NOTICE.match(Path(name).name) and name not in extra):
                continue
            require(item.name.startswith(key + '/') and '..' not in name.split('/') and name not in result
                    and item.size < 4 * 1024**2, f'Unexpected license path in {key}')
            data = tar.extractfile(item).read()
            if name == 'lib.rs':
                data = data.split(b'\n\n', 1)[0] + b'\n'
            result[name] = notice(docs, data)
    require(extra <= result.keys(), f'Missing embedded notices for {key}')
    return result


def cargo_inputs(cargo, crates, cache, pins, fetch, docs, sources):
    lock = ROOT / 'Cargo.lock'
    require(digest(lock) == cargo['lock_sha256'], 'Changed Cargo lock')
    locked = {(pkg['name'], pkg['version']): pkg for pkg in tomllib.loads(lock.read_text())['package']}
    result = []
    for pkg in cargo['packages']:
        name, version = pkg['name'], pkg['version']
        item = locked.pop((name, version))
        key = f'{name}-{version}'
        require(LEAF.fullmatch(key), 'Unexpected package name')
        if pkg['source'] != 'crates.io':
            # Never add the local manifest, source tree or working paths to the archive.
            manifest = ROOT / pkg['source']
            require('source' not in item and digest(manifest) == pkg['sha256'], 'Wrong local package')
            meta = tomllib.loads(manifest.read_text())['package']
            require((meta['name'], meta['version']) == (name, version) and
                    meta.get('license') == pkg['license'] == LICENSE, f'Check local license for {key}')
            result.append(dict(name=name, version=version, license=LICENSE, notices=list(LOCAL)))
            continue
        require(item['source'] == media_inventory.REGISTRY and item['checksum'] == pkg['sha256'],
                f'Unverified Cargo source for {key}')
        path = crates / (key + '.crate')
        require(digest(path) == item['checksum'], f'Changed crate {key}')
        sources['crates/' + path.name] = path, item['checksum']
        notices = crate_notices(path, key, docs)
        for ref, pin in pins.get(key, []):
            url = 'https://raw.githubusercontent.com/' + ref
            file = obtain(cache / 'supplements', pin + '.txt', url, pin, fetch)
            notices[url] = notice(docs, file.read_bytes())
        require(notices, f'Missing third-party notice for {key}')
        result.append(dict(name=name, version=version, license=pkg['license'],
                           archive=path.name, notices=notices))
    require(not locked, 'Inventory omits locked packages')
    return result


def source_notices(file, docs):
    """Collect upstream license documents alongside the complete source archive."""
    headers = {'lddtree.sh', 'bridge.pre-up', 'certdata.txt', 'mk-ca-bundle.pl', 'c_rehash.c'}

    def wanted(name):
        return NOTICE.match(Path(name).name) and (
            name.count('/') <= 1 or name.split('/')[-2] in ('doc', 'docs')
            or file.suffix == '.zip' and '@v' in name)

    def scan(tar):
        found = {}
        for item in tar:
            embedded = Path(item.name).name in headers
            if item.isfile() and (wanted(item.name) or embedded):
                require(item.size < 8 * 1024**2, 'Oversize license text')
                data = tar.extractfile(item).read()
                if embedded:
                    data = data.split(b'\n\n', 1)[0] + b'\n'
                found[item.name] = notice(docs, data)
        return found

    if file.name.endswith('.zip'):
        with zipfile.ZipFile(file) as archive:
            return {entry.filename: notice(docs, archive.read(entry)) for entry in archive.infolist()
                    if not entry.is_dir() and wanted(entry.filename) and entry.file_size < 8 * 1024**2}
    if file.name.endswith('.tar.lz'):
        # Python tarfile cannot read lzip. Decode only the already verified archive.
        with subprocess.Popen(['xz', '--format=lzip', '-dc', '--', file],
                              stdout=subprocess.PIPE, stdin=subprocess.DEVNULL) as decoder:
            with tarfile.open(fileobj=decoder.stdout, mode='r|') as tar:
                result = scan(tar)
            while decoder.stdout.read(1024**2):
                pass
            require(decoder.wait() == 0, 'Invalid lzip input')
            return result
    if file.name.endswith(('.tgz', '.tar.gz', '.tar.bz2', '.tar.xz')):
        with tarfile.open(file, 'r:*') as tar:
            return scan(tar)
    return {}


def toolchain(workspace, pair, cache, pins, fetch, docs, sources):
    rust, notices = pins['rust'], {}
    for profile, inventory in pair.items():
        sdk = workspace / profile / 'rootfs-build/opt/l400/rust'
        manifest = sdk / 'sdk.json'
        for binary, pin in pins['age_go']['binaries'].items():
            require(digest(workspace / profile / 'rootfs-build/usr/bin' / binary) == pin,
                    'Recheck the Go dependencies in the age executables')
        require(rust['sdk_sha256'] == digest(manifest) == inventory['sdk_manifest_sha256']
                and inventory['rustc']['version'].startswith('rustc ' + rust['version'] + ' '),
                'Unreviewed Rust SDK')
        commands = inventory['host_tools']['commands']
        for name in ('grub-mkstandalone', 'grub-mkrescue'):
            require(commands[name]['banner'].endswith(' (GRUB) 2.14-2ubuntu3'), 'Unreviewed bootloader')
    for name, pin in json.loads(manifest.read_bytes())['files'].items():
        if not re.fullmatch(r'share/doc/rust/(?:licenses/[a-zA-Z0-9.+_-]+\.txt|COPYRIGHT(?:-library)?\.html)', name):
            continue
        file = sdk / name
        require(digest(file) == pin, f'Changed Rust notice {name}')
        notices[name] = notice(docs, file.read_bytes())
    require('share/doc/rust/COPYRIGHT.html' in notices, 'Missing Rust SDK notices')
    archive = 'rustc-' + rust['version'] + '-src.tar.xz'
    source = obtain(cache / 'rust', archive, 'https://static.rust-lang.org/dist/' + archive,
                    rust['source_sha256'], fetch)
    sources['rust/' + archive] = source, rust['source_sha256']
    # Ship the exact upstream recovery module, Go sources and linked dependencies.
    for name, meta in pins['age_go']['sources'].items():
        path = obtain(cache / 'go', name, meta['url'], meta['sha256'], fetch)
        sources['go/' + name] = path, meta['sha256']
    for name, pin in pins['ubuntu_grub'].items():
        package = name.split('_')[0]
        url = f'https://archive.ubuntu.com/ubuntu/pool/main/g/{package}/{name}'
        file = obtain(cache / 'boot', name, url, pin, fetch)
        sources['boot/' + name] = file, pin
        if name.endswith('.debian.tar.xz'):
            with tarfile.open(file, 'r:xz') as tar:
                notices[name + '/debian/copyright'] = notice(docs, tar.extractfile('debian/copyright').read())
    return notices


def identity(candidate, components):
    validate_candidate(candidate)
    require(set(components) == {'full', 'degraded'} and len(set(components.values())) == 2 and
            all(re.fullmatch('[0-9a-f]{64}', d) for d in components.values()), 'Invalid inventory pair')
    return encoded(dict(**candidate, components_sha256=components))


def checksums(pins):
    return ''.join(f'{pin}  {name}\n' for name, pin in sorted(pins.items())).encode('ascii')


def write_zip(file, info, entries):
    """Store sources byte-for-byte, with stable timestamps and no local paths."""
    hashes = {}
    with zipfile.ZipFile(file, 'x', allowZip64=False) as archive:
        def add(name, content):
            meta = zipfile.ZipInfo(name)
            meta.external_attr = 0o100644 << 16
            if isinstance(content, bytes):
                archive.writestr(meta, content, compress_type=zipfile.ZIP_DEFLATED)
                return sha(content)
            path, pin = content
            h = hashlib.sha256()
            with regular(path, LIMIT).open('rb') as src, archive.open(meta, 'w') as dst:
                while chunk := src.read(1024**2):
                    h.update(chunk)
                    dst.write(chunk)
            require(h.hexdigest() == pin, f'Source changed while packaging {name}')
            return pin

        hashes['identity.json'] = add('identity.json', info)
        for name, content in sorted(entries.items()):
            require(name not in ('identity.json', 'SHA256SUMS'), 'Reserved name')
            hashes[name] = add(name, content)
        add('SHA256SUMS', checksums(hashes))
    regular(file, LIMIT)


def canonical_layout(file, archive, compression):
    """Only accept the plain, contiguous ZIP layout emitted by write_zip."""
    size = file.stat().st_size
    require(22 <= size <= LIMIT and not archive.comment, 'Invalid ZIP envelope')
    with file.open('rb') as src:
        src.seek(size - 22)
        signature, disk, start, count, total, length, offset, comment = struct.unpack('<4s4H2LH', src.read(22))
        require(signature == b'PK\x05\x06' and disk == start == comment == 0
                and count == total == len(archive.infolist()) and offset + length + 22 == size,
                'Invalid ZIP trailer')
        current = 0
        central = 0
        for entry in archive.infolist():
            expected = zipfile.ZIP_DEFLATED if entry.filename in ('SHA256SUMS', 'identity.json') else compression
            require(entry.header_offset == current and not (entry.extra or entry.comment or entry.flag_bits)
                    and entry.compress_type == expected and entry.date_time == (1980, 1, 1, 0, 0, 0),
                    'Unexpected ZIP metadata')
            src.seek(current)
            header = entry.FileHeader()
            require(src.read(len(header)) == header, 'Noncanonical ZIP header')
            current += len(header) + entry.compress_size
            central += 46 + len(entry.filename.encode('ascii'))
        require(current == offset and central == length, 'Unaccounted ZIP data')


def verify(directory, candidate, components_sha256):
    """Check both archives against independent media identities and return release digests."""
    directory = Path(directory)
    expected = identity(candidate, components_sha256)
    result = {}
    for kind in ('notices', 'sources'):
        name = f'linux400-{candidate["version"]}-{kind}.zip'
        file = regular(directory / name, LIMIT)
        hashes = {}
        with zipfile.ZipFile(file) as archive:
            entries = archive.infolist()
            require(2 < len(entries) < 8192 and sum(e.file_size for e in entries) <= LIMIT, 'Invalid ZIP size')
            canonical_layout(file, archive, zipfile.ZIP_DEFLATED if kind == 'notices' else zipfile.ZIP_STORED)
            for entry in entries:
                parts = entry.filename.split('/')
                require(len(parts) <= 2 and all(LEAF.fullmatch(s) for s in parts)
                        and entry.external_attr >> 16 == 0o100644 and entry.filename not in hashes,
                        'Unexpected path or duplicate in ZIP')
                with archive.open(entry) as src:
                    hashes[entry.filename] = hashlib.file_digest(src, 'sha256').hexdigest()
            manifest = hashes.pop('SHA256SUMS')
            require(manifest == sha(checksums(hashes)), 'Checksum manifest mismatch')
            require(hashes.pop('identity.json') == sha(expected), 'Archive identity mismatch')
            if kind == 'notices':
                for path in LOCAL:
                    require(hashes.pop(path) == digest(ROOT / path), 'Changed project notice')
                require(archive.getinfo('inputs.json').file_size < 8 * 1024**2, 'Oversize inventory')
                index = json.loads(archive.read('inputs.json'))
                hashes.pop('inputs.json')
                require(hashes and all(k == f'notices/{v}.txt' for k, v in hashes.items()), 'Unknown notice')
            else:
                require(hashes == index['sources_sha256'] and hashes and
                        {path.split('/')[0] for path in hashes} == {'boot', 'rust', 'recipes', 'distfiles', 'crates', 'go'},
                        'Unexpected third-party sources')
        result[name] = digest(file)
    return result


def assemble(workspace, pair, cache, crates, apk_cache, fetch):
    docs = {name: regular(ROOT / name, 64 * 1024).read_bytes() for name in LOCAL}
    pins = json.loads(PIN_FILE.read_bytes())
    sources = {}
    sources_index = dict(
        scope='Locked Cargo inputs and Alpine packages for both profiles, including build and optional dependencies.',
        cargo=cargo_inputs(pair['full']['cargo'], crates, cache, pins['extra_notices'], fetch, docs, sources),
        alpine=alpine_inputs(pair, apk_cache, cache, pins['aports'], fetch, sources),
        age_go=pins['age_go'],
        toolchain=toolchain(workspace, pair, cache, pins, fetch, docs, sources),
        sources_sha256={name: pin for name, (_, pin) in sources.items()},
        archive_notices={})
    for name, (path, _) in sorted(sources.items()):
        if name.startswith(('distfiles/', 'go/', 'recipes/')) or name.endswith('.orig.tar.xz'):
            found = source_notices(path, docs)
            if found:
                sources_index['archive_notices'][name] = found
    docs['inputs.json'] = encoded(sources_index)
    return docs, sources


def prepare(args):
    require(not os.path.lexists(args.output), 'Preserve existing output')
    checkout(args.source_commit)
    base, version = versions(ROOT)
    pair, components = {}, {}
    candidate = dict(version=version, source_commit=args.source_commit,
                     media_sha256=dict(full=args.full_sha256, degraded=args.degraded_sha256))
    validate_candidate(candidate)
    for profile, pin in candidate['media_sha256'].items():
        stage = args.workspace / profile
        require(digest(stage / f'linux400-{version}-{profile}-x86_64.iso') == pin, 'Wrong ISO')
        file = stage / 'components.json'
        if not os.path.lexists(file):
            file = stage / 'rc-evidence' / version / 'artifacts/components.json'
        content = regular(file, 8 * 1024**2).read_bytes()
        components[profile] = sha(content)
        data = pair[profile] = json.loads(content)
        report = media_inventory.review(data, profile, version, args.source_commit, pin)
        require(data['schema'] == media_inventory.SCHEMA and data['runtime_version'] == base and not report['licenses_to_review']
                and not report['tools_to_review'], 'Unresolved package or tool inputs')
    for key in ('cargo', 'rustc', 'rpg_manifest_sha256', 'sdk_manifest_sha256'):
        require(pair['full'][key] == pair['degraded'][key], 'Inconsistent input pair')
    require(pair['full']['alpine']['indexes_sha256'] == pair['degraded']['alpine']['indexes_sha256'],
            'Mixed Alpine indexes')
    docs, sources = assemble(args.workspace, pair, args.cache, args.crates_cache, args.apk_cache, args.fetch)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as folder:
        stage = Path(folder)
        for kind, entries in [('notices', docs), ('sources', sources)]:
            write_zip(stage / f'linux400-{version}-{kind}.zip', identity(candidate, components), entries)
        hashes = verify(stage, candidate, components)
        checkout(args.source_commit)
        publish(stage, args.output)
    return hashes


if __name__ == '__main__':
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ('workspace', 'output', 'apk-cache', 'crates-cache', 'cache'):
        parser.add_argument('--' + key, type=Path, required=True)
    for key in ('source-commit', 'full-sha256', 'degraded-sha256'):
        parser.add_argument('--' + key, required=True)
    parser.add_argument('--fetch', action='store_true', help='Download missing pinned third-party inputs')
    try:
        print(checksums(prepare(parser.parse_args())).decode(), end='')
    except (ValueError, KeyError, OSError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.error(str(error))
