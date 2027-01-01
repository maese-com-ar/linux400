"""Build a reviewed, self-contained static technical library. Never copy the source tree."""
import argparse
from collections import defaultdict
from datetime import date
import hashlib
from html import escape as h
from html.parser import HTMLParser
from importlib.metadata import version
import io
import json
import os
from pathlib import Path
import re
import sys
import tarfile
from urllib.parse import urlsplit

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / 'scripts/build'))
if 'WAIMANU_PYTHON' in os.environ:
    sys.path.insert(0, str(Path(os.environ['WAIMANU_PYTHON']).resolve(strict=True)))

from library import (BASE, BRAND, DOCKER, DOWNLOADS, NOTICE, PATREON, SERIES, SPONSORS,
                     WEB, ROOT, catalog, manual, manual_template, require)
from release_version import versions
from markdown_it import MarkdownIt

RELEASE = versions(ROOT)[1]
TITLE = BRAND + ' — Complete System Reference & Operating Guide'
AUTHOR = 'Andrés Castiglia'
# First verified publication of this edition. Rebuilding it must not reset the date.
PUBLISHED = '2026-12-27T02:23:08Z'
PUBLISH_DATE = date.fromisoformat(PUBLISHED[:10])
ABOUT = f'''<aside class="about" aria-labelledby="about-project">
<h2 id="about-project">About this project</h2>
<p>The {BRAND} is an experimental project intended exclusively for educational purposes
and for those of us who miss working with classic green-screen terminals.</p>
<p>Its console draws purely visual inspiration from IBM® AS/400 and IBM® iSeries systems.
Waimanu is an independent project and does not provide application compatibility
or interoperability with those systems.</p>
<p>This experimental distribution is not intended for production use.</p>
</aside>'''
IBM_NOTICE = ('IBM® is a registered trademark of International Business Machines Corporation. '
              'AS/400 and iSeries are historical product names of International Business Machines Corporation.')
BROWSE = '/commands/'
SEARCH = '/search/'
ERROR = '/404.html'
CONTENTS = [
    ('System overview & getting started', [1000, 2000]),
    ('Command language & object management', [3000, ('WL-3100', BROWSE, 'Alphabetical Command Index'), 4000]),
    ('Database & application development', [5000, 6000]),
    ('System operations & administration', [7000, 8000]),
    ('Backup, recovery & maintenance', [9000,
        ('WL-9000', '/manuals/wl-9000/#full-disk-recovery', 'Full Disk Recovery with SAVSYS and RSTSYS'),
        ('WL-9000', '/manuals/wl-9000/#fetch-a-signed-ptf', 'Downloading and Applying Signed PTFs')]),
    ('Problem determination & error messages', [10000,
        ('WL-10000', '/manuals/wl-10000/#interrupted-jobs', 'Reviewing Interrupted Jobs')]),
]
DISTROSCOPE = 'https://www.distroscope.com/en/distro/waimanu-linux/'
PUBLIC = {DOWNLOADS, DOCKER, SPONSORS, PATREON, DISTROSCOPE}
# Use the version-independent part of DistroScope's analysed.svg badge.
# The library is offline-capable and its CSP disallows third-party images.
BADGE = (f'<div><a href="{DISTROSCOPE}" aria-label="Waimanu Linux analysed by DistroScope">'
         + (WEB / 'static/distroscope.svg').read_text().strip() + '</a></div>')
MD = MarkdownIt('commonmark', {'html': False}).enable('table')


def page_for(item):
    if isinstance(item, int):
        return f'/manuals/wl-{item}/'
    return f'/commands/{item.lower()}/'


def link(url, label):
    return f'<a href="{h(url)}">{h(label)}</a>'


def support_links():
    return f'Support&nbsp;Waimanu · {link(SPONSORS, "GitHub Sponsors")} · {link(PATREON, "Patreon")}'


