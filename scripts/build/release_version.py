"""Read the distribution label and numeric maintenance base from one manifest."""
from pathlib import Path
import argparse
import re
import tomllib


def versions(source):
    with (source / 'libl400/Cargo.toml').open('rb') as stream:
        package = tomllib.load(stream)['package']
    base = package['version']
    public = package['metadata']['linux400']['release']
    number = r'(?:0|[1-9][0-9]{0,5})'
    if not re.fullmatch(rf'{number}\.{number}\.{number}', base):
        raise ValueError('Maintenance requires a numeric major.minor.patch level')
    if len(public) > 63 or not re.fullmatch(re.escape(base) + r'(?:-(?:alpha|beta|rc)\.[1-9][0-9]*)?', public):
        raise ValueError('The distribution label must use the same maintenance level')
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
