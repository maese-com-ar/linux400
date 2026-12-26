"""A11. Reconstruct local service control and trial/accept across UEFI boots."""
import secrets

from test_ci_iso_boot import BRAND, RC18, release_brand, stage_visible, visible_text

F12 = b'\x1b[24~'
MENU = (f'{BRAND} Main Menu', 'Selection or command')
FILES = {'create': 'installed-boot.log', 'retrieve': 'installed-reopen.log'}


def steps(stage, after):
    before_ssh = [
        ('L400OPS OP(SUPPORT)', 'RUNTIME ACTIVE', 'POSTGRESQL ACTIVE', 'CONFIRMED_PTF'),
        ('L400OPS', 'RUNTIME ACTIVE', 'POSTGRESQL ACTIVE', 'SSH ACTIVE', 'NETWORK CONFIRMED', 'REVISION 0'),
        ('L400OPS OP(ENDSSH) CONFIRM(*YES)', 'SSH listener stopped'),
        ('L400OPS', 'SSH STOPPED'),
        ('L400OPS OP(STARTSSH) CONFIRM(*YES)', 'SSH listener started'),
        ('L400OPS', 'SSH ACTIVE'),
    ] if stage == 'create' else [
        ('L400OPS', 'SSH ACTIVE', 'NETWORK TRIAL', 'REVISION 2', 'ADDRESS 192.0.2.10/24'),
    ]
    after_ssh = [
        ('L400OPS OP(SETNET) IFC(ETH0) ADDRESS(192.0.2.10/24) GATEWAY(*NONE) DNS(*NONE) REVISION(0) CONFIRM(*YES)',
         'Network staged for one trial IPL'),
        ('L400OPS', 'NETWORK PENDING', 'REVISION 1'),
        ('DSPLOG', 'SETNET COMPLETED', 'STARTSSH COMPLETED', 'ENDSSH COMPLETED'),
    ] if stage == 'create' else [
        ('L400OPS OP(ACCEPTNET) REVISION(2) CONFIRM(*YES)', 'Trial network accepted'),
        ('L400OPS', 'NETWORK CONFIRMED', 'REVISION 3', 'SSH ACTIVE'),
        ('DSPLOG', 'ACCEPTNET COMPLETED', 'TRIAL COMPLETED', 'SETNET COMPLETED'),
    ]
    return after_ssh if after else before_ssh


def labels(request, parts, source_commit=None):
    if request in ('L400OPS', 'L400OPS OP(SUPPORT)'):
        return ('Command: ' + request, 'CPF0000 ' + request, *parts)
    if request == 'DSPLOG':
        # RC18 routed this screen through the operator command. Newer media
        # authorize DSPLOG as its own catalog command and show that identity.
        name = 'L400OPS OP(EVENTS)' if source_commit == RC18 else 'DSPLOG'
        return ('Command: ' + name, 'CPF0000 ' + name, *parts)
    return ('Command Entry', 'CMD: '+request[:37], 'CPF0000 RESULT', *parts)


def match(screen, expected):
    lines = [' '.join(row.split()) for row in screen.splitlines()]
    return all(any(part in row for row in lines) for part in expected)