def menu():
    rows = []
    for i, (group, entries) in enumerate(CONTENTS, 1):
        body = []
        for item in entries:
            if isinstance(item, int):
                code, path, text = f'WL-{item}', page_for(item), SERIES[item][0]
            else:
                code, path, text = item
            body.append(f'<li><span>{code}</span>{link(path, text)}</li>')
        rows.append(f'<section><h2>{i:02d} &nbsp;{h(group)}</h2><ul>{"".join(body)}</ul></section>')
    return '<div class="shelf">' + ''.join(rows) + '</div>'


def form():
    return ('<form role="search" action="/search/" method="get">'
            '<label for="query">Search Waimanu Documentation Library</label> '
            '<input id="query" type="search" name="q" maxlength="100" required> '
            '<button type="submit">Search Manuals</button></form>')


def alphabet(commands):
    groups = defaultdict(list)
    for name, cmd in commands.items():
        groups[name[0]].append(f'<dt>{link(page_for(name), name)}</dt><dd>{h(cmd["title"])}</dd>')
    jump = ' &nbsp; '.join(link('#' + letter, letter) for letter in groups)
    body = [f'<p>{len(commands)} commands, listed by name. Select a letter or use the search field.</p>',
            f'<nav class="alpha" aria-label="Initial letter">{jump}</nav>']
    for letter, items in groups.items():
        body.append(f'<h2 id="{letter}">{letter}</h2><dl>{"".join(items)}</dl><a href="#top">Back to top</a>')
    return ''.join(body)


def navigate(items, current):
    i = items.index(current)
    left, right = items[i-1] if i else None, items[i+1] if i+1 < len(items) else None
    def label(item):
        return f'WL-{item}' if isinstance(item, int) else item
    before = link(page_for(left), '← ' + label(left)) if left else ''
    after = link(page_for(right), label(right) + ' →') if right else ''
    center = link('/', 'Library') if isinstance(current, int) else link(BROWSE, 'Command index')
    return f'<nav class="step" aria-label="Continue reading"><span>{before}</span>{center}<span>{after}</span></nav>'


def chapter(text, commands):
    # Assign stable fragment names to the actual headings. Link standalone
    # command names in prose without changing copyable examples.
    tokens = MD.parse(text)
    contents, names = [], set()
    headers = []
    for i, token in enumerate(tokens):
        if token.type == 'heading_open':
            title = tokens[i+1].content
            slug = re.sub('[^a-z0-9]+', '-', title.lower()).strip('-')
            require(slug and slug not in names, 'Repeated heading ' + title)
            names.add(slug)
            token.attrSet('id', slug)
            if token.tag in ('h2', 'h3'):
                contents.append(f'<li>{link("#" + slug, title)}</li>')
        if token.type == 'table_open':
            token.attrSet('class', 'data')
            headers = []
        if token.type == 'th_open':
            headers.append(tokens[i+1].content)
        if token.type == 'tr_open':
            column = 0
        if token.type == 'td_open':
            token.attrSet('data-label', headers[column])
            column += 1
    body = MD.renderer.render(tokens, MD.options, {})
    def lookup(match):
        name = match.group(1)
        return f'<code>{link(page_for(name), name)}</code>' if name in commands else match.group()
    body = re.sub('<code>([A-Z0-9]+)</code>', lookup, body)
    return ('<nav aria-label="Contents"><h2>In this manual</h2><ol class="toc">' +
            ''.join(contents) + '</ol></nav>' + body)


