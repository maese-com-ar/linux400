#!/usr/bin/env python3
"""Convert a verified Docker export to OCI and publish its exact manifest without a daemon."""
import argparse
import base64
from contextlib import contextmanager
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import zlib

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(SCRIPTS / 'build'), str(SCRIPTS / 'ci')]
import verify_terminal_archive as archive
from channels import ALIASES, IMAGE, parse_tag
from container_policy import inspect_layer
from verify_terminal_archive import OCI, blob, require

LIMIT = 2_000_000_000
REMOTE = 'docker://docker.io/' + IMAGE
LAYOUT = b'{"imageLayoutVersion":"1.0.0"}'


def encode(data):
    return json.dumps(data, sort_keys=True, separators=(',', ':')).encode('ascii')


def digest(stream):
    return 'sha256:' + hashlib.file_digest(stream, 'sha256').hexdigest()


@contextmanager
def source(path):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as stream:
        before = os.fstat(stream.fileno())
        require(stat.S_ISREG(before.st_mode) and 0 < before.st_size <= LIMIT, 'Invalid archive input')
        yield stream
        require(os.fstat(stream.fileno()).st_ctime_ns == before.st_ctime_ns, 'Archive changed')


def descriptor(path, kind):
    with path.open('rb') as stream:
        return dict(mediaType=OCI + kind, digest=digest(stream), size=path.stat().st_size)


def metadata(path):
    require(path.stat().st_size <= archive.META_LIMIT, 'Oversized metadata')
    return json.loads(path.read_bytes(), object_pairs_hook=archive.unique)


def manifest(config, layers):
    return encode(dict(schemaVersion=2, mediaType=OCI + 'manifest.v1+json', config=config, layers=layers))


def index(item, version):
    ref = dict(item, annotations={'org.opencontainers.image.ref.name': version})
    return encode(dict(schemaVersion=2, mediaType=OCI + 'index.v1+json', manifests=[ref]))


class LayerReader:
    """Account for all decompressed bytes, including the archive trailer."""
    def __init__(self, stream, budget):
        self.stream = stream
        self.budget = budget
        self.sha = hashlib.sha256()

    def read(self, size):
        data = self.stream.read(min(size, self.budget + 1))
        self.budget -= len(data)
        require(self.budget >= 0, 'Oversized image layers')
        self.sha.update(data)
        return data


def verify(root, version, commit, expected):
    """Check the entire OCI graph, including the compressed and uncompressed layer IDs."""
    path = root / blob(expected)
    doc = metadata(path)
    config = root / blob(doc['config']['digest'])
    layers = [root / blob(entry['digest']) for entry in doc['layers']]
    require(len(set(layers)) == len(layers) == 2, 'Expected two distinct image layers')
    files = {root / 'index.json', root / 'oci-layout', path, config, *layers}
    require({p for p in root.rglob('*') if p.is_file()} == files, 'Unexpected OCI files')
    item = descriptor(path, 'manifest.v1+json')
    require(item['digest'] == expected and (root / 'oci-layout').read_bytes() == LAYOUT
            and (root / 'index.json').read_bytes() == index(item, version), 'Wrong OCI layout or manifest')
    require(path.read_bytes() == manifest(descriptor(config, 'config.v1+json'),
                                          [descriptor(layer, 'layer.v1.tar+gzip') for layer in layers]),
            'Unexpected manifest or changed content')
    cfg = metadata(config)
    runtime = cfg['config']
    labels = runtime['Labels']
    require(cfg['os'] == 'linux' and cfg['architecture'] == 'amd64'
            and re.fullmatch('[0-9a-f]{40}', commit) and labels['org.opencontainers.image.revision'] == commit
            and labels['org.opencontainers.image.version'] == version
            and runtime['Entrypoint'] == archive.ENTRY and runtime['ExposedPorts'] == {'22/tcp': {}}
            and runtime['Healthcheck']['Test'], 'Unexpected image platform, identity or terminal')
    budget = archive.MAX_PAYLOAD
    ids = []
    for layer in layers:
        with gzip.open(layer, 'rb') as stream:
            reader = LayerReader(stream, budget)
            with tarfile.open(fileobj=reader, mode='r|', bufsize=256 * 1024) as contents:
                inspect_layer(contents)
                while tail := contents.fileobj.read(256 * 1024):
                    require(not tail.strip(b'\0'), 'Data after layer')
            ids.append('sha256:' + reader.sha.hexdigest())
            budget = reader.budget
    require(len(set(ids)) == 2 and cfg['rootfs']['type'] == 'layers'
            and cfg['rootfs']['diff_ids'] == ids, 'Wrong uncompressed layer IDs')


