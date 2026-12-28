#!/usr/bin/env python3
"""Check an offline Docker terminal export against independently recorded identities.

This verifies the specific uncompressed-layer format produced by our Docker
builder. It never extracts a filesystem, starts a daemon or imports a tag.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import tarfile
import zlib


REPOSITORY = 'acastiglia/linux400'
ENTRY = ['/usr/bin/python3', '-IB', '/opt/l400/container/l400_container_terminal.py']
SHA = r'[0-9a-f]{64}'
HEADERS = {'oci-layout', 'index.json', 'manifest.json', 'repositories'}
OCI = 'application/vnd.oci.image.'
META_LIMIT = 256 * 1024
MAX_PAYLOAD = 4 * 1024**3


def require(value, message):
    if not value:
        raise ValueError(message)


def unique(items):
    result = dict(items)
    require(len(items) == len(result), 'Duplicate JSON field')
    return result


def blob(identity):
    require(re.fullmatch('sha256:' + SHA, identity), 'Expected a SHA-256 image or layer ID')
    return 'blobs/sha256/' + identity[7:]


def scan(stream):
    """Keep only short metadata records. Hash layer contents in archive order."""
    sizes, records = {}, {}
    seen = set()
    total = 0
    with tarfile.open(fileobj=stream, mode='r|', bufsize=256 * 1024) as archive:
        for entry in archive:
            name = entry.name
            require(len(seen) < 64 and name not in seen, 'Unexpected or duplicate archive entry')
            seen.add(name)
            if entry.isdir() and name in {'blobs', 'blobs/sha256'}:
                continue
            require(entry.isreg() and not entry.sparse and entry.size > 0, 'Expected a regular payload')
            require(name in HEADERS or re.fullmatch('blobs/sha256/' + SHA, name), 'Unexpected archive path')
            total += entry.size
            require(total <= MAX_PAYLOAD, 'Payload exceeds the preview limit')
            sizes[name] = entry.size
            with archive.extractfile(entry) as src:
                if entry.size <= META_LIMIT:
                    records[name] = src.read()
                    digest = hashlib.sha256(records[name]).hexdigest()
                else:
                    digest = hashlib.file_digest(src, 'sha256').hexdigest()
            if name not in HEADERS:
                require(name == 'blobs/sha256/' + digest, 'Blob contents differ from their digest')
        # Read the stream buffer as well as the underlying gzip trailer.
        tail = archive.fileobj.read(10241)
        require(512 <= len(tail) <= 10240 and not len(tail) % 512 and not any(tail),
                'Unexpected data after the Docker archive')
    return sizes, records


def check(sizes, records, image_id, revision, version):
    def decode(path):
        require(path in records, 'Missing or oversized metadata ' + path)
        return json.loads(records[path].decode('utf-8'), object_pairs_hook=unique)

    def descriptor(item, kind):
        name = blob(item['digest'])
        require(item['mediaType'] == OCI + kind and name in sizes and sizes[name] == item['size'],
                'Invalid image descriptor')
        return name

    require(re.fullmatch('[0-9a-f]{40}', revision), 'Expected a Git revision')
    # The offline checker is distributed as a standalone file.
    number = r'(?:0|[1-9][0-9]{0,5})'
    label = rf'{number}\.{number}\.{number}(?:-(?:alpha|alfa|beta|rc)\.[1-9][0-9]*)?'
    require(len(version) <= 63 and re.fullmatch(label, version), 'Expected a distribution label')
    tags = sorted(f'{REPOSITORY}:{tag}' for tag in (version, 'preview'))
    config_path = blob(image_id)
    config = decode(config_path)
    runtime = config['config']
    labels = runtime['Labels']
    require(config['os'] == 'linux' and config['architecture'] == 'amd64'
            and labels['org.opencontainers.image.revision'] == revision
            and labels['org.opencontainers.image.version'] == version,
            'Wrong platform, source revision or version')
    require(runtime['Entrypoint'] == ENTRY and runtime['ExposedPorts'] == {'22/tcp': {}}
            and runtime.get('Healthcheck', {}).get('Test'), 'Expected the SSH terminal')
    layers = config['rootfs']['diff_ids']
    paths = list(map(blob, layers))
    require(config['rootfs']['type'] == 'layers' and len(layers) == len(set(layers)) == 2
            and all(path in sizes for path in paths), 'Missing or duplicate filesystem layer')

    docker, = decode('manifest.json')
    require(docker['Config'] == config_path and sorted(docker['RepoTags']) == tags
            and docker['Layers'] == paths, 'Different Docker image, tags or layers')
    for key, item in docker.get('LayerSources', {}).items():
        require(key in layers and descriptor(item, 'layer.v1.tar') == blob(key), 'Foreign layer source')
    require(decode('repositories') == {REPOSITORY: {v: layers[-1][7:] for v in (version, 'preview')}},
            'Different repository tags')
    require(decode('oci-layout') == {'imageLayoutVersion': '1.0.0'}, 'Unexpected OCI layout')
    index = decode('index.json')
    require(index['schemaVersion'] == 2 and index['mediaType'] == OCI + 'index.v1+json', 'Invalid OCI index')
    names = []
    manifests = set()
    for item in index['manifests']:
        path = descriptor(item, 'manifest.v1+json')
        manifests.add(path)
        ann = item['annotations']
        tag = ann['org.opencontainers.image.ref.name']
        name = f'{REPOSITORY}:{tag}'
        require(ann['io.containerd.image.name'] == 'docker.io/' + name, 'Different OCI reference')
        names.append(name)
    require(sorted(names) == tags and len(manifests) == 1, 'OCI aliases must identify the same manifest')
    manifest = decode(next(iter(manifests)))
    require(manifest['schemaVersion'] == 2 and manifest['mediaType'] == OCI + 'manifest.v1+json'
            and descriptor(manifest['config'], 'config.v1+json') == config_path
            and [descriptor(layer, 'layer.v1.tar') for layer in manifest['layers']] == paths,
            'OCI manifest does not match Docker image')
    # Docker Engine may also retain small legacy per-layer image records.
    remaining = sizes.keys() - HEADERS - {config_path, *paths} - manifests
    require(len(remaining) <= len(layers), 'Unexpected image payload')
    for path in remaining:
        record = decode(path)
        require(re.fullmatch(SHA, record['id']) and 'container_config' in record and 'rootfs' not in record,
                'Unexpected extra metadata')
    return dict(image_id=image_id, platform='linux/amd64', source_commit=revision, version=version,
                tags=tags, layers=layers)


def verify(path, archive_sha256, image_id, revision, version):
    require(re.fullmatch(SHA, archive_sha256), 'Expected the archive SHA-256')
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as src:
        before = os.fstat(src.fileno())
        require(stat.S_ISREG(before.st_mode) and 0 < before.st_size <= MAX_PAYLOAD, 'Expected an archive file')
        require(hashlib.file_digest(src, 'sha256').hexdigest() == archive_sha256, 'Archive SHA-256 differs')
        src.seek(0)
        with gzip.GzipFile(fileobj=src) as stream:
            sizes, records = scan(stream)
        require(os.fstat(src.fileno()).st_ctime_ns == before.st_ctime_ns, 'Archive changed during review')
    return dict(check(sizes, records, image_id, revision, version), archive_sha256=archive_sha256)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--archive', type=Path, required=True)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--image-id', required=True)
    parser.add_argument('--source-commit', required=True)
    parser.add_argument('--version', required=True)
    args = parser.parse_args()
    try:
        result = verify(args.archive, args.sha256, args.image_id, args.source_commit, args.version)
    except (KeyError, TypeError, ValueError, AttributeError, EOFError, OSError, tarfile.TarError, zlib.error) as error:
        parser.error(f'Terminal archive rejected ({error})')
    print(json.dumps(result, sort_keys=True))


if __name__ == '__main__':
    main()
