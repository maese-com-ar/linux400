"""A02. Interrupt an enrollment in the disposable test system only."""
from contextlib import closing
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import threading
from unittest.mock import patch


def retry_enrollment(runtime, terminal, check):
    if (os.geteuid() != 0 or set(os.listdir('/sys/class/net')) != {'lo'}
            or not (os.environ.get('L400_DISPOSABLE') == 'installed-orders'
                    or os.getppid() == 1 and 'rdinit=/probe/init' in Path('/proc/cmdline').read_text().split())):
        raise RuntimeError('Expected an isolated test machine')
    sys.path.insert(0, '/opt/l400/scripts/runtime')
    try:
        import l400_profiles as profiles
    finally:
        sys.path.pop(0)

    def enroll(user):
        path = profiles.RUN / f'profile-{os.getpid()}.sock'
        with socket.socket(socket.AF_UNIX) as listener:
            listener.bind(str(path))
            try:
                path.chmod(0o600)
                listener.listen()
                listener.settimeout(10)

                def provide():
                    with listener.accept()[0] as conn:
                        conn.sendall(secrets.token_hex(16).encode() + b'\n')

                worker = threading.Thread(target=provide)
                worker.start()
                try:
                    profiles.create(user, 'clerks', os.getpid())
                finally:
                    worker.join()
            finally:
                path.unlink()

    run = profiles.access.run

    def interrupt(*command, **kwargs):
        if command[1] == 'chpasswd':
            raise InterruptedError('Interrupted before activation')
        return run(*command, **kwargs)

    with patch.object(profiles.access, 'run', side_effect=interrupt):
        try:
            enroll('tempone')
        except InterruptedError:
            pass
        else:
            raise AssertionError('Missing interrupted enrollment')
    intent = profiles.pending()
    check('incomplete account remains locked and belongs to its original intent',
          intent['user'] == 'tempone' and profiles.locked('tempone')
          and '|PENDING|LOCAL|CLERKS' in dict(profiles.view())['TEMPONE'])
    enroll('tempone')
    enroll('temptwo')
    for name in ['tempone', 'qsecofr']:
        try:
            profiles.create(name, 'clerks', os.getpid())
        except ValueError:
            pass
        else:
            raise AssertionError('Existing account accepted')
    with runtime(), closing(terminal()) as admin, closing(terminal('tempone')) as worker, \
            closing(terminal('temptwo')) as peer, closing(terminal('operone')) as other:
        roster = {row[0]: row[1:] for row in admin.call('WRKUSRPRF')['tables'][0]['rows']}
        check('restarted supervisor retains two operators, original UID and application group',
              roster['TEMPONE'][0] == str(intent['uid']) and profiles.pending() is None
              and all(roster[n][1:] == ['ENABLED', 'LOCAL', 'CLERKS'] for n in ('TEMPONE', 'TEMPTWO')))
        worker.call('WRKUSRPRF', succeeds=False)
        key = 'DTAARA(QGPL/TEAMONLY)'
        spec = ['OBJ(QGPL/TEAMONLY)', 'OBJTYPE(*DTAARA)']
        admin.call('CRTDTAARA', key, 'TYPE(*CHAR)', 'LEN(4)', 'VALUE(TEAM)')
        admin.call('GRTOBJAUT', *spec, 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
        worker.call('RTVDTAARA', key, succeeds=False)
        admin.call('GRTOBJAUT', *spec, 'GROUP(CLERKS)', 'AUT(*USE)')
        other.call('RTVDTAARA', key, succeeds=False)
        for job in [worker, peer]:
            if job.call('RTVDTAARA', key)['message'] != 'TEAM':
                raise AssertionError('Group authority not applied')
        admin.call('RVKOBJAUT', *spec, 'GROUP(CLERKS)', 'AUT(*ALL)')
        for job in [worker, peer]:
            job.call('RTVDTAARA', key, succeeds=False)
        check('group grants and revocation affect both established sessions only', True)
        target = 'USRPRF(TEMPONE)'
        uid = 'UID(' + roster['TEMPONE'][0] + ')'
        confirm = 'CONFIRM(*YES)'
        disable = [target, uid, 'STATUS(*DISABLED)', confirm]
        admin.call('DSPUSRPRF', target)
        for job in [worker, peer]:
            job.call('CHGUSRPRF', *disable, succeeds=False)
            job.call('DSPUSRPRF', target, succeeds=False)
        admin.call('CHGUSRPRF', target, uid, 'ACTION(*PASSWORD)', confirm, succeeds=False)
        admin.call('CHGUSRPRF', target, 'UID(' + roster['TEMPTWO'][0] + ')',
                   'STATUS(*DISABLED)', confirm, succeeds=False)
        admin.call('DLTUSRPRF', target, uid, confirm, succeeds=False)
        admin.call('STRCMTCTL')
        admin.call('CHGUSRPRF', *disable, succeeds=False)
        admin.call('ROLLBACK')
        check('profile changes need the right admin, current UID, terminal, state and idle job',
              not profiles.locked('tempone'))
        admin.call('CHGUSRPRF', *disable)
        worker.call('SESSION')
        check('blocking sign-on denies even a new service socket but preserves established jobs',
              profiles.locked('tempone') and rejected('tempone'))
        admin.call('CHGUSRPRF', target, uid, 'STATUS(*ENABLED)', confirm)
        with closing(terminal('tempone')) as replacement:
            check('reactivation preserves operator UID and starts a new job',
                  replacement.info['uid'] == intent['uid'] and replacement.info['job_id'] != worker.info['job_id'])
        admin.call('CHGUSRPRF', *disable)
        admin.call('DLTUSRPRF', target, uid, confirm)
    with runtime(), closing(terminal()) as admin, closing(terminal('temptwo')):
        admin.call('CHGUSRPRF', target, uid, 'STATUS(*ENABLED)', confirm, succeeds=False)
        admin.call('CRTUSRPRF', target, confirm, succeeds=False)
        entry, = admin.call('DSPUSRPRF', target)['tables'][0]['rows']
        check('retirement survives restart without UID reuse or a reversible sign-on credential',
              entry == ['TEMPONE', str(intent['uid']), 'RETIRED', 'LOCAL', 'CLERKS']
              and profiles.shadow('tempone') == profiles.RETIRED and rejected('tempone'))


def rejected(user):
    from installed_order_probe import BIN, SOCKET, credentials
    result = subprocess.run([BIN / 'l400-session', '--socket', SOCKET, '--json', '--command', 'SESSION'],
                            capture_output=True, timeout=15, **credentials(user))
    return result.returncode != 0 and b'CPF0000' not in result.stdout
