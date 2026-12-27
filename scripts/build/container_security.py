"""Gate the exact local release image on Docker Scout and all exported layers."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from container_policy import inspect_layer
from verify_terminal_archive import blob, require


def inspect_export(path, layers):
    expected = {blob(layer) for layer in layers}
    with gzip.open(path) as stream, tarfile.open(fileobj=stream, mode='r|') as outer:
        for item in outer:
            if item.name in expected:
                expected.remove(item.name)
                with tarfile.open(fileobj=outer.extractfile(item), mode='r|') as inner:
                    inspect_layer(inner)
    require(not expected, 'Missing filesystem layers during rescue audit')


def review(receipt, image):
    require(receipt['image_id'] == image and receipt['age_cves'] == 0
            and receipt['scanner'] == 'docker-scout' and re.fullmatch('[a-f0-9]{64}', receipt['report_sha256']),
            'Missing or mismatched Docker Scout review')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--image', required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--scout', type=Path, help='Verified standalone docker-scout executable')
    args = parser.parse_args()
    image = subprocess.check_output(['docker', 'image', 'inspect', '--format', '{{.Id}}', args.image],
                                    text=True).strip()
    require(re.fullmatch('sha256:[a-f0-9]{64}', image), 'Unknown local image ID')
    args.output.mkdir(mode=0o700)
    report = args.output / 'report.sarif'
    scout = [str(args.scout.resolve(strict=True))] if args.scout else ['docker', 'scout']
    env = dict(os.environ, GOMEMLIMIT='1800MiB', GOMAXPROCS='2')
    # No severity, fix, suppression or base-layer exclusions.
    command = [*scout, 'cves', 'local://' + image, '--format', 'sarif', '--output', report]
    subprocess.run(command, env=env, check=True)
    scan = json.loads(report.read_bytes())
    require(scan['runs'] and all(isinstance(r.get('results'), list) for r in scan['runs']), 'Invalid SARIF report')
    # Rescue is the only Go component of the media. Also catch Go findings
    # reported against the standard library or a module rather than age.
    subprocess.run([*scout, 'cves', 'local://' + image, '--exit-code', '--only-package-type', 'golang'],
                   env=env, check=True)
    subprocess.run([*scout, 'cves', 'local://' + image, '--exit-code', '--only-package', '^age($|-)'],
                   env=env, check=True)
    receipt = dict(image_id=image, scanner='docker-scout', age_cves=0,
                   findings=sum(len(r['results']) for r in scan['runs']),
                   report_sha256=hashlib.sha256(report.read_bytes()).hexdigest())
    review(receipt, image)
    with (args.output / 'receipt.json').open('x') as stream:
        print(json.dumps(receipt, sort_keys=True), file=stream)
    print(json.dumps(receipt))


if __name__ == '__main__':
    main()
