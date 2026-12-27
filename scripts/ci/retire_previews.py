"""Verify a public replacement and make a private, recoverable backup of older previews.

Run locally, never in a workflow. Reuse the same dedicated directory with --apply
only after reviewing the plan. Interrupted deletions resume from the same evidence.
"""
import argparse
import base64
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from urllib.error import HTTPError
from urllib.parse import quote, urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[1] / 'web')]
from channels import IMAGE, OWNER, REPO, REPO_ID, parse_tag
from oracle.publish import validate_versions

HUB = 'https://hub.docker.com/v2'
REMOTE = 'docker://docker.io/' + IMAGE
LIBRARY = 'https://waimanu.maese.com.ar/versions.json'
ALIASES = {'alfa': ('alfa', 'preview'), 'beta': ('beta',), 'ga': ('latest',)}
HASH = r'sha256:[0-9a-f]{64}'
SHA = r'[0-9a-f]{40}'
LIMIT = 2_000_000_000
META = 8 * 1024**2


def require(ok, error):
    if not ok:
        raise ValueError(error)


def encode(data):
    return (json.dumps(data, indent=2, sort_keys=True) + '\n').encode()


class OnlyAssets(HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, msg, headers, url):
        target = urlsplit(url)
        require(request.get_method() == 'GET' and urlsplit(request.full_url).netloc == 'github.com'
                and target.scheme == 'https' and target.netloc in
                ('release-assets.githubusercontent.com', 'objects.githubusercontent.com'),
                'Unexpected redirect')
        return super().redirect_request(request, fp, code, msg, headers, url)


def request(url, *, data=None, method='GET', token=None, optional=False):
    headers = {'Accept': 'application/json', 'Cache-Control': 'no-cache'}
    if data is not None:
        headers['Content-Type'] = 'application/json'
    if token:
        headers['Authorization'] = 'Bearer ' + token
    req = Request(url, data=data, headers=headers, method=method)
    try:
        with build_opener(OnlyAssets).open(req, timeout=60) as response:
            require(response.status == (204 if method == 'DELETE' else 200), 'Unexpected HTTP response')
            raw = response.read(META + 1)
            require(len(raw) <= META, 'Oversized metadata')
            if method != 'DELETE':
                value = json.loads(raw)
                require(value is not None, 'Missing response metadata')
                return value
    except HTTPError as exc:
        if optional and exc.code == 404:
            return None
        raise


def api(repo, path, optional=False):
    require(repo == REPO, 'Unexpected repository')
    return request(f'https://api.github.com/repos/{REPO}{path}', optional=optional)


def coordinate(repo, tag):
    require(repo == REPO, 'Unexpected repository')
    release = parse_tag(tag)
    return release, release.version


def expected_assets(version):
    names = {'GUIDE.md', 'SHA256SUMS', 'compose.yaml', 'l400-ptf-server', 'l400-ptf-create',
             *(f'linux400-{version}-{part}' for part in
               ('notices.zip', 'sources.zip', 'degraded-x86_64.iso', 'full-x86_64.iso'))}
    return names | {'site.tar', 'manifest.json'}


def identity(repo, release):
    tag = release['tag_name']
    kind, version = coordinate(repo, tag)
    rid = release['id']
    require(type(rid) is int and rid > 0
            and release['prerelease'] is (kind.channel != 'ga') and release['draft'] is False
            and release['published_at'], 'Unrecognized release identity')
    assets = {}
    for asset in release['assets']:
        name = asset['name']
        require(name not in assets and asset['state'] == 'uploaded' and type(asset['id']) is int
                and 0 < asset['size'] <= LIMIT and re.fullmatch(HASH, asset['digest']),
                'Invalid asset identity')
        url = asset['browser_download_url']
        require(url in {f"https://github.com/{repo}/releases/download/{label}/{name}"
                        for label in (tag, quote(tag, safe=''))}, 'Unexpected release download URL')
        assets[name] = dict(id=asset['id'], size=asset['size'], digest=asset['digest'], url=url)
    require(set(assets) == expected_assets(version), 'Unexpected release inventory')
    return dict(repo=repo, tag=tag, version=version, id=rid, assets=assets,
                published=release['published_at'], body=hashlib.sha256(encode(release['body'])).hexdigest())


