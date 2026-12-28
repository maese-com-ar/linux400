"""Install a GitHub-attested site from the socket or an operator-reviewed release from stdin.

Run as waimanu-web using a root-installed copy and a regular file or pipe.
Use --install-reviewed SOURCE_SHA COMBINED_SHA256 EXPECTED_CURRENT after independently
verifying the source tag and archive. EXPECTED_CURRENT is the relative current symlink
target. Use --rollback to restore the previous tree and recheck the origin.

Before increasing COMBINED_LIMIT, provision the backing disk, local volume and claim
for retained releases, staging, a temporary archive and filesystem overhead. Upgrade
the installed publisher and the offline builder together. Never discard GA editions
to make the archive fit.
"""
import fcntl
from hashlib import sha256
from http.client import HTTPSConnection
import io
import json
import os
from pathlib import Path
import pwd
import re
import shutil
import socket
import stat
import sys
import tarfile
import tempfile

ROOT = Path('/srv/waimanu')
CONFIG = Path('/etc/waimanu-web/verification.json')
ISSUER = 'https://token.actions.githubusercontent.com'
REPO = 'maese-com-ar/linux400'
MAIN = 'refs/heads/main'
HOST = 'waimanu.maese.com.ar'
LIMIT = 12 * 1024**2
# Keep headroom for active, prior and staged trees on the 256 MiB local volume.
COMBINED_LIMIT = 48 * 1024**2
FIXED = {'index.html', '404.html', 'commands/index.html', 'search/index.html',
         'emblem.svg', 'emblem.png', 'library.css', 'library.js', 'robots.txt',
         'search.json', 'sitemap.xml'} | {f'manuals/wl-{n}000/index.html' for n in range(1, 11)}
# Installed without a checkout. Only accept canonical scripts/ci/channels.py tags.
NUMBER = r'(?:0|[1-9][0-9]{0,5})'
EDITION = re.compile(rf'v({NUMBER})\.({NUMBER})\.({NUMBER})-(?:(alfa|beta)\.([1-9][0-9]*)|ga)')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def identify(claims):
    expected = dict(repository=REPO, repository_id='1197487873', repository_visibility='private',
                    repository_owner='maese-com-ar', repository_owner_id='348812789',
                    actor='andrescastiglia', actor_id='2077232', event_name='push',
                    ref=MAIN, runner_environment='self-hosted',
                    workflow_ref=f'{REPO}/.github/workflows/oracle-ci.yml@{MAIN}')
    for key, value in expected.items():
        require(claims.get(key) == value, 'Unexpected ' + key)
    sha = claims['sha']
    require(re.fullmatch('[0-9a-f]{40}', sha) and sha == claims['workflow_sha'], 'Invalid source revision')
    run = (claims['run_id'], claims['run_attempt'])
    require(all(re.fullmatch('[1-9][0-9]{0,19}', n) for n in run), 'Invalid run identity')
    return sha, tuple(map(int, run))


def verify(assertion, digest):
    sys.path.insert(0, '/opt/waimanu/relay-py')
    import jwt
    client = jwt.PyJWKClient(ISSUER + '/.well-known/jwks', timeout=12)
    key = client.get_signing_key_from_jwt(assertion)
    claims = jwt.decode(assertion, key.key, algorithms=['RS256'], issuer=ISSUER,
                        audience='waimanu:' + digest,
                        options={'strict_aud': True, 'require': ['exp', 'iat', 'nbf', 'jti', 'sub']})
    return identify(claims)


def inject(html, config):
    tags = []
    for name, value in config.items():
        require(name in ('google-site-verification', 'msvalidate.01')
                and re.fullmatch('[A-Za-z0-9_-]{8,150}', value), 'Unexpected verification field')
        tags.append(f'<meta name="{name}" content="{value}">')
    marker = b'<!-- verification -->'
    require(html.count(marker) == 1, 'Missing verification location')
    return html.replace(marker, '\n'.join(tags).encode()) if tags else html


def edition_key(tag):
    match = EDITION.fullmatch(tag) if isinstance(tag, str) and len(tag) <= 64 else None
    require(match, 'Invalid edition tag')
    major, minor, patch, channel, serial = match.groups()
    return ({None: 0, 'beta': 1, 'alfa': 2}[channel],
            tuple(map(int, (major, minor, patch, serial or '0'))))


def versions(path):
    return validate_versions(json.loads((path / 'versions.json').read_bytes()))


