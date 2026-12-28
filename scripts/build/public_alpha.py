#!/usr/bin/env python3
"""Stage the public Waimanu Linux® distribution from an independently verified preview."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from urllib.parse import quote
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/build'))
sys.path.insert(0, str(ROOT / 'scripts/ci'))
from channels import ALIASES, parse_tag
import build_ptf_server
import container_security
import distribution_notices
import recovery_tools
import private_preview as preview
from media_inventory import digest, require
from release_version import public_tag
from workday_review import PROFILES, evidence_file, record_snapshot, validate_candidate

REPOSITORY = 'maese-com-ar/linux400'
DOCKER = 'acastiglia/linux400'
SHA = r'[0-9a-f]{64}'
MAX_ASSET = 2_000_000_000


def iso(version, profile):
    return f'linux400-{version}-{profile}-x86_64.iso'


def checksums(folder, version):
    expected = {'candidate.json', 'verification.json', 'compose.yaml', 'README.md', 'index.html',
                'operator-review.html', 'verify_terminal_archive.py', 'waimanu-linux.svg',
                f'linux400-{version}-ssh-amd64.docker.tar.gz',
                *(iso(version, profile) for profile in PROFILES),
                *(f'components-{profile}.json' for profile in PROFILES)}
    with evidence_file(folder / 'SHA256SUMS') as stream:
        raw = stream.read(16385)
    require(len(raw) <= 16384 and raw.endswith(b'\n'), 'Invalid preview checksum file')
    result = {}
    for row in raw[:-1].decode('ascii').split('\n'):
        entry = re.fullmatch(rf'({SHA})  ([A-Za-z0-9._+-]+)', row)
        require(entry and entry[2] in expected and entry[2] not in result, 'Unexpected preview checksum entry')
        result[entry[2]] = entry[1]
    require(set(result) == expected, 'Incomplete preview checksum file')
    return result


def inspect_preview(folder, commit, docker_digest, release_tag=None):
    base, version = preview.versions(ROOT)
    tag = public_tag(version, release_tag)
    require(re.fullmatch('sha256:' + SHA, docker_digest), 'Expected a pinned registry digest')
    sums = checksums(folder, version)

    def read(name):
        result, sha = record_snapshot(folder / name)
        require(sha == sums[name], f'Preview record changed: {name}')
        return result

    candidate = read('candidate.json')
    validate_candidate(candidate)
    require(candidate['source_commit'] == commit and candidate['version'] == version,
            'Preview revision or version mismatch')
    report = read('verification.json')
    require(report['maintenance_level'] == base and report['platform'] == 'linux/amd64',
            'Unexpected preview platform or runtime')
    components = {}
    recovery = {k: recovery_tools.PINS[k] for k in ('compiler', 'modules', 'binaries')}
    for profile in PROFILES:
        name = f'components-{profile}.json'
        info = read(name)
        require(info.get('recovery') == recovery, f'Unverified {profile} recovery executables')
        components[profile] = sums[name]
        require(info['profile'] == profile and info['source_commit'] == commit and info['version'] == version
                and info['runtime_version'] == base and info['iso_sha256'] == candidate['media_sha256'][profile]
                == sums[iso(version, profile)], f'Different {profile} media or source')
        checks = report['tests'][profile]
        require(all(checks[key] is True for key in ('console', 'offline_recovery', 'patch_cycle'))
                and checks['kernel_required'] is (profile == 'full') and checks['live']['login']
                and (profile == 'full' or checks['live']['postgres']), f'Incomplete {profile} checks')

    image = report['tests']['docker']
    container_security.review(image['scout'], image['image_id'])
    tags = [f'{DOCKER}:{label}' for label in (version, 'preview')]
    require(image['source_commit'] == commit and image['version'] == version
            and image['archive_sha256'] == sums[f'linux400-{version}-ssh-amd64.docker.tar.gz']
            and re.fullmatch('sha256:' + SHA, image['image_id']) and image['image_id'] != docker_digest
            and image['tags'] == tags and image['platform'] == 'linux/amd64'
            and {'ssh-80x24', 'ssh-132x27', 'signoff-isolation'} <= set(image['checks']),
            'Docker image does not match the verified preview')
    require(sums['compose.yaml'] == digest(ROOT / 'compose.yaml'), 'Unexpected Compose file')
    # The public schema is constructed explicitly. Never forward QA report fields.
    for name in ('README.md', 'index.html', 'operator-review.html', 'verify_terminal_archive.py', 'waimanu-linux.svg',
                 f'linux400-{version}-ssh-amd64.docker.tar.gz'):
        with evidence_file(folder / name) as stream:
            require(hashlib.file_digest(stream, 'sha256').hexdigest() == sums[name], f'Preview file changed: {name}')
    require(sums['waimanu-linux.svg'] == digest(ROOT / 'branding/waimanu-linux.svg'),
            'Preview must use the approved Waimanu Linux® distribution logo')
    if tag.startswith('v'):
        channel = parse_tag(tag).channel
        tags = [f'{DOCKER}:{label}' for label in (version, *ALIASES[channel])]
    docker = dict(repository=DOCKER, digest=docker_digest, image_id=image['image_id'],
                  platform='linux/amd64', tags=tags,
                  scout={k: image['scout'][k] for k in ('age_cves', 'report_sha256')})
    return dict(**candidate, release_tag=tag, maintenance_level=base,
                docker=docker, iso_recovery=recovery), components, sums


def tool_hashes(folder, medium):
    # Compare the station tools with the reproducible builder and actual guest.
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        work = Path(tmp)
        server = work / 'l400-ptf-server'
        build_ptf_server.build(server)
        squash = work / 'rootfs.squashfs'
        subprocess.run(['xorriso', '-osirrox', 'on', '-indev', medium, '-extract',
                        '/live/rootfs.squashfs', squash], check=True, timeout=180,
                       stdin=subprocess.DEVNULL, capture_output=True)
        validator = work / 'l400-ptf-create'
        with validator.open('xb') as output:
            subprocess.run(['unsquashfs', '-cat', squash, 'opt/l400/bin/l400-ptf-create'],
                           check=True, timeout=120, stdin=subprocess.DEVNULL, stdout=output)
        require(0 < validator.stat().st_size <= 64 * 1024**2, 'Invalid validator')
        return {p.name: digest(p) for p in (server, validator)}


def copy_asset(folder, source, expected):
    with evidence_file(source) as stream:
        require(os.fstat(stream.fileno()).st_size <= MAX_ASSET, 'Release asset too large')
        out = folder / source.name
        with out.open('xb') as target:
            while part := stream.read(1024 * 1024):
                require(target.tell() + len(part) <= MAX_ASSET, 'Release asset grew during staging')
                target.write(part)
    require(digest(out) == expected, f'Unexpected bytes in {source.name}')


def downloads(manifest):
    tag = quote(manifest['release_tag'], safe='')
    return f'https://github.com/{REPOSITORY}/releases/download/{tag}'


def readme(manifest):
    version = manifest['version']
    releases = f'https://github.com/{REPOSITORY}/releases'
    url = downloads(manifest)
    return f"""# Waimanu Linux® distribution {version}