def candidates(replacement):
    page = 1
    while True:
        entries = api(REPO, f'/releases?per_page=100&page={page}')
        require(isinstance(entries, list), 'Invalid release inventory')
        for item in entries:
            tag = item['tag_name']
            if item['draft'] or not item['prerelease'] or tag == replacement.tag:
                continue
            try:
                old = parse_tag(tag)
            except ValueError:
                continue  # PTFs and unrelated releases have their own tag conventions.
            if old.channel == 'ga' or old.channel != replacement.channel:
                continue
            require(old.order < replacement.order, 'Newer or conflicting preview already published')
            yield identity(REPO, item)
        if len(entries) < 100:
            return
        page += 1


def ref_sha(info):
    ref = api(info['repo'], '/git/ref/tags/' + quote(info['tag'], safe='/'), optional=True)
    if ref is None:
        return None
    obj = ref['object']
    require(ref['ref'] == 'refs/tags/' + info['tag'] and obj['type'] == 'tag'
            and re.fullmatch(SHA, obj['sha']), 'Unexpected tag reference')
    return obj['sha']


def annotated(info):
    ref = ref_sha(info)
    require(ref, 'Missing or changed release tag')
    tag = api(info['repo'], '/git/tags/' + ref)
    require(tag['sha'] == ref and tag['tag'] == info['tag'] and tag['object']['type'] == 'commit'
            and re.fullmatch(SHA, tag['object']['sha']), 'Invalid tag object')
    require(tag['verification']['verified'] is True, 'Unverified source tag')
    return tag


def download(info, folder):
    for name, pin in info['assets'].items():
        digest = hashlib.sha256()
        size = 0
        with build_opener(OnlyAssets).open(pin['url'], timeout=120) as remote, (folder / name).open('xb') as target:
            require(remote.status == 200, 'Incomplete public download')
            while chunk := remote.read(1024 * 1024):
                size += len(chunk)
                require(size <= pin['size'], 'Oversized public download')
                digest.update(chunk)
                target.write(chunk)
        require(size == pin['size'] and 'sha256:' + digest.hexdigest() == pin['digest'],
                'Download digest mismatch for ' + name)


def manifest(info, assets, source):
    path = assets / 'manifest.json'
    require(path.stat().st_size <= META and (assets / 'SHA256SUMS').stat().st_size <= META, 'Oversized manifest')
    data = json.loads(path.read_bytes())
    checks = {name: pin['digest'][7:] for name, pin in info['assets'].items()
              if name not in ('manifest.json', 'site.tar')}
    sums = (assets / 'SHA256SUMS').read_text().splitlines()
    image = data['docker']
    require(data['release_tag'] == info['tag'] and data['version'] == info['version']
            and re.fullmatch(SHA, data['source_commit']) and data['source_commit'] == source
            and data['assets_sha256'] == checks and image['repository'] == IMAGE
            and re.fullmatch(HASH, image['digest']) and image['scout']['age_cves'] == 0
            and sorted(sums) == sorted(f'{value}  {name}' for name, value in checks.items() if name != 'SHA256SUMS'),
            'Manifest, image or checksums mismatch')
    return image['digest']


def external(command, directory):
    env = dict(PATH=os.environ['PATH'], HOME=str(directory), GIT_CONFIG_NOSYSTEM='1',
               GIT_TERMINAL_PROMPT='0', GIT_CONFIG_GLOBAL=os.devnull, XDG_RUNTIME_DIR=str(directory))
    return subprocess.check_output(command, cwd=directory, env=env, stdin=subprocess.DEVNULL,
                                   stderr=subprocess.DEVNULL, timeout=3600)