def validate_versions(data):
    require(isinstance(data, dict) and set(data) == {'default', 'versions'}
            and isinstance(data['versions'], list) and data['versions'], 'Invalid version manifest')
    result = {}
    previous = None
    for item in data['versions']:
        require(isinstance(item, dict) and set(item) == {'tag', 'path', 'sha256'}, 'Invalid edition')
        tag = item['tag']
        channel, order = edition_key(tag)
        require(item['path'] == f'/versions/{tag}/' and isinstance(item['sha256'], str)
                and re.fullmatch('[0-9a-f]{64}', item['sha256']), 'Invalid edition metadata')
        require(previous is None or previous[0] < channel
                or previous[0] == channel == 0 and order < previous[1], 'Invalid edition order')
        previous = channel, order
        result[tag] = item['sha256']
    require(data['default'] == next(iter(result)), 'Invalid default edition')
    return result


def stage(archive, dest, config, *, combined=False):
    layouts = {}
    size = 0
    limit = COMBINED_LIMIT if combined else LIMIT
    stream = archive if combined else io.BytesIO(archive)
    with tarfile.open(fileobj=stream, mode='r:') as src:
        for item in src:
            name = item.name
            size += item.size
            require(item.type == tarfile.REGTYPE and not item.pax_headers and 0 < item.size < 2 * 1024**2
                    and size <= limit and (not combined or item.mode == 0o644),
                    'Unexpected archive member')
            if combined and name == 'versions.json':
                require(not (dest / 'versions.json').exists(), 'Duplicate manifest')
                path = dest / 'versions.json'
            else:
                tag, member = '', name
                if combined and name.startswith('versions/'):
                    tag, _, member = name.removeprefix('versions/').partition('/')
                    edition_key(tag)
                seen = layouts.setdefault(tag, set())
                require(member not in seen and len(seen) < 512
                        and (member in FIXED or re.fullmatch('commands/[a-z0-9]{1,40}/index[.]html', member)),
                        'Unexpected archive member')
                seen.add(member)
                directory = dest / 'versions' / tag if tag else dest
                path = directory / member
            data = src.extractfile(item).read()
            require(len(data) == item.size, 'Truncated input')
            if name == 'index.html':
                data = inject(data, config)
            if name.endswith('.html'):
                require(b'<!doctype html>' in data and b'rel="canonical"' in data
                        and b'Linus Torvalds' in data, 'Missing publication metadata')
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open('xb') as page:
                page.write(data)
    require('' in layouts and all(FIXED <= seen and len(seen - FIXED) == 199
                                 for seen in layouts.values()), 'Incomplete website')
    if combined:
        require((dest / 'versions.json').is_file(), 'Missing version manifest')
        catalog = versions(dest)
        require(set(layouts) == {'', *catalog}
                and layouts[''] == layouts[next(iter(catalog))], 'Unexpected edition layouts')
    dest.chmod(0o755)


class Origin(HTTPSConnection):
    def connect(self):
        sock = socket.create_connection(('127.0.0.1', 443), timeout=5)
        self.sock = self._context.wrap_socket(sock, server_hostname=self.host)


def smoke(path):
    checks = [('/', 'index.html', 200), ('/sitemap.xml', 'sitemap.xml', 200),
              ('/search.json', 'search.json', 200),
              ('/commands/wrkactjob/', 'commands/wrkactjob/index.html', 200),
              ('/not-in-this-library', '404.html', 404)]
    if (path / 'versions.json').is_file():
        checks.append(('/versions.json', 'versions.json', 200))
        for tag in versions(path):
            prefix = f'versions/{tag}/'
            checks.extend([('/' + prefix, prefix + 'index.html', 200),
                           ('/' + prefix + 'search.json', prefix + 'search.json', 200)])
    for url, name, status in checks:
        connection = Origin(HOST)
        try:
            connection.request('GET', url)
            reply = connection.getresponse()
            require(reply.status == status and reply.read() == (path / name).read_bytes(), 'Origin check failed')
        finally:
            connection.close()


def validate_release(version):
    require(re.fullmatch(r'releases/(?:maintenance|[a-f0-9]{40}-[0-9]+-[0-9]+|reviewed-[a-f0-9]{40}-[a-f0-9]{64})',
                         version) and not (ROOT / version).is_symlink()
            and (ROOT / version / 'index.html').is_file(), 'Unknown release')


def swap(name, version):
    validate_release(version)
    temp = ROOT / ('.' + name)
    temp.unlink(missing_ok=True)
    temp.symlink_to(version)
    temp.replace(ROOT / name)


