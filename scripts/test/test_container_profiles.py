"""Exercise the SSH enrollment limit with distinct, simultaneous terminal jobs."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import os
from pathlib import Path
import re
import secrets
import socket
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/test'))
from container_receipt import image_id, sources
from runtime_evidence import new_report, write_report
from test_container_ssh import F9, F12, MAIN, terminal


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def checked(*args, env=None, timeout=30, stdin=None):
    return subprocess.check_output(args, env=env, text=True, timeout=timeout, input=stdin).strip()


def fingerprint():
    return {**sources(), 'scripts/test/test_container_profiles.py': hashlib.sha256(Path(__file__).read_bytes()).hexdigest()}


def inspect_image(name, identity, commit):
    require(re.fullmatch(r'[a-z0-9][a-z0-9._/-]*:[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}', name)
            and re.fullmatch(r'sha256:[0-9a-f]{64}', identity)
            and re.fullmatch(r'[0-9a-f]{40}', commit), 'Expected tag, image ID and source commit')
    require(image_id(name) == identity + ' linux/amd64', 'Unexpected platform or image')
    label = '{{index .Config.Labels "org.opencontainers.image.revision"}}'
    require(checked('docker', 'image', 'inspect', '--format', label, identity) == commit, 'Unexpected source')


def select_jobs(sessions):
    # Send a complete round before draining any client. Observe each updated screen.
    for keys, title, action in [(b'WRKACTJOB\r', 'Work with Active Jobs', 'F9=Interactive jobs'),
                                (F9, 'Work with Interactive Jobs', '1 job(s) for your UID'),
                                (F12, 'Work with Active Jobs', 'F9=Interactive jobs'),
                                (F12, MAIN, '===>')]:
        for screen, _ in sessions.values():
            screen.send(keys)
        for user, (screen, _) in sessions.items():
            own = '/' + user.upper() + '/'
            text = screen.see(title, lambda s: title in s and action in s and (keys != F9 or own in s))
            if keys == F9:
                for other in sessions:
                    require(other == user or '/' + other.upper() + '/' not in text, 'Job disclosed to another UID')


def ssh_options(compose, folder, port):
    key = compose('exec', '-T', 'linux400', 'cat', '/etc/l400/ssh_host_ed25519_key.pub')
    require(key.startswith('ssh-ed25519 ') and '\n' not in key, 'Expected one Ed25519 host key')
    (folder / 'known_hosts').write_text(f'[127.0.0.1]:{port} {key}\n')
    return ['ssh', '-F', '/dev/null', '-p', str(port), '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes',
            '-o', 'StrictHostKeyChecking=yes', '-o', 'GlobalKnownHostsFile=/dev/null', '-o', 'ConnectTimeout=10',
            '-o', f'UserKnownHostsFile={folder}/known_hosts', '-tt']


def exercise(compose, folder, port, users):
    def guest(*args):
        return compose('exec', '-T', 'linux400', *args)

    args = ssh_options(compose, folder, port)
    job_dir = '/l400/.jobs'
    with ExitStack() as clients:
        sessions = {}
        for index, user in enumerate(users):
            geometry = (132, 27) if index % 2 else (80, 24)
            client = [*args, '-i', str(folder / user), user + '@127.0.0.1']
            screen, short = clients.enter_context(terminal(client, user, *geometry))
            sessions[user] = screen, short
            screen.execute(f'CRTDTAARA DTAARA(QTEMP/LOCAL) TYPE(*CHAR) LEN(7) VALUE({users[user]})',
                           'CPF0000 Data area created')
        jobs = set(guest('ls', '-1', job_dir).splitlines())
        active = {}
        for user, (screen, short) in sessions.items():
            job, = [name for name in jobs if name.startswith(short)]
            require(re.fullmatch('[0-9a-fA-F]{32}', job) and screen.proc.poll() is None, 'Inactive job')
            active[user] = job
        require(len(set(active.values())) == len(users), 'Duplicate job identity')
        print(len(sessions), 'live SSH jobs', flush=True)
        select_jobs(sessions)
        # Each value must survive every previous sign-off, regardless of terminal size.
        for user in reversed(users):
            screen, _ = sessions[user]
            screen.execute('RTVDTAARA DTAARA(QTEMP/LOCAL)', 'CPF0000 ' + users[user])
            screen.send(b'SIGNOFF\r')
            require(screen.proc.wait(timeout=15) == 0, 'Sign-off failed')
            remaining = set(guest('ls', '-1', job_dir).splitlines())
            jobs.remove(active[user])
            require(remaining == jobs, 'Unexpected change in job directories')


@contextmanager
def isolated_project(image, identity, commit, users):
    os.umask(0o077)
    inspect_image(image, identity, commit)
    project = 'linux400-profiles-' + secrets.token_hex(12)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        keys = work / 'keys'
        keys.mkdir(mode=0o700)
        for user in users:
            checked('ssh-keygen', '-q', '-t', 'ed25519', '-C', user, '-N', '', '-f', work / user)
            (work / (user + '.pub')).rename(keys / (user + '.pub'))
        with socket.socket() as probe:
            probe.bind(('127.0.0.1', 0))
            port = probe.getsockname()[1]
        env = {k: v for k, v in os.environ.items() if not k.startswith(('L400_', 'COMPOSE_'))}
        env.update(L400_PUBLIC_KEYS=str(keys), L400_IMAGE=image, L400_SSH_PORT=str(port))

        def compose(*args, stdin=None):
            return checked('docker', 'compose', '--env-file', '/dev/null', '-f', ROOT / 'compose.yaml',
                           '-p', project, *args, env=env, timeout=210, stdin=stdin)

        try:
            compose('up', '-d', '--pull', 'never', '--wait', '--wait-timeout', '120')
            cid = compose('ps', '--quiet', 'linux400')
            require(re.fullmatch('[0-9a-f]{12,64}', cid)
                    and checked('docker', 'container', 'inspect', '--format', '{{.Image}}', cid) == identity,
                    'Unexpected Compose image')
            require(compose('port', 'linux400', '22') == f'127.0.0.1:{port}', 'Expected a private SSH port')
            yield compose, work, port
            require(compose('ps', '--quiet', 'linux400') == cid, 'Container replaced')
        finally:
            compose('down', '--volumes')
    inspect_image(image, identity, commit)


def run(image, identity, commit, output):
    initial = fingerprint()
    users = {f'terminal{i:02d}': f'TEST{i:03d}' for i in range(32)}
    with isolated_project(image, identity, commit, users) as (compose, work, port):
        exercise(compose, work, port, users)
    require(fingerprint() == initial, 'Test inputs changed')
    write_report(output, dict(schema='linux400-ssh-profiles-1', result='passed', image=image, image_id=identity,
                              source_commit=commit, tests_sha256=initial, sessions=len(users),
                              geometries={'80x24': 16, '132x27': 16},
                              checks=['distinct-jobs', 'interactive-job-isolation', 'private-values', 'orderly-signoff']))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument('--image', required=True)
    parser.add_argument('--image-id', required=True)
    parser.add_argument('--source-commit', required=True)
    parser.add_argument('--evidence', type=new_report, required=True)
    opts = parser.parse_args()
    run(opts.image, opts.image_id, opts.source_commit, opts.evidence)