<img src="waimanu-linux.svg" alt="Waimanu Linux® distribution logo" width="384">

The Linux/400 engineering project develops the Waimanu Linux® distribution.
It provides a multiuser green-screen terminal, typed objects, interactive
and batch jobs, print queues and PostgreSQL.

[Complete System Reference & Operating Guide](https://waimanu.maese.com.ar/)

## Try this release

- [Full ISO]({url}/{iso(version, 'full')}) includes kernel enforcement and ZFS.
- [Degraded ISO]({url}/{iso(version, 'degraded')}) includes runtime checks and a live database demo.
- [Docker Hub](https://hub.docker.com/r/{DOCKER}) provides the Degraded terminal over SSH.
  Download [Compose]({url}/compose.yaml) and follow the [SSH and installation guide]({url}/GUIDE.md).

Use a disposable x86_64 UEFI VM with Secure Boot disabled and a blank
virtual disk. Installation erases the selected disk. This release is intended
for evaluation. Command coverage is partial. Independent acceptance and
24-hour capacity testing remain outside this release.

## Verify and maintain

Compare the [checksums]({url}/SHA256SUMS) with the [manifest]({url}/manifest.json)
for this release. The SHA-256 of `SHA256SUMS` is
`{manifest['assets_sha256']['SHA256SUMS']}`.

This release includes installation media and maintenance tools.
Future signed PTFs use individual [release tags]({releases}) with numeric
base `{manifest['maintenance_level']}`. Follow the [PTF procedure]({url}/GUIDE.md)
before loading an update.

Original Linux/400 code uses the [Apache License 2.0](LICENSE).
Third-party components retain their own terms.
[Licenses and notices]({url}/linux400-{version}-notices.zip) ·
[Third-party sources]({url}/linux400-{version}-sources.zip)

Help equip the [SLS and DAX research lab](SPONSORSHIP.md) through
[GitHub Sponsors](https://github.com/sponsors/andrescastiglia) or
[Patreon](https://patreon.maese.com.ar).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
"""


def guide(manifest):
    return f"""# Waimanu Linux® distribution {manifest['version']} evaluation guide

## Verify downloads

Use the [technical library](https://waimanu.maese.com.ar/) for command syntax,
security, migration and disk recovery. The SSH container omits the ISO-only
recovery executables. Keep a verified rescue ISO with each encrypted backup.

Compare the [release manifest]({downloads(manifest)}/manifest.json)
with a trusted copy before checking the SHA-256 of `SHA256SUMS`. Save
the checksum file and the assets you need in a fresh directory. On a Linux host,
run `sha256sum --check --strict --ignore-missing SHA256SUMS`. Require an
`OK` line for each file you will use. Checksums identify content and do
not authenticate the publisher.

## Start a virtual machine

Use x86_64 UEFI with Secure Boot disabled. Attach only a blank disposable
disk and one ISO. Full includes ZFS and kernel enforcement. Degraded uses
runtime checks and offers a temporary PostgreSQL demo. In the boot menu,
choose **Live** for a temporary session. **Install** replaces the selected
disk and asks for a QSECOFR password. Eject the ISO before restarting from disk.

## Open the Docker terminal over SSH

Use a Linux x86_64 host with Docker Engine, Compose v2, OpenSSH and user
extended attributes. In the directory containing the verified `compose.yaml`,
create a fresh project with an unused name. Adapt the example account and
key paths. Supply a different Ed25519 public key for each operator before
the first start. Use one to ten lowercase letters or digits beginning with
a letter. Keep secret key files outside the project.

```sh
mkdir -m 700 keys
cp ~/.ssh/id_ed25519.pub keys/alice.pub
export COMPOSE_PROJECT_NAME=linux400-{manifest['version'].replace('.', '-')}
export L400_IMAGE={DOCKER}@{manifest['docker']['digest']}
docker compose pull
docker compose up -d --pull never --wait --wait-timeout 120
docker compose logs linux400 | grep 'SSH host key'
ssh -tt -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 -p 2222 alice@127.0.0.1
```

Match the SSH host fingerprint before accepting it. The listener binds to
loopback. SSH opens the interactive terminal directly. Remote commands and
file transfers are disabled. Type `WRKACTJOB` to view jobs. Press F4 for
parameters, F10 for additional fields, F11 for keywords and F12 to return.
Use `SIGNOFF` to end your job. Run `docker compose stop` to stop the
system and preserve all three volumes together.

## Fetch a signed PTF

Use a separate Linux x86_64 maintenance station with Python 3.11 or newer
and OpenSSL. Save the verified `l400-ptf-server` and `l400-ptf-create`
together. Obtain the exact patch ID, profile, origin, target, archive SHA-256
and trusted signing key fingerprint independently. Prepare an owner-only
policy file beginning with `L400-PTF-TRUST-V1`, followed by `allow`, one
space and the lowercase SHA-256 of the authorized key's DER SPKI on a
second line. Maintain revocations with `revoke` entries for retired keys.

The initial level is `{manifest['maintenance_level']}`. Wait for a separately
published, applicable PTF. The station downloads anonymously from
`{REPOSITORY}` using `ptf-ID-origin-target-profile-arch`. Set the
variables below to the verified values. Use a new destination under an
owner-only directory.

```sh
chmod 700 l400-ptf-server l400-ptf-create
./l400-ptf-server github-fetch --id "$ID" --origin "$ORIGIN" --target "$TARGET" \\
  --profile "$PROFILE" --arch x86_64 --sha256 "$ARCHIVE_SHA256" \\
  --trust-policy "$POLICY" --output "$DESTINATION"
```

Check the receipt and signer. Only transfer the verified `package.tar.gz`,
`signature` and `public.pem` to a separate ext4 volume labeled `L400PTF`.
Save a recovery image first. On trusted rescue media verify the signing
key against local policy before using `LODPTF` and `DSPPTF`. Downloading
a PTF never applies it. Disk maintenance requires an installed system.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
"""


def prepare(args):
    require(not os.path.lexists(args.output), 'Preserve the existing destination')
    destination = preview.directory(args.output.parent).resolve(strict=True) / args.output.name
    folder, tools, notices = (preview.directory(path).resolve(strict=True)
                              for path in (args.preview, args.tools, args.notices))
    require(not any(destination.is_relative_to(p) for p in (folder, tools, notices)), 'Separate input and output')
    manifest, components, sums = inspect_preview(folder, args.source_commit, args.docker_digest,
                                               args.release_tag)
    version = manifest['version']
    candidate = {k: manifest[k] for k in ('version', 'source_commit', 'media_sha256')}
    names = {f'linux400-{version}-{kind}.zip' for kind in ('notices', 'sources')}
    require({path.name for path in notices.iterdir()} == names, 'Unexpected distribution notice set')
    licenses = distribution_notices.verify(notices, candidate, components)
    require(set(licenses) == names, 'Unverified notices or source bundle')
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix='.linux400-alpha-') as tmp:
        stage = Path(tmp)
        repository, assets = stage / 'repository', stage / 'assets'
        repository.mkdir()
        assets.mkdir()
        for profile in PROFILES:
            name = iso(version, profile)
            copy_asset(assets, folder / name, sums[name])
        compose = (folder / 'compose.yaml').read_text()
        tagged = re.sub(r'(L400_IMAGE:-acastiglia/linux400:)[^}]+', r'\g<1>' + version, compose)
        preview.save(assets, 'compose.yaml', tagged)
        tool_pins = tool_hashes(stage, assets / iso(version, 'degraded'))
        for name in ('l400-ptf-server', 'l400-ptf-create'):
            copy_asset(assets, tools / name, tool_pins[name])
            (assets / name).chmod(0o700)
        for name in sorted(names):
            copy_asset(assets, notices / name, licenses[name])
        preview.save(assets, 'GUIDE.md', guide(manifest))
        hashes = {p.name: digest(p) for p in sorted(assets.iterdir())}
        preview.save(assets, 'SHA256SUMS', ''.join(f'{sha}  {name}\n' for name, sha in hashes.items()))
        hashes['SHA256SUMS'] = digest(assets / 'SHA256SUMS')
        manifest['assets_sha256'] = hashes
        preview.save(repository, 'manifest.json', manifest)
        preview.save(repository, 'README.md', readme(manifest))
        copy_asset(repository, assets / 'GUIDE.md', hashes['GUIDE.md'])
        copy_asset(repository, folder / 'waimanu-linux.svg', sums['waimanu-linux.svg'])
        (repository / '.github').mkdir()
        for name in ('.github/FUNDING.yml', 'SPONSORSHIP.md', 'LICENSE', 'NOTICE'):
            source = ROOT / name
            require(source.resolve(strict=True) == source, 'Unexpected repository file link')
            with evidence_file(source) as stream:
                content = stream.read(16385)
            require(0 < len(content) <= 16384, 'Invalid public repository document')
            with (repository / name).open('xb') as output:
                output.write(content)
        preview.publish(stage, destination)
    return hashes['SHA256SUMS']


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for name in ('preview', 'tools', 'notices', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    for name in ('source-commit', 'docker-digest'):
        parser.add_argument('--' + name, required=True)
    parser.add_argument('--release-tag', help='Exact Git tag for this label, including an optional -ga for GA')
    args = parser.parse_args()
    try:
        print(prepare(args), ' SHA256SUMS')
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        parser.error(f'Release staging rejected ({error})')


if __name__ == '__main__':
    main()