def git_bundle(folder, info, tag):
    name = 'refs/tags/' + info['tag']
    bundle = folder / 'tag.bundle'
    with tempfile.TemporaryDirectory() as tmp:
        def git(repo, *args):
            return external(['git', '--git-dir=' + str(Path(tmp) / repo), *args], tmp)

        for repo in ('source', 'restore'):
            git(repo, 'init', '--bare', '--quiet')
        git('source', 'fetch', '--no-tags', f'https://github.com/{REPO}.git', f'{name}:{name}')
        git('source', 'bundle', 'create', str(bundle), name)
        git('restore', 'bundle', 'verify', str(bundle))
        git('restore', 'fetch', '--no-tags', str(bundle), f'{name}:{name}')
        git('restore', 'fsck', '--full', '--strict')
        require(git('restore', 'rev-parse', name, name + '^{}').decode().splitlines()
                == [tag['sha'], tag['object']['sha']], 'Restored tag differs from public tag')


def skopeo(*args):
    with tempfile.TemporaryDirectory() as tmp:
        return external(['skopeo', *args], tmp)


def image_digest(version):
    raw = skopeo('inspect', '--raw', '--no-creds', '--tls-verify=true', REMOTE + ':' + version)
    return 'sha256:' + hashlib.sha256(raw).hexdigest()


def save_image(folder, digest):
    target = 'dir:' + str(folder / 'image')
    skopeo('copy', '--all', '--src-no-creds', '--src-tls-verify=true', '--preserve-digests',
           REMOTE + '@' + digest, target)
    with tempfile.TemporaryDirectory() as tmp:
        restored = 'dir:' + str(Path(tmp) / 'restored')
        skopeo('copy', '--all', '--preserve-digests', target, restored)
        raw = skopeo('inspect', '--raw', restored)
        require('sha256:' + hashlib.sha256(raw).hexdigest() == digest, 'Restored image differs')


def live(current, release):
    info = current['info']
    require(identity(REPO, api(REPO, '/releases/' + str(info['id']))) == info
            and ref_sha(info) == current['ref'], 'Replacement changed')
    require(all(image_digest(label) == current['digest'] for label in (release.version, *ALIASES[release.channel])),
            'Public Docker aliases or version mismatch')
    catalog = validate_versions(request(LIBRARY))
    require(catalog.get(release.canonical) == info['assets']['site.tar']['digest'][7:],
            'Live library has not published this exact edition')


def replacement(release, sha):
    repo = api(REPO, '')
    require(repo['id'] == REPO_ID and repo['full_name'] == REPO and not repo['private'], 'Wrong source repository')
    info = identity(REPO, api(REPO, '/releases/tags/' + release.tag))
    tag = annotated(info)
    require(info['tag'] == release.tag and tag['object']['sha'] == sha, 'Wrong replacement tag or commit')
    with tempfile.TemporaryDirectory() as tmp:
        download(info, Path(tmp))
        digest = manifest(info, Path(tmp), sha)
    result = dict(info=info, ref=tag['sha'], source=sha, digest=digest)
    live(result, release)
    return result


def snapshot(folder, info):
    folder.mkdir()
    release = api(info['repo'], '/releases/' + str(info['id']))
    require(identity(info['repo'], release) == info, 'Preview changed before backup')
    tag = annotated(info)
    (folder / 'release.json').write_bytes(encode(release))
    (folder / 'tag.json').write_bytes(encode(tag))
    git_bundle(folder, info, tag)
    assets = folder / 'assets'
    assets.mkdir()
    download(info, assets)
    digest = manifest(info, assets, tag['object']['sha'])
    require(image_digest(info['version']) == digest, 'Old numbered image changed')
    save_image(folder, digest)
    return dict(info=info, ref=tag['sha'], digest=digest)


def inventory(folder):
    result = {}
    for path in folder.rglob('*'):
        require(not path.is_symlink() and (path.is_file() or path.is_dir()), 'Unsafe backup file')
        if path.is_file():
            with path.open('rb') as stream:
                result[path.relative_to(folder).as_posix()] = hashlib.file_digest(stream, 'sha256').hexdigest()
    return result


