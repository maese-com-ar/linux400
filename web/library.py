"""Editorial inputs. Publish only the selected public sections and job metadata."""
import re
import subprocess
import tempfile
from hashlib import sha256
from pathlib import Path

WEB = Path(__file__).resolve().parent
ROOT = WEB.parent
BRAND = 'Waimanu Linux® distribution'
NOTICE = 'Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.'
BASE = 'https://waimanu.maese.com.ar'
DOWNLOADS = 'https://github.com/maese-com-ar/linux400/releases'
DOCKER = 'https://hub.docker.com/r/acastiglia/linux400'
SPONSORS = 'https://github.com/sponsors/andrescastiglia'
PATREON = 'https://patreon.maese.com.ar'
SERIES = {
    1000: ('System Overview & Getting Started', 'Choose a profile, start a terminal session, use function keys, set an initial menu and run a temporary database demonstration.'),
    2000: ('Installation, Docker & Migration', 'Check a download, install a UEFI disk, enroll SSH keys, preserve Docker volumes and prepare an upgrade with rollback.'),
    3000: ('Command Language Reference', 'Learn command syntax, parameter prompts, authority checks and support levels. Find every command in the alphabetical directory.'),
    4000: ('Objects, Libraries & Data Management', 'Create a file, inspect its fields and dependencies, manage members and exchange records with data areas and queues.'),
    5000: ('Database, SQL & Journaling', 'Work with PostgreSQL, record cursors and SQL in one job. Review transactions, journal receivers and recovery points.'),
    6000: ('CL, C, COBOL, RPG & DDS Programming', 'Edit a source member, build a native program, step through a calculation and inspect compiled display and printer files.'),
    7000: ('System Operations, Jobs & Spooling', 'Follow a batch job from submission to output. Manage subsystems, schedules, messages, writers and spooled files.'),
    8000: ('Security & Administration', 'Manage profiles, authorities, shared access, network addresses and system values. Check changes in a separate session.'),
    9000: ('Backup, Recovery & PTF Management', 'Save and restore application libraries, recover a disk with SAVSYS and RSTSYS and verify signed maintenance packages.'),
    10000: ('Diagnostics & Error Messages', 'Interpret CPF and SQLSTATE diagnostics, investigate interrupted jobs, gather a support summary and shut down safely.'),
}
SOURCES = dict(ops='OPERATIONS', console='CONSOLE', container='CONTAINER', quick='Quick-reference',
               backup='BACKUP_RESTORE', languages='architecture/languages',
               data='architecture/data', ptf='PTF_FORMAT')
LINKS = {
    'OPERATIONS.md': '/manuals/wl-8000/',
    'OPERATIONS.md#interrupted-jobs': '/manuals/wl-10000/#interrupted-jobs',
    'OPERATIONS.md#system-values': '/manuals/wl-8000/#system-values',
    'CONSOLE.md': '/manuals/wl-1000/#navigation',
    'CONSOLE.md#isolated-live-postgresql-demo': '/manuals/wl-1000/#isolated-live-postgresql-demo',
    'CONSOLE.md#retiring-an-application-file': '/manuals/wl-4000/#retiring-an-application-file',
    'architecture/runtime.md': '/manuals/wl-10000/',
    'PTF_FORMAT.md': '/manuals/wl-9000/#fetch-a-signed-ptf',
    '../BACKUP_RESTORE.md': '/manuals/wl-9000/',
    'BACKUP_RESTORE.md': '/manuals/wl-9000/',
    'BACKUP_RESTORE.md#upgrade-with-rollback': '/manuals/wl-2000/#upgrade-with-rollback',
    'BACKUP_RESTORE.md#full-disk-recovery': '/manuals/wl-9000/#full-disk-recovery',
    'BACKUP_RESTORE.md#review-one-file-from-its-journal': '/manuals/wl-9000/#review-one-file-from-its-journal',
    'data.md': '/manuals/wl-5000/',
    'runtime.md': '/manuals/wl-8000/',
    'services.md': '/manuals/wl-6000/#local-service-packages',
}
# Stable aliases and descriptions for display. Keep the installed catalog intact.
REDLINE = {'ibmi-shaped': 'L4', 'IBM CUROWNAUT semantics': 'CUROWNAUT semantics',
           'termination, not IBM hold': 'the process terminates at the limit'}
