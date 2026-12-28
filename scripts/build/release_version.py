"""Read the distribution label and numeric maintenance base from one manifest."""
from pathlib import Path
import argparse
import os
import re
import tomllib


NUMBER = r'(?:0|[1-9][0-9]{0,5})'
BASE = rf'{NUMBER}\.{NUMBER}\.{NUMBER}'


def parse_label(label):
    match = re.fullmatch(rf'({BASE})(?:-(alpha|alfa|beta|rc)\.[1-9][0-9]*)?', label)
    if len(label) > 63 or not match:
        raise ValueError('Invalid distribution label')
    return match.groups()


def public_tag(label, requested=None):
    # Git tags may name the GA channel explicitly. Media and Docker always
    # use the numeric label for GA. Preserve the original alpha download URLs.
    base, channel = parse_label(label)
    if channel == 'alpha':
        tags = ('release/' + label,)
    elif channel in ('alfa', 'beta'):
        tags = ('v' + label,)
    elif channel is None:
        tags = ('v' + base, 'v' + base + '-ga')
    else:
        raise ValueError('Release candidates cannot be published')
    if requested is None:
        return tags[0]
    if requested not in tags:
        raise ValueError('Git tag does not match the distribution label')
    return requested


def versions(source):
    with (source / 'libl400/Cargo.toml').open('rb') as stream:
        package = tomllib.load(stream)['package']
    base = package['version']
    public = package['metadata']['linux400']['release']
    if not re.fullmatch(BASE, base):
        raise ValueError('Maintenance requires a numeric major.minor.patch level')
    if parse_label(public)[0] != base:
        raise ValueError('The distribution label must use the same maintenance level')
    tag = os.environ.get('WAIMANU_RELEASE_TAG')
    if tag:
        label = tag.removeprefix('v').removesuffix('-ga')
        if parse_label(label)[0] != base or public_tag(label, tag) != tag or not tag.startswith('v'):
            raise ValueError('Release tag does not match the numeric maintenance level')
        public = label
    return base, public


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument('--stage', type=Path, help='Fresh /opt/l400 staging directory')
    options = parser.parse_args()
    base, public = versions(options.source)
    if options.stage:
        for name, value in [('base-version', base), ('release-version', public)]:
            with (options.stage / name).open('x', encoding='ascii') as stream:
                stream.write(value + '\n')
    else:
        print(public)


if __name__ == '__main__':
    main()