def entry(cmd, related):
    chunks = ['<p>' + h(cmd['title']) + '.</p>',
              '<h2>Authority</h2><p>' + h(cmd['authority']) + '</p><h2>Parameters</h2>']
    if cmd['params']:
        chunks.append('<table class="data"><thead><tr><th>Keyword</th><th>Type</th><th>Required</th>'
                      '<th>Values and limits</th><th>Default</th></tr></thead><tbody>')
        for name, kind, required, values, default in cmd['params']:
            labels = ('Type', 'Required', 'Values and limits', 'Default')
            cells = ''.join(f'<td data-label="{label}">{h(v) or "—"}</td>'
                            for label, v in zip(labels, (kind, required, values, default)))
            chunks.append(f'<tr><th scope="row"><code>{h(name)}</code></th>{cells}</tr>')
        chunks.append('</tbody></table><p>A dash means the catalog does not declare a value. '
                      'Use F4 to prompt and F10 for additional fields.</p>')
    else:
        chunks.append('<p>No keyword parameters are declared.</p>')
    chunks.append('<h2>Examples</h2><p>Replace sample names and numbers. Check the target before submitting a change.</p>')
    chunks.extend('<pre><code>' + h(x) + '</code></pre>' for x in cmd['examples'])
    chunks.append('<h2>Scope and limitations</h2>')
    scope = ('L2 · Partial support. Use only the forms and choices described for this release.'
             if cmd['level'] == 'L2' else
             'L3 · Operational in the documented scope. Availability depends on the active job, profile and target.')
    chunks.append(f'<p>{scope} Inspect <code>DSPCMD CMD({cmd["name"]})</code> in the signed-on job. '
                  'Use F1 on a diagnostic for recovery guidance.</p>')
    chunks.append('<h2>Related reading</h2><ul>')
    for number in sorted({3000, *related}):
        chunks.append(f'<li>{link(page_for(number), SERIES[number][0])}</li>')
    return ''.join(chunks) + '</ul>'


def page(path, code, label, description, body, navigation=''):
    home = path == '/'
    indexed = path not in (ERROR, SEARCH)
    title = TITLE if home else f'{label} — {code} | {BRAND}'
    url = BASE + path
    metadata = {
        'description': description, 'robots': 'index,follow' if indexed else 'noindex,follow',
        'twitter:card': 'summary', 'twitter:title': title,
        'twitter:description': description, 'twitter:image': BASE + '/emblem.png',
        'twitter:image:alt': BRAND + ' emblem',
    }
    og = {'title': title, 'description': description, 'url': url, 'locale': 'en_US',
          'site_name': BRAND, 'image': BASE + '/emblem.png', 'image:width': '1024',
          'image:height': '1024', 'image:alt': BRAND + ' emblem',
          'type': 'website' if home else 'article'}
    byline = ''
    if indexed:
        metadata.update(author=AUTHOR, date=PUBLISH_DATE.isoformat(), publishdate=PUBLISH_DATE.isoformat())
        byline = (f'<div class="byline">By {h(AUTHOR)} · Published '
                  f'<time datetime="{PUBLISHED}">{PUBLISH_DATE:%d %B %Y}</time></div>')
    tags = ''.join(f'<meta name="{k}" content="{h(v)}">\n' for k, v in metadata.items())
    tags += ''.join(f'<meta property="og:{k}" content="{h(v)}">\n' for k, v in og.items())
    if indexed:
        data = {'@context': 'https://schema.org', '@type': 'WebSite' if home else 'TechArticle',
                'name': title, 'description': description, 'inLanguage': 'en',
                'author': {'@type': 'Person', 'name': AUTHOR}, 'datePublished': PUBLISHED,
                'url': url, 'image': BASE + '/emblem.png', 'version': RELEASE}
        if not home:
            tags += f'<meta property="article:published_time" content="{PUBLISHED}">\n'
            data.update(headline=label, identifier=code, isPartOf={'@type': 'WebSite', 'url': BASE + '/'})
        tags += '<script type="application/ld+json">' + json.dumps(data).replace('<', '\\u003c') + '</script>'
    if home:
        tags += '<!-- verification -->'
    actions = ('<a href="/">Library</a> | <a href="/commands/">Command Index</a> | '
               '<a href="/search/">Search</a>')
    if not home:
        actions += ' | <button id="print" type="button" hidden>Print</button>'
    title_tag = 'h1' if home else 'div'
    breadcrumb = '' if home else f'<nav class="trail" aria-label="Library">{actions}</nav>'
    intro = '' if home else f'<h1>{h(label)}</h1>'
    attribution = ''
    if home or path == page_for(1000):
        body = body + ABOUT if home else ABOUT + body
        attribution = f'<div>{IBM_NOTICE}</div>'
    below = '' if path == SEARCH else form()
    return f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{h(title)}</title>
