"""Receive a single GitHub-attested static archive via systemd socket activation."""
import fcntl
from hashlib import sha256
from http.client import HTTPSConnection
import io
import json
import os
from pathlib import Path
import re
import shutil
import socket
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
FIXED = {'index.html', '404.html', 'commands/index.html', 'search/index.html',
         'emblem.svg', 'emblem.png', 'library.css', 'library.js', 'robots.txt',
         'search.json', 'sitemap.xml'} | {f'manuals/wl-{n}000/index.html' for n in range(1, 11)}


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


def stage(archive, dest, config):
    seen = set()
    size = 0
    with tarfile.open(fileobj=io.BytesIO(archive), mode='r:') as src:
        for item in src:
            name = item.name
            size += item.size
            require(item.type == tarfile.REGTYPE and not item.pax_headers and 0 < item.size < 2 * 1024**2
                    and size <= LIMIT and name not in seen and len(seen) < 512
                    and (name in FIXED or re.fullmatch('commands/[a-z0-9]{1,40}/index[.]html', name)),
                    'Unexpected archive member')
            seen.add(name)
            data = src.extractfile(item).read()
            require(len(data) == item.size, 'Truncated input')
            if name == 'index.html':
                data = inject(data, config)
            if name.endswith('.html'):
                require(b'<!doctype html>' in data and b'rel="canonical"' in data
                        and b'Linus Torvalds' in data, 'Missing publication metadata')
            path = dest / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open('xb') as page:
                page.write(data)
    require(FIXED <= seen and len(seen - FIXED) == 199, 'Incomplete website')
    dest.chmod(0o755)


class Origin(HTTPSConnection):
    def connect(self):
        sock = socket.create_connection(('127.0.0.1', 443), timeout=5)
        self.sock = self._context.wrap_socket(sock, server_hostname=self.host)


def smoke(path):
    for url, name, status in [('/', 'index.html', 200), ('/sitemap.xml', 'sitemap.xml', 200),
                              ('/search.json', 'search.json', 200),
                              ('/commands/wrkactjob/', 'commands/wrkactjob/index.html', 200),
                              ('/not-in-this-library', '404.html', 404)]:
        connection = Origin(HOST)
        try:
            connection.request('GET', url)
            reply = connection.getresponse()
            require(reply.status == status and reply.read() == (path / name).read_bytes(), 'Origin check failed')
        finally:
            connection.close()


def swap(name, version):
    require(re.fullmatch(r'releases/(?:maintenance|[a-f0-9]{40}-[0-9]+-[0-9]+)', version)
            and (ROOT / version / 'index.html').is_file(), 'Unknown release')
    temp = ROOT / ('.' + name)
    temp.unlink(missing_ok=True)
    temp.symlink_to(version)
    temp.replace(ROOT / name)


def activate(version, check):
    old = os.readlink(ROOT / 'current')
    swap('current', version)
    try:
        check(ROOT / version)
        swap('previous', old)
    except Exception:
        swap('current', old)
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
    try:
        activate(version, check)
    except Exception:
        shutil.rmtree(ROOT / version)
        raise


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
