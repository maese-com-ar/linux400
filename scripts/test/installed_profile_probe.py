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


def role_matrix(admin, worker, peer, target, uid, check, *, prior_review):
    # The UEFI console reviewed NEWOPER twice. The revision covers the
    # whole register, while CHANGE and ACTIVE refer to this profile.
    base = 2 if prior_review else 0

    def assignment(roles, revision):
        return [target, uid, f'SPCAUT({roles})', f'REVISION({base + revision})', 'CONFIRM(*YES)']

    def current():
        entry, = admin.call('DSPUSRPRF', target)['tables'][1]['rows']
        return entry

    def services(action, succeeds=True):
        response = worker.call('L400OPS', f'OP({action})', succeeds=succeeds)
        if succeeds:
            return dict(response['tables'][0]['rows'])

    audit = ['SCOPE(*CATALOG)', 'USER(*ALL)']
    roles = '*AUDIT *JOBCTL *SPLCTL *SECADM *SERVICE *IOSYSCFG *SAVSYS'
    change = assignment(roles, 0)
    job = ['OBJ(QSYS/QBATCH)', 'OBJTYPE(*JOBQ)', 'USER(TEMPONE)']
    out = ['OBJ(QGPL/OPRPRT)', 'OBJTYPE(*OUTQ)', 'USER(TEMPONE)']
    queue = 'OUTQ(QGPL/OPRPRT)'
    admin.call('STRCMTCTL')
    for name, item in [('CRTOUTQ', queue), ('HLDJOBQ', 'JOBQ(QBATCH)')]:
        reject = admin.call(name, item, succeeds=False)
        if 'idle SQL job' not in reject['message']:
            raise AssertionError('Expected the original transaction to prevent queue changes')
    admin.call('ROLLBACK')
    admin.call('CRTOUTQ', queue)
    admin.call('HLDOUTQ', queue)
    admin.call('RLSOUTQ', queue)
    admin.call('HLDJOBQ', 'JOBQ(QBATCH)')
    admin.call('RLSJOBQ', 'JOBQ(QBATCH)')
    admin.call('STRCMTCTL')
    admin.call('HLDOUTQ', queue, succeeds=False)
    admin.call('COMMIT')
    check('queue controls preserve the original SQL job and require completed transactions',
          admin.call('SESSION')['session']['job_id'] == admin.info['job_id'])
    admin.call('GRTOBJAUT', *job, 'AUT(*CHANGE)')
    admin.call('GRTOBJAUT', *out, 'AUT(*CHANGE)')
    save = 'SAVF(PRFAREA)'
    info, = admin.call('SAVOBJ', 'OBJ(QGPL/TEAMONLY)', 'OBJTYPE(*DTAARA)', save)['tables'][0]['rows']
    pin = f'SHA256({info[-1]})'

    def denied():
        worker.call('DSPAUD', *audit, succeeds=False)
        worker.call('DSPUSRPRF', 'USRPRF(TEMPTWO)', succeeds=False)
        worker.call('HLDJOBQ', 'JOBQ(QBATCH)', succeeds=False)
        worker.call('HLDOUTQ', queue, succeeds=False)
        worker.call('DSPSAVF', save, pin, succeeds=False)
        services('SUPPORT', False)
        services('EVENTS', False)
        if 'NETWORK' in services('STATUS'):
            raise AssertionError('Unexpected network details')

    denied()
    if current() != ['*NONE', '*NO', str(base), '', '', '', '']:
        raise AssertionError('Unexpected initial operator assignment or register revision')
    if prior_review:
        previous, = admin.call('DSPUSRPRF', 'USRPRF(NEWOPER)')['tables'][1]['rows']
        if (previous[:5] != ['*NONE', '*NO', '2', '2', 'QSECOFR']
                or not previous[5] or not previous[6].isdigit()):
            raise AssertionError('Missing prior console revocation for NEWOPER')
    for requested in ['*ALLOBJ', '*NONE *AUDIT', '*AUDIT *AUDIT', '*PUBLIC']:
        admin.call('CHGUSRPRF', *assignment(requested, 0), succeeds=False)
    worker.call('CHGUSRPRF', *change, succeeds=False)
    admin.call('STRCMTCTL')
    admin.call('CHGUSRPRF', *change, succeeds=False)
    admin.call('ROLLBACK')
    admin.call('CHGUSRPRF', *change)
    admin.call('CHGUSRPRF', *assignment('*NONE', 0), succeeds=False)
    assignment_row = current()
    check('only an idle administrator can replace special authorities at the reviewed revision',
          assignment_row[:6] == [roles, '*YES', str(base + 1), str(base + 1), 'QSECOFR', admin.info['job_id']])
    worker.call('DSPAUD', *audit)
    worker.call('DSPUSRPRF', 'USRPRF(TEMPTWO)')
    worker.call('DSPUSRPRF', 'USRPRF(QSECOFR)', succeeds=False)
    worker.call('WRKUSRPRF', succeeds=False)
    worker.call('CHGUSRPRF', *assignment('*NONE', 1), succeeds=False)
    worker.call('DSPSAVF', save, pin)
    worker.call('DSPSAVF', save, pin, 'IDENTITY(*REVALIDATE)', succeeds=False)
    worker.call('SAVOBJ', 'OBJ(QGPL/TEAMONLY)', 'OBJTYPE(*DTAARA)', 'SAVF(PRFDENY)', succeeds=False)
    worker.call('RTVDTAARA', 'DTAARA(QGPL/TEAMONLY)', succeeds=False)
    worker.call('L400OPS', 'OP(STARTSSH)', 'CONFIRM(*YES)', succeeds=False)
    worker.call('L400OPS', 'OP(ENDSSH)', 'CONFIRM(*YES)', succeeds=False)
    peer.call('L400OPS', 'OP(SUPPORT)', succeeds=False)
    peer.call('DSPAUD', *audit, succeeds=False)
    status = services('STATUS')
    check('network, support, audit, save verification and profile visibility stay read-only and individual',
          'NETWORK' in status and 'PWRDWNSYS' not in status
          and 'KERNEL' in services('SUPPORT') and services('EVENTS'))
    worker.call('HLDJOBQ', 'JOBQ(QBATCH)')
    worker.call('CHGJOBQ', 'JOBQ(QBATCH)', 'MAXACT(3)', succeeds=False)
    worker.call('RLSJOBQ', 'JOBQ(QBATCH)')
    worker.call('HLDOUTQ', queue)
    worker.call('RLSOUTQ', queue)
    for spec in [job, out]:
        admin.call('GRTOBJAUT', *spec, 'AUT(*USE)')
    worker.call('HLDJOBQ', 'JOBQ(QBATCH)', succeeds=False)
    worker.call('HLDOUTQ', queue, succeeds=False)
    check('queue operators still need change rights on the specific job or output queue', True)
    for spec in [job, out]:
        admin.call('GRTOBJAUT', *spec, 'AUT(*CHANGE)')
    admin.call('CHGUSRPRF', *assignment('*AUDIT', 1))
    worker.call('DSPAUD', *audit)
    worker.call('HLDJOBQ', 'JOBQ(QBATCH)', succeeds=False)
    services('SUPPORT', False)
    admin.call('CHGUSRPRF', *assignment('*NONE', 2))
    denied()
    for spec in [job, out]:
        admin.call('RVKOBJAUT', *spec, 'AUT(*ALL)')
    check('replacement and revocation apply to the already connected job without inheriting other privileges',
          current()[:4] == ['*NONE', '*NO', str(base + 3), str(base + 3)])
    admin.call('CHGUSRPRF', *assignment('*AUDIT', 3))
    return base + 4