def profile_steps(stage, menu=MENU):
    header = 'Work with Installed Profiles'
    first = ('OPERONE', 'OPERTWO', 'LOCAL+KEY FRONTEND')
    new = ('NEWOPER', 'ENABLED LOCAL BACKROOM')
    if stage == 'retrieve':
        return [
            (b'WRKUSRPRF\r', (header, *first, *new)),
            (b'\x1b[B\x1b[23~', ('Special Authorities', 'NEWOPER', 'Revision 1', 'X [ X ] *AUDIT')),
            (b'\x1b[19~\r', ('Confirm Operator Authorities', 'X [ ] *AUDIT', 'F10=Apply')),
            (b'\x1b[21~', (header, 'Operator authorities updated for NEWOPER. Revision 2.')),
            (b'\x1b[23~', ('Special Authorities', 'NEWOPER', 'Revision 2', '[ ] *AUDIT')),
            (F12, (header, 'Change cancelled.')),
            (F12, menu),
        ]
    return [
        (b'WRKUSRPRF\r', (header, *first)),
        (b'\x1b[17~', ('Create Local Operator', 'Local password')),
        (b'DISCARD\tEXAMPLE\t', ('DISCARD', 'EXAMPLE')),
        (F12, ('Enrollment cancelled.', header)),
        (b'\x1b[17~', ('Create Local Operator', 'Repeat password')),
        (None, ('NEWOPER', 'BACKROOM', 'F10=Create')),
        (b'\x1b[21~', (header, 'Operator enrolled.', *new)),
        (b'\x1b[18~', ('Change Local Password', 'NEWOPER', 'Current UID')),
        ('password', ('F10=Change password', 'NEWOPER')),
        (b'\x1b[21~', (header, 'Local password changed.', *new)),
        (b'\x1b[19~', ('Disable sign-on', 'NEWOPER', 'Active jobs continue.')),
        (b'\x1b[21~', (header, 'New sign-ons disabled.', 'DISABLED LOCAL BACKROOM')),
        (b'\x1b[20~', ('Permanently retire profile', 'NEWOPER', 'UID remains reserved.')),
        (F12, (header, 'Change cancelled.', 'DISABLED LOCAL BACKROOM')),
        (b'\x1b[19~', ('Enable sign-on', 'NEWOPER')),
        (b'\x1b[21~', (header, 'Sign-on enabled.', *new)),
        (b'\x1b[23~', ('Special Authorities', 'NEWOPER', 'Revision 0', '[ ] *AUDIT')),
        (b' \r', ('Confirm Operator Authorities', '[ X ] *AUDIT', 'F10=Apply')),
        (F12, (header, 'Change cancelled.')),
        (b'\x1b[23~', ('Special Authorities', 'Revision 0', '[ ] *AUDIT')),
        (b' \r', ('Confirm Operator Authorities', '[ X ] *AUDIT', 'F10=Apply')),
        (b'\x1b[21~', (header, 'Operator authorities updated for NEWOPER. Revision 1.')),
        (F12, menu),
    ]


def exercise(guest, report, stage, after=False):
    positions = report.setdefault('operator_controls', {}).setdefault(stage, [])
    if not after:
        for keys, expected in profile_steps(stage):
            if keys is None or keys == 'password':
                password = 'QA1' + secrets.token_hex(10)
                guest.secrets.append(password)
                prefix = 'NEWOPER\tBACKROOM\t' if keys is None else ''
                keys = f'{prefix}{password}\t{password}\r'.encode('ascii')
            guest.send(keys)
            guest.see('installed operator profiles', lambda s: match(visible_text(s), expected), 75)
            positions.append(len(guest.serial))
    for request, *parts in steps(stage, after):
        expected = labels(request, parts, report.get('source_commit'))
        guest.send((request+'\r').encode('ascii'))
        guest.see('service control '+request.split()[0], lambda serial: match(visible_text(serial), expected), 75)
        positions.append(len(guest.serial))
        guest.send(F12)
        guest.see('return to operator menu', lambda serial: stage_visible(serial, 'menu'), 30)
        positions.append(len(guest.serial))


def verify(work, report):
    brand = release_brand(report.get('source_commit'))
    menu = (f'{brand} Main Menu', 'Selection or command')
    controls = report['operator_controls']
    if set(controls) != set(FILES):
        raise ValueError('Missing service control on one boot')
    for stage, name in FILES.items():
        raw = (work / name).read_bytes().decode()
        expected = [screen for _, screen in profile_steps(stage, menu)]
        for request, *parts in steps(stage, False) + steps(stage, True):
            expected.extend((labels(request, parts, report.get('source_commit')), menu))
        previous = 0
        for end, wanted in zip(controls[stage], expected, strict=True):
            if (type(end) is not int or not previous < end <= len(raw)
                    or not match(visible_text(raw[:end]), wanted)):
                raise ValueError(f'Missing service observation on {stage} boot: {wanted}')
            previous = end
