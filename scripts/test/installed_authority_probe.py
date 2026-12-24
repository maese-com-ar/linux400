"""Check one real GRTOBJAUT/RVKOBJAUT projection on the installed ZFS volume."""
from contextlib import closing
import os
from pathlib import Path
import select
import stat
import subprocess
import sys

from installed_order_probe import Terminal, check, credentials

DIRECT = r"""
import errno, os, sys
directory = int(sys.argv[1])
if not os.geteuid():
    raise AssertionError('Expected ordinary operator')
def denied(operation):
    try:
        operation()
    except PermissionError as error:
        if error.errno == errno.EACCES:
            return
        raise
    raise AssertionError('Unexpected direct access')
def direct():
    return os.open('AMOUNT', os.O_RDONLY, dir_fd=directory)
if sys.argv[2] == 'excluded':
    denied(direct)
    print('EXCLUDED')
else:
    fd = direct()
    os.read(fd, 1)
    denied(lambda: os.getxattr(fd, 'user.l400.data_area'))
    denied(lambda: os.open('AMOUNT', os.O_RDWR, dir_fd=directory))
    print('OPEN', flush=True)
    if input() != 'revoke':
        raise AssertionError()
    denied(lambda: os.read(fd, 1))
    denied(direct)
    print('REVOKED', flush=True)
    if input() != 'grant':
        raise AssertionError()
    denied(lambda: os.read(fd, 1))
    os.close(direct())
    os.close(fd)
    print('REOPENED', flush=True)
    if input() != 'list':
        raise AssertionError()
    fd = direct()
    os.read(fd, 1)
    print('LIST-OPEN', flush=True)
    if input() != 'exclude':
        raise AssertionError()
    denied(lambda: os.read(fd, 1))
    denied(direct)
    print('LIST-EXCLUDED', flush=True)
    if input() != 'include':
        raise AssertionError()
    denied(lambda: os.read(fd, 1))
    os.close(direct())
    os.close(fd)
    print('LIST-REOPENED', flush=True)
"""


def verify_direct_authority():
    library = Path('/l400/AUTCASE')
    area = library / 'AMOUNT'
    if (not Path('/l400').is_mount() or os.path.lexists(library)
            or 'rdinit=/probe/init' not in Path('/proc/cmdline').read_text().split()):
        raise RuntimeError('Expected isolated ZFS snapshot without AUTCASE')
    spec = ('OBJ(AUTCASE/AMOUNT)', 'OBJTYPE(*DTAARA)')
    with closing(Terminal()) as admin, closing(Terminal('operone')) as allowed, closing(Terminal('opertwo')) as excluded:
        admin.call('CRTLIB', 'LIB(AUTCASE)')
        admin.call('CRTDTAARA', 'DTAARA(AUTCASE/AMOUNT)', 'TYPE(*DEC)', 'LEN(8 2)', 'VALUE(2026.12)')
        for profile in ('OPERONE', 'OPERTWO'):
            admin.call('GRTOBJAUT', 'OBJ(QSYS/AUTCASE)', 'OBJTYPE(*LIB)', f'USER({profile})', 'AUT(*USE)')
        admin.call('GRTOBJAUT', *spec, 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
        admin.call('GRTOBJAUT', *spec, 'USER(OPERONE)', 'AUT(*USE)')
        allowed.call('RTVDTAARA', 'DTAARA(AUTCASE/AMOUNT)')
        excluded.call('RTVDTAARA', 'DTAARA(AUTCASE/AMOUNT)', succeeds=False)
        # The parent of this synthetic library stays private. Expose only its
        # own dirfd in this disposable snapshot so DAC cannot mask the LSM.
        before = area.stat()
        mode = stat.S_IMODE(library.stat().st_mode)
        directory = os.open(library, os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            library.chmod(0o755)
            area.chmod(0o666)
            command = [sys.executable, '-I', '-c', DIRECT, str(directory)]
            peer = subprocess.check_output([*command, 'excluded'], pass_fds=(directory,),
                                           **credentials('opertwo'), timeout=15)
            check('ZFS runtime and LSM deny an excluded operator despite permissive test file modes',
                  peer == b'EXCLUDED\n')
            child = subprocess.Popen([*command, 'allowed'], pass_fds=(directory,), **credentials('operone'),
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            try:
                def reply(expected):
                    if not select.select([child.stdout], [], [], 15)[0] or child.stdout.readline() != expected + b'\n':
                        raise AssertionError(f'Missing ZFS observation {expected}')

                reply(b'OPEN')
                admin.call('RVKOBJAUT', *spec, 'USER(OPERONE)', 'AUT(*ALL)')
                allowed.call('RTVDTAARA', 'DTAARA(AUTCASE/AMOUNT)', succeeds=False)
                child.stdin.write(b'revoke\n')
                child.stdin.flush()
                reply(b'REVOKED')
                check('RVKOBJAUT invalidates the same open ZFS inode and the established operator session',
                      area.stat().st_ino == before.st_ino)
                admin.call('GRTOBJAUT', *spec, 'USER(OPERONE)', 'AUT(*USE)')
                child.stdin.write(b'grant\n')
                child.stdin.flush()
                reply(b'REOPENED')
                allowed.call('RTVDTAARA', 'DTAARA(AUTCASE/AMOUNT)')
                check('regrant requires a new ZFS open and keeps protected xattrs private',
                      area.stat().st_ino == before.st_ino)
                autl = 'AUTL(ZFSUSERS)'
                admin.call('CRTAUTL', autl)
                admin.call('ADDAUTLE', autl, 'USER(OPERONE)', 'AUT(*USE)')
                admin.call('GRTOBJAUT', *spec, autl)
                admin.call('RVKOBJAUT', *spec, 'USER(OPERONE)', 'AUT(*ALL)')
                allowed.call('RTVDTAARA', 'DTAARA(AUTCASE/AMOUNT)')
                child.stdin.write(b'list\n')
                child.stdin.flush()
                reply(b'LIST-OPEN')
                admin.call('CHGAUTLE', autl, 'USER(OPERONE)', 'AUT(*EXCLUDE)')
                allowed.call('RTVDTAARA', 'DTAARA(AUTCASE/AMOUNT)', succeeds=False)
                child.stdin.write(b'exclude\n')
                child.stdin.flush()
                reply(b'LIST-EXCLUDED')
                admin.call('CHGAUTLE', autl, 'USER(OPERONE)', 'AUT(*USE)')
                child.stdin.write(b'include\n')
                child.stdin.flush()
                reply(b'LIST-REOPENED')
                allowed.call('RTVDTAARA', 'DTAARA(AUTCASE/AMOUNT)')
                check('authorization list changes affect the job and require a new open after regrant',
                      area.stat().st_ino == before.st_ino and child.wait(timeout=10) == 0)
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait(timeout=10)
                child.stdin.close()
                child.stdout.close()
        finally:
            os.close(directory)
            area.chmod(stat.S_IMODE(before.st_mode))
            library.chmod(mode)