def backup(root, current, targets):
    fixed = root / 'verified'
    if not fixed.exists():
        require(not any(root.iterdir()), 'Use an empty dedicated backup directory')
        with tempfile.TemporaryDirectory(dir=root) as stage:
            folder = Path(stage)
            evidence = folder / 'evidence'
            evidence.mkdir()
            records = [snapshot(evidence / info['version'], info) for info in targets]
            plan = dict(replacement=current, targets=records)
            (evidence / 'plan.json').write_bytes(encode(plan))
            (folder / 'hashes.json').write_bytes(encode(inventory(evidence)))
            folder.rename(fixed)
    evidence = fixed / 'evidence'
    require(not fixed.is_symlink() and not evidence.is_symlink()
            and inventory(evidence) == json.loads((fixed / 'hashes.json').read_bytes()), 'Invalid backup hashes')
    plan = json.loads((evidence / 'plan.json').read_bytes())
    require(plan['replacement'] == current, 'Backup belongs to a different replacement')
    for record in plan['targets']:
        info = record['info']
        _, version = coordinate(info['repo'], info['tag'])
        require(info['version'] == version, 'Invalid recovery version')
        folder = evidence / version
        require(identity(info['repo'], json.loads((folder / 'release.json').read_bytes())) == info
                and json.loads((folder / 'tag.json').read_bytes())['sha'] == record['ref']
                and (folder / 'tag.bundle').is_file() and (folder / 'image').is_dir()
                and current['digest'] != record['digest'], 'Invalid recovery record')
    require(all(any(record['info'] == item for record in plan['targets']) for item in targets),
            'A different preview is now present')
    return plan['targets']


def gh(resource, *args):
    env = {name: os.environ[name] for name in ('PATH', 'HOME', 'GH_TOKEN', 'GITHUB_TOKEN', 'GH_CONFIG_DIR')
           if name in os.environ}
    return subprocess.check_output(['gh', 'api', '--hostname', 'github.com', resource, *args], env=env,
                                   stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)


def hub_access():
    # Only read Docker credentials when explicitly applying a verified plan.
    secret = os.environ.get('DOCKERHUB_TOKEN')
    account = IMAGE.split('/')[0]
    if not secret:
        config = Path(os.environ.get('DOCKER_CONFIG', Path.home() / '.docker')) / 'config.json'
        data = json.loads(config.read_bytes())
        require(not data.get('credsStore') and not data.get('credHelpers'),
                'Supply DOCKERHUB_TOKEN when using a credential helper')
        for host in ('https://index.docker.io/v1/', 'docker.io', 'registry-1.docker.io'):
            auth = data.get('auths', {}).get(host, {}).get('auth')
            if auth:
                user, _, secret = base64.b64decode(auth, validate=True).decode().partition(':')
                require(user == account, 'Unexpected Docker account')
                break
    require(secret and re.fullmatch('[!-~]{1,4096}', secret), 'Supply DOCKERHUB_TOKEN')
    reply = request(HUB + '/auth/token', method='POST', data=encode(dict(identifier=account, secret=secret)))
    require(isinstance(reply.get('access_token'), str) and reply['access_token'], 'Hub login failed')
    return reply['access_token']


def present(record, action):
    info = record['info']
    if action == 'release':
        release = api(info['repo'], '/releases/' + str(info['id']), optional=True)
        if release is None:
            return False
        require(identity(info['repo'], release) == info, 'Release changed')
    elif action == 'tag':
        ref = ref_sha(info)
        if ref is None:
            return False
        require(ref == record['ref'], 'Tag moved')
    else:
        listing = json.loads(skopeo('list-tags', '--no-creds', '--tls-verify=true', REMOTE))
        require(listing['Repository'] == 'docker.io/' + IMAGE and isinstance(listing['Tags'], list)
                and listing['Tags'], 'Invalid registry listing')
        if info['version'] not in listing['Tags']:
            return False
        require(image_digest(info['version']) == record['digest'], 'Old numbered image moved')
    return True


