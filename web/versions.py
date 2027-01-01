"""Combine reviewed single-edition library archives offline, using trusted release digests."""
import argparse
from hashlib import sha256
import io
import json
from pathlib import Path
import re
import sys
import tarfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / 'scripts/ci'))

import build
from channels import parse_tag
from library import BASE, DOWNLOADS, require
from oracle.publish import COMBINED_LIMIT, FIXED, LIMIT, validate_retention, validate_versions

MARKER = '<!-- verification -->'
GUIDE = '<div class="guide">'
LEGACY_DOWNLOADS = 'https://github.com/maese-com-ar/linux400-releases/releases'
LEGACY_SPONSOR = build.link(build.SPONSORS, 'Sponsor Waimanu')
LOCAL = re.compile(r' (href|src|action)="/(?!/)')
RELEASE = re.compile(r'<div class="release">Waimanu Release ([^ ]+) — ')
FETCH = b'fetch("/search.json")'


def select(editions, previous):
    """Use numeric ordering within channels. GA always takes precedence."""
    sources = {}
    for tag, digest, path in editions:
        release = parse_tag(tag)
        require(release.canonical not in sources, 'Duplicate edition')
        require(re.fullmatch('[a-f0-9]{64}', digest), 'Invalid archive digest')
        sources[release.canonical] = (release, digest, Path(path))
    ordered = sorted(sources.values(), key=lambda item: item[0].order, reverse=True)
    items = []
    for channel in ('ga', 'beta', 'alfa'):
        for release, digest, _ in ordered:
            if release.channel == channel:
                tag = release.canonical
                items.append(dict(tag=tag, path=f'/versions/{tag}/', sha256=digest))
                if channel != 'ga':
                    break
    require(items, 'Supply at least one edition')
    manifest = dict(default=items[0]['tag'], versions=items)
    catalog = validate_versions(manifest)
    if previous is not None:
        validate_retention(catalog, validate_versions(previous))
    return manifest, sources


def load(release, digest, path):
    """Read once, check the pin before parsing, and never extract input paths."""
    require(not path.is_symlink() and path.is_file(), 'Missing regular edition archive')
    with path.open('rb') as stream:
        raw = stream.read(LIMIT + 1)
    require(len(raw) <= LIMIT and sha256(raw).hexdigest() == digest,
            'Invalid archive size or SHA-256 for ' + release.canonical)
    files = {}
    with tarfile.open(fileobj=io.BytesIO(raw), mode='r:') as archive:
        for member in archive:
            name = member.name
            require(member.type == tarfile.REGTYPE and not member.pax_headers
                    and name not in files and len(files) < 512 and 0 < member.size < 2 * 1024**2
                    and (name in FIXED or re.fullmatch('commands/[a-z0-9]{1,40}/index[.]html', name)),
                    'Unexpected library member')
            files[name] = archive.extractfile(member).read()
    require(FIXED <= files.keys() and len(files) == len(FIXED) + 199, 'Incomplete library')
    header = RELEASE.search(files['index.html'].decode())
    require(header and header[1] in (release.version, release.version.replace('-alfa.', '-alpha.')),
            'Library release does not match ' + release.canonical)
    return header[1], files


def selector(sites, tag, name):
    links = []
    for other, (_, files) in sites.items():
        # A command may be absent from an older catalog. Do not link to an error page.
        same = name in files and name != '404.html'
        page = name.removesuffix('index.html') if same else ''
        current = ' aria-current="true"' if other == tag else ''
        links.append(f'<a href="/versions/{other}/{page}"{current}>{other}</a>')
    return (f'<details class="editions"><summary>Versions · {tag}</summary>'
            f'<nav aria-label="Documentation versions">{"".join(links)}</nav></details>\n')


def render(body, label, path, prefix, canonical, menu):
    """Rebase the reviewed HTML template without altering examples or fragments."""
    head, end, content = body.partition('</head>')
    require(end and RELEASE.findall(content) == [label] and content.count(GUIDE) == 1
            and body.count(MARKER) == int(path == '/')
            and f'property="og:url" content="{BASE}{path}"' in head, 'Unexpected page template')
    if path not in (build.SEARCH, build.ERROR):
        data = json.loads(head.partition('type="application/ld+json">')[2].partition('</script>')[0])
        require(isinstance(data, dict) and data.get('version') == label and data.get('url') == BASE + path,
                'Invalid edition metadata')
    # Only the root home page receives search-engine ownership tags.
    if prefix:
        head = head.replace(MARKER, '')
    head = head.replace(BASE + '/', BASE + canonical + '/')
    head = head.replace(BASE + canonical + '/emblem.png', BASE + prefix + '/emblem.png')
    content = content.replace(f'href="{LEGACY_DOWNLOADS}"', f'href="{DOWNLOADS}"')
    # Update only the navigation in retained editions. Keep the signed source archives intact.
    before, footer = content.rsplit('<footer>', 1)
    links, after = footer.split('</footer>', 1)
    support = build.support_links()
    links = links.replace(LEGACY_SPONSOR, support)
    require(links.count(support) == 1, 'Unexpected support links in footer')
    if path == '/' and build.DISTROSCOPE not in links:
        # Retained archives predate the badge. Only update the home page footer.
        marker = '<div>Waimanu Technical Library · '
        require(links.count(marker) == 1, 'Unexpected library footer')
        links = links.replace(marker, build.BADGE + marker)
    content = before + '<footer>' + links + '</footer>' + after
    html = LOCAL.sub(lambda m: f' {m[1]}="{prefix}/', head + end + content)
    return html.replace(GUIDE, menu + GUIDE)


