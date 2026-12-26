"""Bind a disposable SSH exercise to the actual Compose image and test sources."""

import hashlib
from pathlib import Path
import re
import secrets
import subprocess

from runtime_evidence import new_report, write_report

ROOT = Path(__file__).resolve().parents[2]
INPUTS = ['compose.yaml', *('scripts/test/' + filename for filename in (
    'test_container_ssh.py', 'container_receipt.py', 'runtime_evidence.py',
    'test_ci_iso_boot.py', 'terminal_client.py'))]
SHA = r'[0-9a-f]{64}'


def sources():
    result = {}
    for name in INPUTS:
        path = ROOT / name
        if not path.is_file() or path.is_symlink():
            raise ValueError('Missing terminal test input')
        result[name] = hashlib.sha256(path.read_bytes()).hexdigest()
    return result


def recipe(image, identity, inputs, archive, run_id):
    if (not re.fullmatch('sha256:' + SHA, identity) or not re.fullmatch(SHA, run_id)
            or archive is not None and not re.fullmatch(SHA, archive)):
        raise ValueError('Invalid image, run or archive identity')
    return dict(schema='linux400-ssh-1', image=image, image_id=identity, run_id=run_id,
                archive_sha256=archive, inputs_sha256=inputs, platform='linux/amd64',
                checks=['ssh-80x24', 'ssh-132x27', 'key-rotation', 'no-remote-shell',
                        'initial-menu-revocation', 'interactive-jobs', 'member-selection', 'record-lock', 'stale-edit',
                        'journal-review', 'native-debug-revocation', 'signoff-isolation',
                        'persistent-sql', 'restart', 'replacement'], result='passed')


def image_id(image):
    return subprocess.check_output(['docker', 'image', 'inspect', '--format',
                                    '{{.Id}} {{.Os}}/{{.Architecture}}', image],
                                   text=True, timeout=30).strip()


class Exercise:
    """Write no success receipt until both containers have finished and cleanup has returned."""

    def __init__(self, image, output, archive):
        self.path = new_report(output) if output else None
        self.image = image
        self.inputs = sources()
        self.archive = archive
        self.run_id = secrets.token_hex(32)
        self.containers = []
        self.identity, platform = image_id(image).split()
        if platform != 'linux/amd64':
            raise ValueError('Expected an x86_64 terminal')
        recipe(image, self.identity, self.inputs, archive, self.run_id)

    def observe(self, compose):
        name = compose('ps', '--quiet', 'linux400').strip()
        if not re.fullmatch('[0-9a-f]{12,64}', name):
            raise ValueError('Expected exactly one Compose terminal')
        actual = subprocess.check_output(['docker', 'container', 'inspect', '--format',
                                          '{{.Image}} {{.Id}}', name], text=True, timeout=30)
        identity, container = actual.split()
        if identity != self.identity or not re.fullmatch(SHA, container):
            raise ValueError('Compose selected a different image')
        self.containers.append(container)

    def finish(self):
        if (len(self.containers) != 3 or self.containers[0] != self.containers[1]
                or self.containers[2] == self.containers[0] or sources() != self.inputs
                or image_id(self.image) != self.identity + ' linux/amd64'):
            raise ValueError('Expected a restart, a fresh container and unchanged test inputs')
        if self.path:
            write_report(self.path, recipe(self.image, self.identity, self.inputs, self.archive, self.run_id))


def check_pair(built, reloaded, image_id, archive, version):
    inputs = sources()
    if not archive or built['run_id'] == reloaded['run_id']:
        raise ValueError('Independent build and reload exercises are required')
    for receipt, tag, digest in ((built, version, None), (reloaded, 'preview', archive)):
        if recipe('acastiglia/linux400:' + tag, image_id, inputs, digest, receipt['run_id']) != receipt:
            raise ValueError('Inconsistent SSH exercise or changed test sources')
    return built['checks']