def remove(info, action, token):
    if action == 'image':
        namespace, repository = IMAGE.split('/')
        path = f"/namespaces/{namespace}/repositories/{repository}/tags/{info['version']}"
        request(HUB + path, method='DELETE', token=token)
    else:
        suffix = 'releases/' + str(info['id']) if action == 'release' else 'git/refs/tags/' + info['tag']
        gh(f'repos/{REPO}/{suffix}', '--method', 'DELETE')


def checkpoint(root, status):
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        path = Path(tmp) / 'status'
        with path.open('xb') as output:
            output.write(encode(status))
            output.flush()
            os.fsync(output.fileno())
        path.replace(root / 'status.json')


def retire(root, current, release, records, apply):
    status_file = root / 'status.json'
    require(not status_file.is_symlink(), 'Invalid journal')
    status = json.loads(status_file.read_bytes()) if status_file.exists() else {}
    actions = []
    for record in records:
        info = record['info']
        old, version = coordinate(info['repo'], info['tag'])
        require(old.channel == release.channel != 'ga' and old.order < release.order
                and version == info['version'], 'Refusing unrelated or non-preview target')
        for action in ('release', 'tag', 'image'):
            key = f'{version}/{action}'
            state = status.get(key)
            exists = present(record, action)
            require((state is None and exists) or state == 'started' or (state == 'done' and not exists),
                    'Unexpected state for ' + key)
            if state != 'done':
                actions.append((record, action, key))
                print(f"{'Pending' if apply else 'Would retire'} {info['repo']} {key}")
    if not apply or not actions:
        return
    require(all(any(record['info'] == item for record in records) for item in candidates(release)),
            'Release inventory changed during verification')
    require(json.loads(gh('user'))['login'] == OWNER, 'Unexpected GitHub operator')
    require(json.loads(gh('repos/' + REPO))['permissions']['push'] is True, 'Missing repository write permission')
    token = hub_access()
    for record, action, key in actions:
        live(current, release)
        info = record['info']
        if action == 'release':
            require(present(record, 'tag') and present(record, 'image'), 'Preview changed after backup')
        else:
            require(api(info['repo'], '/releases/tags/' + quote(info['tag'], safe=''), optional=True) is None,
                    'Release tag is in use')
            if action == 'image':
                require(not present(record, 'tag'), 'Remote tag still exists')
        if present(record, action):
            status[key] = 'started'
            checkpoint(root, status)
            remove(info, action, token)
            require(not present(record, action), 'Retirement not confirmed for ' + key)
        else:
            require(status.get(key) == 'started', 'Target disappeared during review')
        status[key] = 'done'
        checkpoint(root, status)
        print('Verified retirement of', key)
    live(current, release)


def run(args):
    require(args.repo == REPO and re.fullmatch(SHA, args.sha) and not os.environ.get('GITHUB_ACTIONS'),
            'Expected the local release operator, exact source repository and revision')
    release = parse_tag(args.tag)
    args.backup.mkdir(mode=0o700, parents=True, exist_ok=True)
    descriptor = os.open(args.backup, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        limits = os.fstat(descriptor)
        require(limits.st_uid == os.geteuid() and not limits.st_mode & 0o077, 'Use a private backup directory')
        fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        root = args.backup.resolve()
        current = replacement(release, args.sha)
        targets = list(candidates(release))
        records = backup(root, current, targets)
        print('Verified', release.tag, 'and', len(records), 'recoverable preview backups')
        retire(root, current, release, records, args.apply)
    finally:
        os.close(descriptor)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for field in ('repo', 'tag', 'sha'):
        parser.add_argument('--' + field, required=True)
    parser.add_argument('--backup', type=Path, required=True)
    parser.add_argument('--apply', action='store_true', help='Retire verified previews after all backups pass')
    try:
        run(parser.parse_args())
    except (ValueError, KeyError, TypeError, AttributeError, OSError, subprocess.SubprocessError) as exc:
        # Request URLs can include temporary download credentials. Keep transport errors private.
        parser.error(str(exc) if type(exc) is ValueError else 'Verification stopped (' + type(exc).__name__ + ')')


if __name__ == '__main__':
    main()