def combine(editions, previous=None):
    manifest, sources = select(editions, previous)
    default = manifest['default']
    sites = {}
    selected = {item['tag'] for item in manifest['versions']}
    for tag in sources.keys() - selected:
        # Verify even the superseded previews, then discard their files.
        load(*sources[tag])
    total = 0
    for item in manifest['versions']:
        tag = item['tag']
        label, files = load(*sources[tag])
        total += sum(map(len, files.values())) * (2 if tag == default else 1)
        require(total <= COMBINED_LIMIT, 'Combined library too large')
        sites[tag] = label, files

    result = {'versions.json': (json.dumps(manifest, indent=2) + '\n').encode()}
    styles = (HERE / 'static/versions.css').read_bytes()
    pages, metadata, locations = {}, {}, set()
    for tag, prefix in [(default, '')] + [(tag, '/versions/' + tag) for tag in sites]:
        label, files = sites[tag]
        # The versioned copy of the default edition is a stable bookmark.
        # Index it via the home site to avoid duplicate search results.
        canonical = '' if tag == default else prefix
        indexed = set()
        directory = prefix.lstrip('/') + '/' if prefix else ''
        for name, data in files.items():
            if name.endswith('.html'):
                path = '/' + name.removesuffix('index.html')
                body = render(data.decode(), label, path, prefix, canonical, selector(sites, tag, name))
                pages[prefix + path] = body
                metadata[prefix + path] = label, canonical + path
                data = body.encode()
                if path not in (build.SEARCH, build.ERROR):
                    indexed.add(path)
            result[directory + name] = data
        urls = {canonical + path for path in indexed}
        locations.update(urls)
        result[directory + 'sitemap.xml'] = build.sitemap(sorted(urls))
        result[directory + 'robots.txt'] = f'User-agent: *\nAllow: /\nSitemap: {BASE}{prefix}/sitemap.xml\n'.encode()
        result[directory + 'library.css'] += styles
        script = files['library.js']
        require(script.count(FETCH) == 1, 'Unrecognized search script')
        result[directory + 'library.js'] = script.replace(FETCH, f'fetch("{prefix}/search.json")'.encode())
        rows = json.loads(files['search.json'])
        expected = indexed - {'/', build.BROWSE}
        require(len(rows) == len(expected) and {row['url'] for row in rows} == expected,
                'Search index differs from the library')
        for row in rows:
            row['url'] = prefix + row['url']
        result[directory + 'search.json'] = json.dumps(rows, ensure_ascii=False, separators=(',', ':')).encode()

    result['sitemap.xml'] = build.sitemap(sorted(locations))
    require(all(0 < len(data) < 2 * 1024**2 for data in result.values()), 'Oversized library member')
    # USTAR includes one header per file, two end blocks and record padding.
    block, record = tarfile.BLOCKSIZE, tarfile.RECORDSIZE
    size = 2 * block + sum(block + len(data) + (-len(data) % block) for data in result.values())
    require(size + (-size % record) <= COMBINED_LIMIT, 'Combined archive too large')
    build.validate(pages, {'/' + name for name in result if not name.endswith('.html')}, metadata)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='New combined library directory')
    parser.add_argument('--archive', type=Path, required=True, help='New reproducible deployment tar')
    parser.add_argument('--edition', action='append', required=True, nargs=3, metavar=('TAG', 'SHA256', 'SITE.tar'),
                        help='Repeat for all retained releases, using the original single-site archives')
    parser.add_argument('--previous', type=Path, help='Trusted versions.json from the previous deployment')
    args = parser.parse_args()
    try:
        previous = json.loads(args.previous.read_bytes()) if args.previous else None
        if args.previous:
            require(previous is not None, 'Missing previous manifest')
        build.write_site(combine(args.edition, previous), args.output, args.archive)
    except (ValueError, OSError, KeyError, TypeError, tarfile.TarError) as error:
        parser.error(str(error))


if __name__ == '__main__':
    main()