def prepare(source_path, version, commit, output):
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        root = Path(tmp) / 'image'
        (root / 'blobs/sha256').mkdir(parents=True)
        with source(source_path) as stream:
            with gzip.GzipFile(fileobj=stream) as data:
                sizes, records = archive.scan(data)
            docker, = json.loads(records['manifest.json'], object_pairs_hook=archive.unique)
            image = 'sha256:' + docker['Config'].removeprefix('blobs/sha256/')
            info = archive.check(sizes, records, image, commit, version)
            config = root / blob(image)
            config.write_bytes(records[blob(image)])
            order = [blob(layer) for layer in info['layers']]
            packed = {}
            stream.seek(0)
            with tarfile.open(fileobj=stream, mode='r|gz', bufsize=256 * 1024) as outer:
                for entry in outer:
                    if entry.name not in order:
                        continue
                    part = Path(tmp) / 'layer'
                    with outer.extractfile(entry) as raw, part.open('xb') as dst:
                        with gzip.GzipFile(filename='', mode='wb', fileobj=dst, compresslevel=6, mtime=0) as out:
                            shutil.copyfileobj(raw, out, 1024 * 1024)
                    layer = descriptor(part, 'layer.v1.tar+gzip')
                    part.rename(root / blob(layer['digest']))
                    packed[entry.name] = layer
        data = manifest(descriptor(config, 'config.v1+json'), [packed[name] for name in order])
        identity = digest(io.BytesIO(data))
        path = root / blob(identity)
        path.write_bytes(data)
        (root / 'oci-layout').write_bytes(LAYOUT)
        (root / 'index.json').write_bytes(index(descriptor(path, 'manifest.v1+json'), version))
        verify(root, version, commit, identity)
        staged = Path(tmp) / 'image.tar'
        with tarfile.open(staged, mode='x:', format=tarfile.USTAR_FORMAT) as target:
            for file in sorted(root.rglob('*')):
                if file.is_file():
                    entry = tarfile.TarInfo(file.relative_to(root).as_posix())
                    entry.size = file.stat().st_size
                    with file.open('rb') as src:
                        target.addfile(entry, src)
        require(staged.stat().st_size <= LIMIT, 'OCI archive exceeds the asset limit')
        os.link(staged, output)
        return identity


def unpack(path, root):
    # Never let a release artifact supply filesystem metadata or symlinks to skopeo.
    (root / 'blobs/sha256').mkdir(parents=True)
    with source(path) as stream, tarfile.open(fileobj=stream, mode='r|') as outer:
        for number, entry in enumerate(outer, 1):
            # Two layout headers, the manifest, the config and two layers.
            require(number <= 6, 'Unexpected OCI payload')
            header = entry.name in ('index.json', 'oci-layout')
            require(entry.isreg() and not entry.sparse and entry.size > 0 and
                    ((header and entry.size <= archive.META_LIMIT)
                     or re.fullmatch('blobs/sha256/' + archive.SHA, entry.name)), 'Invalid OCI entry')
            with outer.extractfile(entry) as src, (root / entry.name).open('xb') as dst:
                shutil.copyfileobj(src, dst, 1024 * 1024)
        tail = outer.fileobj.read(10241)
        require(512 <= len(tail) <= 10240 and not len(tail) % 512 and not any(tail), 'Invalid OCI trailer')


def publish(root, version, identity, tag):
    username, token = (os.environ.get(name, '') for name in ('DOCKERHUB_USERNAME', 'DOCKERHUB_TOKEN'))
    require(re.fullmatch('[A-Za-z0-9_.-]{1,100}', username) and re.fullmatch('[!-~]{1,4096}', token),
            'Missing or invalid Docker Hub credentials')
    auth = base64.b64encode(f'{username}:{token}'.encode('ascii')).decode('ascii')
    with os.fdopen(os.memfd_create('registry'), 'wb') as credentials:
        os.fchmod(credentials.fileno(), 0o600)
        credentials.write(encode({'auths': {'docker.io': {'auth': auth}}}))
        credentials.flush()

        def skopeo(operation, *args):
            fd = credentials.fileno()
            result = subprocess.run(['skopeo', '--override-arch=amd64', '--override-os=linux', operation,
                                     '--authfile', f'/proc/self/fd/{fd}', *args],
                                    env={'PATH': '/opt/waimanu-channel:/usr/bin:/bin', 'HOME': str(root.parent)},
                                    pass_fds=(fd,), stdin=subprocess.DEVNULL,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=1800)
            require(result.returncode == 0, f'skopeo {operation} failed')
            return result.stdout

        target = REMOTE + ':' + tag

        def inspect():
            return digest(io.BytesIO(skopeo('inspect', '--tls-verify=true', '--raw', target)))

        tags = json.loads(skopeo('list-tags', '--tls-verify=true', REMOTE), object_pairs_hook=archive.unique)
        require(tags['Repository'] == 'docker.io/' + IMAGE and isinstance(tags['Tags'], list)
                and all(isinstance(name, str) for name in tags['Tags']), 'Invalid registry listing')
        if tag in tags['Tags']:
            if inspect() == identity:
                return
            require(tag != version, 'Refusing to overwrite a numbered tag')
        skopeo('copy', '--dest-tls-verify=true', '--preserve-digests', 'oci:' + str(root) + ':' + version, target)
        require(inspect() == identity, 'Docker Hub manifest differs after upload')


def push(path, version, commit, identity, tag):
    release = parse_tag('v' + version)
    require(release.version == version and tag in (version, *ALIASES[release.channel]), 'Wrong release tag')
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / 'image'
        unpack(path, root)
        verify(root, version, commit, identity)
        publish(root, version, identity, tag)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='action', required=True)
    for name in ('prepare', 'push'):
        command = commands.add_parser(name)
        command.add_argument('archive', type=Path)
        command.add_argument('version')
        command.add_argument('commit')
        if name == 'prepare':
            command.add_argument('output', type=Path)
        else:
            command.add_argument('digest')
            command.add_argument('tag')
    args = parser.parse_args()
    try:
        if args.action == 'prepare':
            print(prepare(args.archive, args.version, args.commit, args.output))
        else:
            push(args.archive, args.version, args.commit, args.digest, args.tag)
    except (ValueError, KeyError, OSError, EOFError, AttributeError, TypeError, tarfile.TarError,
            zlib.error, subprocess.SubprocessError) as error:
        parser.error(str(error) if type(error) is ValueError else
                     f'Invalid image or operation ({type(error).__name__})')


if __name__ == '__main__':
    main()