def activate(version, check):
    old = os.readlink(ROOT / 'current')
    validate_release(old)
    swap('current', version)
    try:
        check(ROOT / version)
        swap('previous', old)
    except Exception:
        swap('current', old)
        raise


def deploy(version, check):
    try:
        activate(version, check)
    except Exception:
        if os.readlink(ROOT / 'current') != version:
            shutil.rmtree(ROOT / version)
        raise


def publish(archive, revision, run, check=smoke):
    last = ROOT / '.last'
    if last.exists():
        require(run > tuple(json.loads(last.read_bytes())), 'Replayed or superseded run')
    version = f'releases/{revision}-{run[0]}-{run[1]}'
    config = json.loads(CONFIG.read_bytes()) if CONFIG.exists() else {}
    with tempfile.TemporaryDirectory(dir=ROOT) as scratch:
        dest = Path(scratch) / 'new'
        dest.mkdir()
        stage(archive, dest, config)
        dest.rename(ROOT / version)
    stamp = ROOT / '.next'
    stamp.write_text(json.dumps(run))
    stamp.replace(last)
    deploy(version, check)


def validate_retention(catalog, previous):
    for tag, digest in previous.items():
        if tag in catalog:
            require(catalog[tag] == digest, 'Previously reviewed edition changed')
            continue
        channel, order = edition_key(tag)
        require(channel and any(kind == channel and newer > order
                                for kind, newer in map(edition_key, catalog)),
                'Missing or superseded edition')


def retain(catalog):
    # The previous release may contain newer editions following an explicit rollback.
    for name in ('current', 'previous'):
        pointer = ROOT / name
        if not pointer.is_symlink():
            continue
        version = os.readlink(pointer)
        if not version.startswith('releases/reviewed-'):
            continue
        validate_release(version)
        validate_retention(catalog, versions(ROOT / version))


def install_reviewed(stream, revision, digest, expected, check=smoke):
    """Accept only an operator-pinned combined tar. This is separate from the OIDC replay counter."""
    require(re.fullmatch('[a-f0-9]{40}', revision) and re.fullmatch('[a-f0-9]{64}', digest),
            'Invalid reviewed release identity')
    validate_release(expected)
    require(os.readlink(ROOT / 'current') == expected, 'Current release changed')
    version = f'releases/reviewed-{revision}-{digest}'
    require(not os.path.lexists(ROOT / version), 'Reviewed release already installed')
    with tempfile.TemporaryDirectory(dir=ROOT) as scratch:
        dest = Path(scratch) / 'new'
        dest.mkdir()
        with tempfile.TemporaryFile(dir=scratch) as archive:
            checksum = sha256()
            size = 0
            while chunk := stream.read(128 * 1024):
                size += len(chunk)
                require(size <= COMBINED_LIMIT, 'Archive size')
                archive.write(chunk)
                checksum.update(chunk)
            require(size and checksum.hexdigest() == digest, 'Reviewed archive digest mismatch')
            archive.seek(0)
            config = json.loads(CONFIG.read_bytes()) if CONFIG.exists() else {}
            stage(archive, dest, config, combined=True)
        retain(versions(dest))
        require(os.readlink(ROOT / 'current') == expected, 'Current release changed')
        dest.rename(ROOT / version)
    deploy(version, check)


def main():
    os.umask(0o022)
    with (ROOT / '.lock').open('a') as lease:
        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if sys.argv[1:] == ['--rollback']:
            previous = os.readlink(ROOT / 'previous')
            require(previous != 'releases/maintenance', 'No prior publication')
            activate(previous, smoke)
            print('Reverted to', previous)
            return
        if len(sys.argv) == 5 and sys.argv[1] == '--install-reviewed':
            mode = os.fstat(0).st_mode
            require((stat.S_ISREG(mode) or stat.S_ISFIFO(mode))
                    and pwd.getpwuid(os.geteuid()).pw_name == 'waimanu-web', 'Local operator required')
            revision, digest, expected = sys.argv[2:]
            install_reviewed(sys.stdin.buffer, revision, digest, expected)
            print('OK', revision, digest)
            return
        require(len(sys.argv) == 1, 'Arguments rejected')
        token = sys.stdin.buffer.readline(16384)
        require(token.endswith(b'\n'), 'Invalid attestation')
        archive = sys.stdin.buffer.read(LIMIT+1)
        require(0 < len(archive) <= LIMIT, 'Archive size')
        digest = sha256(archive).hexdigest()
        revision, run = verify(token.strip().decode('ascii'), digest)
        publish(archive, revision, run)
        print('OK', revision, digest)


if __name__ == '__main__':
    main()
