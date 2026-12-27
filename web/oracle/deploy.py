"""Root-installed client on the self-hosted runner. No checkout or persistent credentials."""
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import stat
from urllib.parse import urlencode, urlsplit
from urllib.request import Request, urlopen

REPO = 'maese-com-ar/linux400'
SOCKET = '/run/waimanu-publish.sock'
MAIN = 'refs/heads/main'


def require(valid, message):
    if not valid:
        raise SystemExit(message)


def fetch(url, token):
    request = Request(url, headers={'Authorization': 'Bearer ' + token, 'Accept': 'application/json'})
    with urlopen(request, timeout=20) as response:
        require(response.url == url, 'Unexpected API origin')
        return json.load(response)


def approved_merge(pr, sha):
    return (pr['merged_at'] and pr['merge_commit_sha'] == sha
            and pr['base']['ref'] == 'main' and pr['head']['ref'] == 'testing'
            and pr['base']['repo']['full_name'] == pr['head']['repo']['full_name'] == REPO
            and pr['user']['login'] == 'andrescastiglia')


def main():
    env = os.environ
    sha, run, attempt = env['GITHUB_SHA'], env['GITHUB_RUN_ID'], env['GITHUB_RUN_ATTEMPT']
    require(env['GITHUB_REPOSITORY'] == REPO and env['GITHUB_REF'] == MAIN
            and env['GITHUB_EVENT_NAME'] == 'push' and env['GITHUB_JOB'] == 'publish-library'
            and env['GITHUB_ACTOR'] == env['GITHUB_TRIGGERING_ACTOR'] == 'andrescastiglia'
            and env['GITHUB_WORKFLOW_SHA'] == sha and re.fullmatch('[a-f0-9]{40}', sha)
            and all(re.fullmatch('[1-9][0-9]*', n) for n in (run, attempt)), 'Publication event rejected')
    api = 'https://api.github.com/repos/' + REPO
    token = env['GH_TOKEN']
    require(any(approved_merge(pr, sha) for pr in fetch(api + '/commits/' + sha + '/pulls', token)),
            'An approved testing to main merge is required')
    require(fetch(api + '/git/ref/heads/main', token)['object']['sha'] == sha, 'Superseded push')
    path = Path(env['GITHUB_WORKSPACE']) / f'waimanu-{run}-{attempt}-{sha}.tar'
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and info.st_uid == os.geteuid() and info.st_nlink == 1
            and 0 < info.st_size <= 12 * 1024**2, 'Invalid site artifact')
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW), 'rb') as stream:
        archive = stream.read(12 * 1024**2 + 1)
    digest = hashlib.sha256(archive).hexdigest()
    require(digest == env['SITE_DIGEST'], 'Site changed after qualification')
    url = env['ACTIONS_ID_TOKEN_REQUEST_URL']
    host = urlsplit(url)
    require(host.scheme == 'https' and host.hostname.endswith('.actions.githubusercontent.com'),
            'Invalid OIDC request origin')
    url += ('&' if host.query else '?') + urlencode({'audience': 'waimanu:' + digest})
    assertion = fetch(url, env['ACTIONS_ID_TOKEN_REQUEST_TOKEN'])['value']
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(90)
        client.connect(SOCKET)
        client.sendall(assertion.encode('ascii') + b'\n' + archive)
        client.shutdown(socket.SHUT_WR)
        result = client.makefile('rb').readline(256).decode().strip()
    require(result == f'OK {sha} {digest}', 'Library publisher rejected the deployment')
    path.unlink()
    print('Verified site publication', sha, digest)


if __name__ == '__main__':
    main()
