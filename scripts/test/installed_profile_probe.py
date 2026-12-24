"""A02. Interrupt an enrollment in the disposable test system only."""
from contextlib import closing
import os
from pathlib import Path
import secrets
import socket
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