UNPUBLISHED = re.compile(
    r'ibm|(?:as|os)[ /_-]?400|iseries|\bi5/os\b|\bdb2\b|/home/|/srv/|/var/lib/oracle|'
    r'github\.com/maese-com-ar/linux400(?!/releases(?:\)|$))|(?:^|[ /])(?:scripts|libl400|\.github)/|'
    r'\.(?:rs|py|sh|md)(?:\W|$)|\.git/|-----BEGIN |@\w+@|{{|\.maese\.com\.ar(?!/)', re.I)


def require(condition, error):
    if not condition:
        raise ValueError(error)


def safe(text):
    match = UNPUBLISHED.search(text)
    require(not match, f'Non-public reference {match}')


def catalog():
    with tempfile.TemporaryDirectory() as scratch:
        binary = Path(scratch) / 'probe'
        subprocess.run(['rustc', '--edition=2024', '-Aunused', '--crate-name', 'commands',
                        '-o', binary, '-'], input=(WEB / 'catalog.rs').read_bytes(),
                       cwd=ROOT / 'libl400/src', check=True)
        raw = subprocess.check_output([binary], text=True)
    for old, new in REDLINE.items():
        raw = raw.replace(old, new)
    safe(raw)
    schema, *rows = raw.splitlines()
    commands = {}
    for row in rows:
        tag, *values = row.split('\t')
        if tag == 'C':
            name, title, authority, level = values
            require(re.fullmatch('[A-Z0-9]+', name) and name not in commands and title and authority
                    and level in ('L2', 'L3'), f'Invalid command {name}')
            commands[name] = dict(name=name, title=title, authority=authority, level=level,
                                  params=[], examples=[])
        elif tag == 'P':
            require(len(values) == 5 and values[0] and values[1] and values[2] in ('Yes', 'No'),
                    f'Invalid parameter for {name}')
            commands[name]['params'].append(values)
        else:
            require(tag == 'E' and len(values) == 1 and values[0], f'Invalid example for {name}')
            commands[name]['examples'].append(values[0])
    require(len(commands) == 199 and all(c['examples'] for c in commands.values()),
            'Review command count and examples before publication')
    return schema, dict(sorted(commands.items())), sha256(raw.encode()).hexdigest()


def excerpt(match):
    source, start, end = match.groups()
    text = (ROOT / 'wiki' / (SOURCES[source] + '.md')).read_text()
    def heading(title):
        positions = list(re.finditer(r'^#{2,4} ' + re.escape(title) + '$', text, re.M))
        require(len(positions) == 1, f'Review {source}: {title}')
        return positions[0].start()

    block = text[heading(start):heading(end) if end != 'END' else text.index(NOTICE)]
    require(block.strip(), f'Empty excerpt {start}')
    # Manuals link to the task, never to a source file or internal test.
    def link(item):
        label, url = item.groups()
        if url in LINKS:
            return f'[{label}]({LINKS[url]})'
        if url == 'https://www.postgresql.org/docs/current/errcodes-appendix.html':
            return f'[{label}](/manuals/wl-10000/#diagnostic-directory)'
        return label

    block = re.sub(r'\[([^\]]+)\]\(([^)\s]+)\)', link, block)
    block = block.replace('From the repository root, place', 'From the Compose project folder, place')
    block = block.replace('docker compose up -d', 'docker compose pull\ndocker compose up -d')
    block = block.replace('The\nmenu definition lists accepted commands and\nparameters. ', '')
    block = block.replace('See the sample order\n   and search procedure.', '')
    block = block.replace(' The legacy library\'s `apply_ptf`, `rollback_ptf` and\n'
                          '  `check_ptf` paths cannot perform signed rescue maintenance.', '')
    return block.strip()


def manual_template(number, count, schema):
    draft = (WEB / 'manuals' / f'{number}.md.in').read_text()
    body = re.sub(r'^{{(\w+)\|([^|]+)\|([^}]+)}}$', excerpt, draft, flags=re.M)
    return body.replace('@COUNT@', str(count)).replace('@SCHEMA@', schema)


def manual(number, version, count, schema):
    body = manual_template(number, count, schema).replace('@VERSION@', version)
    safe(body)
    return body