def retry_enrollment(runtime, terminal, check, *, prior_review=False):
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
        revision = role_matrix(admin, worker, peer, target, uid, check, prior_review=prior_review)
        admin.call('CHGUSRPRF', *disable)
        worker.call('SESSION')
        worker.call('DSPAUD', 'SCOPE(*CATALOG)', 'USER(*ALL)', succeeds=False)
        admin.call('CHGUSRPRF', target, uid, 'SPCAUT(*SERVICE)', f'REVISION({revision})', confirm, succeeds=False)
        admin.call('CHGUSRPRF', target, uid, 'SPCAUT(*NONE)', f'REVISION({revision})', confirm)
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
        display, decisions = admin.call('DSPUSRPRF', target)['tables']
        entry, = display['rows']
        check('an inactive operator loses all assigned powers and revocation survives restart',
              decisions['rows'][0][:4] == ['*NONE', '*NO', str(revision + 1), str(revision + 1)])
        check('retirement survives restart without UID reuse or a reversible sign-on credential',
              entry == ['TEMPONE', str(intent['uid']), 'RETIRED', 'LOCAL', 'CLERKS']
              and profiles.shadow('tempone') == profiles.RETIRED and rejected('tempone'))


def rejected(user):
    from installed_order_probe import BIN, SOCKET, credentials
    result = subprocess.run([BIN / 'l400-session', '--socket', SOCKET, '--json', '--command', 'SESSION'],
                            capture_output=True, timeout=15, **credentials(user))
    return result.returncode != 0 and b'CPF0000' not in result.stdout