<link rel="canonical" href="{url}">
<link rel="icon" href="/emblem.svg" type="image/svg+xml">
<link rel="stylesheet" href="/library.css">
<script defer src="/library.js"></script>
{tags}
</head>
<body class="{"catalog" if home else "reader"}" id="top">
<a class="skip" href="#content">Skip to content</a>
<header>
<a href="/" class="logo"><img src="/emblem.svg" width="184" height="184" alt="Waimanu library home"></a>
<div class="mast">
<{title_tag} class="brand">Waimanu Linux<sup>®</sup> distribution</{title_tag}>
<div class="subtitle">Technical Library &amp; Online Reference Manuals</div>
<div class="release">Waimanu Release {RELEASE} — <span>Publication {code}</span></div>
<div class="guide">Complete System Reference &amp; Operating Guide
<a class="info" href="/manuals/wl-1000/" aria-label="Getting started"><span>i</span></a></div>
</div>
</header>
<hr>
{breadcrumb}
<main id="content">
<div class="record">[ Waimanu Document No. {code} ] &nbsp; [ Catalog Level @LEVEL@ ]</div>
{byline}
{intro}{body}{navigation}
</main>
<hr>
<footer>{below}
<div>{link(DOWNLOADS, 'Release Archive')} | {link(DOCKER, 'Docker Hub')} | <a href="/commands/">Command Index</a> |
{support_links()} | <a href="#top">Back to top</a></div>
{BADGE if home else ''}<div>Waimanu Technical Library · {RELEASE}</div>
<div>{NOTICE}</div>
{attribution}
</footer>
</body></html>
'''


class Inspection(HTMLParser):
    def __init__(self, body):
        super().__init__()
        self.links = []
        self.ids = set()
        self.words = []
        self.feed(body)
        self.close()

    def handle_starttag(self, tag, attrs):
        for key, val in attrs:
            if key in {'href', 'src', 'action'}:
                self.links.append(val)
            if key == 'id':
                require(val not in self.ids, f'Duplicate fragment {val}')
                self.ids.add(val)

    def handle_data(self, data):
        self.words.append(data)


def validate(pages, assets, editions=None):
    parsed = {path: Inspection(html) for path, html in pages.items()}
    for path, reader in parsed.items():
        body = pages[path]
        release, canonical = editions[path] if editions is not None else (RELEASE, path)
        require(release in body and body.count(NOTICE) == 1 and body.count('<h1') == 1
                and f'rel="canonical" href="{BASE}{canonical}"' in body, f'Page metadata {path}')
        for url in reader.links:
            if url in PUBLIC or url == BASE + canonical:
                continue
            destination = urlsplit(url)
            require(not destination.scheme and not destination.netloc, f'External link {url} from {path}')
            key = destination.path or path
            require(key in pages or key in assets, f'Broken link {url} in {path}')
            if destination.fragment:
                require(key in pages and destination.fragment in parsed[key].ids,
                        f'Broken fragment {url} in {path}')
    print(f'Checked {len(pages)} pages and {sum(len(p.links) for p in parsed.values())} links')


def bundle(files, archive):
    with tarfile.open(archive, mode='x:', format=tarfile.USTAR_FORMAT) as output:
        for name, data in sorted(files.items()):
            item = tarfile.TarInfo(name)
            item.size = len(data)
            item.mode = 0o644
            output.addfile(item, io.BytesIO(data))


def sitemap(paths):
    urls = ''.join(f'<url><loc>{BASE}{path}</loc></url>\n' for path in paths)
    return ('<?xml version="1.0" encoding="UTF-8"?>\n'
            '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' + urls + '</urlset>\n').encode()


def generate():
    for pin in (WEB / 'requirements.txt').read_text().splitlines():
        if pin and not pin.startswith('#'):
            package, required = pin.split()[0].split('==')
            require(version(package) == required, f'Install the reviewed {package} wheel')
    level, commands, digest = catalog()
    templates = {n: manual_template(n, len(commands), level) for n in SERIES}
    review = {f'WL-{n}': hashlib.sha256(t.encode()).hexdigest() for n, t in templates.items()}
    review['commands'] = digest
    require(review == json.loads((WEB / 'reviewed.json').read_bytes()),
            'Editorial inputs changed. Review the excerpts and catalog before updating reviewed.json.')
    library = {n: manual(n, RELEASE, len(commands), level) for n in SERIES}
    pages, search = {}, []
    def add(path, code, label, description, body, navigation=''):
        require(path not in pages, path)
        pages[path] = page(path, code, label, description, body, navigation).replace('@LEVEL@', level)
        if path not in ('/', SEARCH, ERROR, BROWSE):
            words = ' '.join(' '.join(Inspection(body).words).split())
            search.append(dict(url=path, code=code, title=label, description=description, text=words))

    add('/', 'WL-0001', TITLE, f'The complete Waimanu {RELEASE} operating guide. '
        f'Browse ten technical manuals, search {len(commands)} commands or review diagnostics and recovery steps.', menu())
    add(BROWSE, 'WL-3100', 'Alphabetical Command Index',
        f'Find syntax, parameters, defaults, authority, examples and support levels for all {len(commands)} catalog commands.',
        alphabet(commands))
    add(SEARCH, 'WL-0002', 'Search the Technical Library', 'Search the full text of the manuals and command reference.',
        form() + '<p id="status" role="status">Enter a command, message or phrase.</p><ol id="results"></ol>'
        '<noscript>Search requires JavaScript. Use the <a href="/commands/">command index</a> to browse.</noscript>')
    add(ERROR, 'WL-0404', 'Page not found', 'Return to the library or search the current manuals.',
        '<p>Check the address or choose a manual from the <a href="/">library</a>.</p>')
    for number, text in library.items():
        add(page_for(number), f'WL-{number}', *SERIES[number], chapter(text, commands),
            navigate(list(SERIES), number))
    for name, cmd in commands.items():
        notes = [n for n, text in library.items() if re.search(r'\b' + name + r'\b', text)]
        add(page_for(name), 'WL-3100/' + name, name, f'{name} — {cmd["title"]}. '
            'Review parameters, authority, examples and limitations.', entry(cmd, notes), navigate(list(commands), name))
    assets = {
        '/emblem.svg': (ROOT / 'branding/waimanu-linux.svg').read_bytes(),
        '/emblem.png': (ROOT / 'branding/waimanu-linux.png').read_bytes(),
        '/library.css': (WEB / 'static/library.css').read_bytes(),
        '/library.js': (WEB / 'static/library.js').read_bytes(),
        '/search.json': json.dumps(search, ensure_ascii=False, separators=(',', ':')).encode(),
        '/robots.txt': f'User-agent: *\nAllow: /\nSitemap: {BASE}/sitemap.xml\n'.encode(),
        '/sitemap.xml': sitemap(path for path in pages if path not in (ERROR, SEARCH)),
    }
    validate(pages, assets)
    files = {path[1:]: data for path, data in assets.items()}
    for path, body in pages.items():
        name = path[1:] + ('index.html' if path.endswith('/') else '')
        files[name] = body.encode()
    return files


def write_site(files, directory, archive):
    directory.mkdir()
    for path, data in files.items():
        output = directory / path
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_bytes(data)
    if archive:
        bundle(files, archive)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='New site directory')
    parser.add_argument('--archive', type=Path, help='New reproducible deployment tar')
    args = parser.parse_args()
    write_site(generate(), args.output, args.archive)


if __name__ == '__main__':
    main()
