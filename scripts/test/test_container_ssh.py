"""Opt-in acceptance of a local Linux/400 image in a disposable Compose project."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import pty
import re
import secrets
import socket
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
from terminal_client import Screen, invoice_debug_value
from container_receipt import Exercise

F1, F4, F10, F11, F12 = b'\x1bOP', b'\x1bOS', b'\x1b[21~', b'\x1b[23~', b'\x1b[24~'
F9 = b'\x1b[20~'
F5, F6 = b'\x1b[15~', b'\x1b[17~'
MAIN = 'Waimanu Linux Main Menu'


@contextmanager
def terminal(command, user, columns, rows, title=MAIN):
    import termios
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (rows, columns))
        with subprocess.Popen(command, stdout=slave, stderr=slave, stdin=slave,
                              env=dict(os.environ, TERM='xterm-256color')) as proc:
            try:
                screen = Screen(proc, master)
                identity = re.compile(user.upper() + r'/QGPL ([0-9a-fA-F]{8}) ')

                def ready(text):
                    lines = text.splitlines()
                    return (title in text and len(lines) >= rows and len(lines[rows-1]) == columns
                            and identity.search(lines[rows-1]))
                text = screen.see(f'{user} {title} {columns}x{rows}', ready, timeout=25)
                yield screen, ready(text).group(1)
            finally:
                if proc.poll() is None:
                    proc.terminate()
                try:
                    proc.wait(5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(5)
    finally:
        os.close(master)
        os.close(slave)


def navigation(screen, user, short):
    """Observe the rendered frame, including text reused across SSH writes."""
    def press(keys, *required):
        screen.send(keys)
        return screen.see(str(required), lambda text: all(item in text for item in required))

    def edit(keys, line):
        screen.send(keys)
        screen.see(line, lambda text: MAIN in text and line in {row.strip() for row in text.splitlines()})

    # Wait for the original value before editing. Otherwise a text prefix
    # could match a partial redraw before the final keystroke was processed.
    edit(b'NOOPX', '===> NOOPX')
    edit(b'\x1b[D\x05', '===> NOOP')
    edit(b'\x1b[H\x1b[2~J', 'OVR> JOOP')
    edit(b'\x12\x0b', '===> J')
    edit(F12, '===>')
    basic = press(b'SBMJOB' + F4, '(SBMJOB)', 'F10=Additional', 'F11=Keywords')
    if 'TIMEZONE' in basic:
        raise AssertionError('Basic prompt showed an additional keyword')
    press(F10, 'F10=Basic')
    press(F11, 'F11=Labels', 'TIMEZONE')
    press(F12, MAIN, 'SBMJOB')
    screen.send(F12)
    screen.see('cancel request', lambda text: MAIN in text and 'SBMJOB' not in text)
    press(b'RTVDTAARA' + F4, '(RTVDTAARA)', 'Type choices, press Enter.')
    press(b'\r', 'CPF0001', 'DTAARA')
    press(F1, 'CPF0001', 'Cause:', 'Recovery:', 'F12=Return')
    press(F12, 'Type choices, press Enter.', 'CPF0001')
    press(F12, MAIN, 'RTVDTAARA')
    screen.send(F12)
    screen.see('clear request', lambda text: MAIN in text and 'RTVDTAARA' not in text)
    press(b'WRKACTJOB\r', 'Work with Active Jobs', 'F9=Interactive jobs')
    connected = press(F9, 'Work with Interactive Jobs', 'QPADEV', '10=Job log',
                      '1 job(s) for your UID', '/' + user.upper() + '/')
    other = 'BOB' if user == 'alice' else 'ALICE'
    if re.search(r'\b' + other + r'\b', connected):
        raise AssertionError('Cross-profile job disclosure')
    detail = press(b'5\r', 'Display Interactive Job', 'Authenticated UID', 'Session',
                   '/' + user.upper() + '/', '*YES')
    if not re.search(r'\b' + short.lower() + r'[0-9a-f]{24}\b', detail.lower()):
        screen.see('current SSH job identity',
                   lambda s: 'Display Interactive Job' in s and re.search(
                       r'\b' + short.lower() + r'[0-9a-f]{24}\b', s.lower()))
    press(F10, 'Interactive Job Log', 'Session', '*INFO')
    press(F12, 'Display Interactive Job')
    press(F12, 'Work with Interactive Jobs')
    press(F12, 'Work with Active Jobs')
    press(F12, MAIN)
    press(b'WRKJOB JOB(*)\r', 'Display Interactive Job', 'WRKJOB', '*YES')
    press(F12, MAIN)
    for command, title, action in [
        ('GO OPERATOR', 'System Operator Tasks', 'Work with pending inquiries'),
        ('GO BACKUP', 'Save and Restore', 'Work with save files'),
        ('WRKSAVF', 'Work with Save Files', '5='),
        ('WRKSBS', 'Registered Subsystems', 'F6=Active jobs'),
        ('WRKACTJOB', 'Work with Active Jobs', '3=Hold'),
        ('WRKOUTQ', 'Work with Output Queues', '5=Work with files'),
    ]:
        press(command.encode() + b'\r', title, action)
        press(F12, MAIN)


def journal_review(screen):
    """Select the earlier of two committed rows in a single SSH job."""
    def press(keys, *required):
        screen.send(keys)
        return screen.see(str(required), lambda s: all(item in s for item in required))

    press(b'GO BACKUP\r', 'Save and Restore', 'Manage journal receivers')
    press(b'7\r', '(L400JRNRCV)', 'LIST')
    press(b'QGPL/CASHBOOK\r', 'Work with Journal Receivers', 'CLOSEDAY')
    press(b'5\r', 'Journal Recovery Times', 'CLOSEDAY', 'Commit UTC')
    prompt = press(b'6\r', '(L400JRNRCV)', 'RECOVER', 'CLOSEDAY', 'Commit cutoff (UTC)')
    if '*YES' in prompt or not re.search(r'\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}Z', prompt):
        raise AssertionError('An exact time and a blank confirmation are required')
    press(b'QTEMP/REVIEW\r', 'CPF0001', 'CONFIRM')
    press(b'*YES\r', 'Command Entry', 'CPF0000', 'QTEMP/REVIEW')
    for title in ['Journal Recovery Times', 'Work with Journal Receivers',
                  'Command Entry', 'Save and Restore', MAIN]:
        press(F12, title)


def selections(screen, admin, user):
    """Keep the exact selection, job and authorization during a refresh."""
    def press(keys, *required):
        screen.send(keys)
        return screen.see(str(required), lambda text: all(item in text for item in required))

    source = 'FILE(QGPL/DEVSRC)'
    member = 'INV' + user.upper()
    for key, name in [(b'WRKMBRPDM FILE(QGPL/DEVSRC) MBR(INV*)\r', 'INVOICE'), (F5, member)]:
        if key == F5:
            admin('ADDPFM', source, f'MBR({member})', 'SRCTYPE(CLP)')
        rows = press(key, 'Work with Members Using PDM', 'INV*', name)
        if 'OUTSIDE' in rows:
            raise AssertionError('Member selection was widened')
    press(F12, MAIN)
    view = press(b"WRKLIB LIB('QGPL')\r", 'Work with Libraries', 'QGPL', 'Bottom')
    if any(line.strip() == 'QSYS' for line in view.splitlines()):
        raise AssertionError('Library selection was widened')
    press(F12, MAIN)
    if user == 'alice':
        request = b'DSPPFM FILE(CASHBOOK) LIB(QGPL) LOCK(*UPDATE)\r'
        press(request, 'DSPPFM', 'CPF0001', '25P01', 'commitment control')
        press(F1, 'Cause:', 'Recovery:', 'STRCMTCTL', 'ROLLBACK')
        press(F12, 'DSPPFM', '25P01')
        press(F12, MAIN)
        screen.execute('STRCMTCTL', 'Commitment control started')
        press(request, 'QGPL/CASHBOOK', 'LOCK(*UPDATE)', 'FIRST', 'SECOND')
        press(F12, MAIN)
        screen.execute('ROLLBACK', 'Changes rolled back')
        press(b'DSPPFM FILE(QGPL/CASHBOOK)\r', '2=Edit', 'committed', 'FIRST')
        press(b'2', 'Edit record values', 'FIRST')
        admin('WRTPFM', 'FILE(QGPL/CASHBOOK)', 'RRN(1)', """VALUES('{"DATA":"Changed"}')""")
        press(b'\r', 'DSPPFM', '02000')
        press(F1, 'Cause:', 'Recovery:', 'F5', 'current data')
        press(F12, 'DSPPFM', '02000')
        press(F5, 'FIRST', 'Changed')
        press(F12, MAIN)


# The debugger may disclose the qualified RPG variable even without its value.
NET_VARIABLE = re.compile(r'(?<![A-Z0-9_.])WORK\.NET(?![A-Z0-9_.])', re.IGNORECASE)
INVOICE = 'QGPL/INVOICE'
PROGRAM = (f'OBJ({INVOICE})', 'OBJTYPE(*PGM)')


def prepare_invoice(admin, guest):
    """Compile the actual distributed RPG example in the disposable catalog."""
    file = 'FILE(QGPL/DEVSRC)'
    spec = file, 'MBR(INVOICE)'
    admin('CRTSRCPF', file)
    admin('ADDPFM', *spec, 'SRCTYPE(RPGLE)')
    revision, = re.findall(r'\b[a-f0-9]{64}\b', admin('L400SRC', 'OP(READ)', *spec))
    source = guest('cat', '/opt/l400/rpg/probes/free.rpgle')
    admin('L400SRC', 'OP(WRITE)', *spec, "CONTENT('" + source.replace("'", "''") + "')",
          f'REVISION({revision})')
    admin('CRTRPGPGM', f'PGM({INVOICE})', 'SRCFILE(QGPL/DEVSRC)', 'SRCMBR(INVOICE)',
          'PARMVAR(PRICE QTY)', 'RESULTVAR(TOTAL)')
    for user in ['ALICE', 'BOB']:
        admin('GRTOBJAUT', 'OBJ(QGPL/DEVSRC)', 'OBJTYPE(*FILE)', f'USER({user})', 'AUT(*USE)')
        admin('GRTOBJAUT', *PROGRAM, f'USER({user})', 'AUT(*USE)')


def debug_invoice(screen, admin, user):
    """Distinguish ordinary program authority from inspection on the same SSH job."""
    def press(keys, *required):
        screen.send(keys)
        return screen.see(str(required), lambda text: all(item in text for item in required))

    call = f'CALL PGM({INVOICE}) PARM(12.50 3)'
    screen.execute(call, 'TOTAL=37.50')
    inspect = (call + ' DSPMODE(*CHANNEL) BRKPT(16)\r').encode()
    refused = press(inspect, 'Command Entry', 'CPF0001', '*ALL')
    if 'Native RPG Debug' in refused or NET_VARIABLE.search(refused):
        raise AssertionError('Ordinary program authority exposed a live snapshot')
    press(F12, MAIN)
    who = f'USER({user.upper()})'
    admin('GRTOBJAUT', *PROGRAM, who, 'AUT(*ALL)')
    press(inspect, 'Native RPG Debug', 'Scope    *MAIN', 'PRICE', '12.50')
    press(F1, 'DSPF help / validation', 'F6 runs one statement')
    press(b'\r', 'Native RPG Debug', 'PRICE')
    press(F6, 'Scope    AMOUNT', 'Work.Net=Unit*Count')
    screen.send(F5)
    screen.see('Invoice breakpoint and typed net value',
               lambda text: 'Breakpoint YES' in text and invoice_debug_value(text.splitlines()))
    press(F5, 'Command Entry', 'TOTAL=37.50')
    press(F12, MAIN)
    press(inspect, 'Native RPG Debug', 'PRICE')
    admin('RVKOBJAUT', *PROGRAM, who, 'AUT(*ALL)')
    stopped = press(F5, 'Command Entry', 'CPF0001')
    if 'TOTAL=37.50' in stopped or 'Native RPG Debug' in stopped or NET_VARIABLE.search(stopped):
        raise AssertionError('Debug continued after program authority was revoked')
    press(F12, MAIN)


@unittest.skipUnless(os.environ.get('L400_CONTAINER_TEST_IMAGE'), 'Set L400_CONTAINER_TEST_IMAGE to a local image')
class ContainerSSH(unittest.TestCase):
    def test_multiuser_restart_and_replacement(self):
        proof = Exercise(os.environ['L400_CONTAINER_TEST_IMAGE'],
                         os.environ.get('L400_CONTAINER_TEST_RECEIPT'),
                         os.environ.get('L400_CONTAINER_TEST_ARCHIVE_SHA256'))
        with tempfile.TemporaryDirectory() as work, ExitStack() as cleanup:
            directory = Path(work)
            keys = directory / 'keys'
            keys.mkdir()
            for user in ['alice', 'bob']:
                subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', directory / user], check=True)
                (directory / (user + '.pub')).rename(keys / (user + '.pub'))
            with socket.socket() as probe:
                probe.bind(('127.0.0.1', 0))
                port = str(probe.getsockname()[1])
            name = 'linux400-test-' + secrets.token_hex(10)
            env = dict(os.environ, L400_IMAGE=os.environ['L400_CONTAINER_TEST_IMAGE'],
                       L400_PUBLIC_KEYS=str(keys), L400_SSH_PORT=port)

            def compose(*args):
                return subprocess.check_output(['docker', 'compose', '--env-file', '/dev/null',
                                                '-f', ROOT / 'compose.yaml', '-p', name, *args],
                                               env=env, text=True, timeout=210)

            def guest(*args):
                return compose('exec', '-T', 'linux400', *args)

            def sql(statement):
                return guest('/usr/libexec/postgresql19/psql', '-h', '/run/l400/pg',
                             '-U', 'postgres', '-d', 'linux400', '-XAt', '-v', 'ON_ERROR_STOP=1',
                             '-c', statement).strip()

            def admin(*args):
                return guest('env', 'L400_RUNTIME_SOCKET=/run/l400/runtime.sock',
                             '/opt/l400/bin/l400cmd', *args)

            def ssh(user, key, *, tty=True):
                return ['ssh', '-F', '/dev/null', '-p', port, '-o', 'BatchMode=yes', '-o',
                        'IdentitiesOnly=yes', '-o', 'StrictHostKeyChecking=yes',
                        '-o', 'GlobalKnownHostsFile=/dev/null', '-o', 'ConnectTimeout=8',
                        '-o', f'UserKnownHostsFile={directory}/known_hosts',
                        '-i', str(directory / key), '-tt' if tty else '-T', user + '@127.0.0.1']

            menu = 'QGPL/TOOLS'
            target = [f'OBJ({menu})', 'OBJTYPE(*MENU)', 'USER(BOB)']
            title = 'Dispatch desk'

            def exercise(alice_key):
                restored = alice_key != 'alice'
                with ExitStack() as sessions:
                    active = {}
                    for user, cols, rows in [('alice', 80, 24), ('bob', 132, 27)]:
                        custom = restored and user == 'bob'
                        args = ssh(user, alice_key if user == 'alice' else user)
                        view, short = sessions.enter_context(terminal(args, user, cols, rows, title if custom else MAIN))
                        if custom:
                            view.send(b'1\r')
                            view.see('dispatch option', lambda s: 'Work with Active Jobs' in s and '3=Hold' in s)
                            view.send(F12)
                            view.see('same dispatch menu', lambda s: title in s and 'Display my jobs' in s)
                            admin('RVKOBJAUT', *target, 'AUT(*ALL)')
                            view.send(b'1\r')
                            view.see('revoked menu returns to main',
                                     lambda s: MAIN in s and 'CPF9802' in s and title not in s)
                            view.send(F1)
                            view.see('revocation help',
                                     lambda s: all(word in s for word in
                                                   ('CPF9802', 'Cause:', 'Recovery:', 'WRKOBJ')))
                            view.send(F12)
                            view.see('close help without reopening the revoked menu',
                                     lambda s: MAIN in s and 'CPF9802' in s and title not in s)
                        navigation(view, user, short)
                        if not restored:
                            selections(view, admin, user)
                            debug_invoice(view, admin, user)
                        if not restored and user == 'alice':
                            journal_review(view)
                            self.assertEqual(sql("SELECT count(*) FROM l400_catalog.object_audit "
                                                 "WHERE operation='JRNRECOVER' AND actor_uid=10000"), '1')
                            reviewed = int(sql("SELECT id FROM l400_catalog.objects "
                                               "WHERE library='QTEMP' AND name='REVIEW' "
                                               f"AND scope LIKE '{short}%'"))
                            self.assertEqual(sql(f'SELECT "key" FROM l400_data.pf_{reviewed}'), 'FIRST')
                        if user == 'bob' and not restored:
                            uid = int(guest('id', '-u', 'bob'))
                            view.execute(f'CHGUSRPRF USRPRF(*CURRENT) UID({uid}) INLMNU({menu}) CONFIRM(*YES)',
                                         f'Initial menu {menu}')
                        view.execute(f'CRTDTAARA DTAARA(QTEMP/LOCAL) TYPE(*CHAR) LEN(7) VALUE({user.upper()})',
                                     'CPF0000 Data area created')
                        jobs = guest('ls', '-1', '/l400/.jobs').splitlines()
                        job, = [item for item in jobs if item.startswith(short)]
                        self.assertRegex(job, r'^[0-9a-fA-F]{32}$')
                        active[user] = view, job
                    self.assertNotEqual(active['alice'][1], active['bob'][1])
                    for user, (view, job) in active.items():
                        view.execute('RTVDTAARA DTAARA(QTEMP/LOCAL)', 'CPF0000 ' + user.upper())
                        guest('test', '-d', f'/l400/.jobs/{job}/QTEMP')
                        view.send(b'SIGNOFF\r')
                        self.assertEqual(view.proc.wait(timeout=12), 0)
                        self.assertNotIn(job, guest('ls', '-1', '/l400/.jobs').splitlines())
                        self.assertEqual(sql(f"SELECT count(*) FROM l400_catalog.objects WHERE scope='{job}'"), '0')
                for user in ['alice', 'bob', 'qsecofr', 'root']:
                    result = subprocess.run([*ssh(user, alice_key), 'id'], capture_output=True, timeout=15)
                    self.assertEqual(result.returncode, 1 if user == 'alice' else 255)
                    self.assertNotIn(b'uid=', result.stdout)
                result = subprocess.run(ssh('alice', alice_key, tty=False),
                                        stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
                self.assertEqual(result.returncode, 1)
                self.assertIn(b'interactive terminal', result.stderr)
                if restored:
                    result = subprocess.run([*ssh('alice', 'alice'), 'id'], capture_output=True, timeout=15)
                    self.assertEqual(result.returncode, 255)
                    self.assertIn(b'Permission denied', result.stderr)

            start = ['up', '-d', '--pull', 'never', '--wait', '--wait-timeout', '120']
            cleanup.callback(compose, 'down', '--volumes')
            compose(*start)
            proof.observe(compose)
            host = guest('cat', '/etc/l400/ssh_host_ed25519_key.pub')
            (directory / 'known_hosts').write_text(f'[127.0.0.1]:{port} {host}')
            admin('CRTMNU', f'MENU({menu})', f"TEXT('{title}')",
                  """OPTIONS('[{"number":1,"label":"Display my jobs","command":"WRKACTJOB"}]')""")
            admin('GRTOBJAUT', *target, 'AUT(*USE)')
            prepare_invoice(admin, guest)
            admin('ADDPFM', 'FILE(QGPL/DEVSRC)', 'MBR(OUTSIDE)', 'SRCTYPE(CLP)')
            self.assertEqual(sql('SHOW track_commit_timestamp'), 'on')
            admin('CRTPF', 'FILE(QGPL/CASHBOOK)')
            for value in ['FIRST', 'SECOND']:
                admin('WRTPFM', 'FILE(QGPL/CASHBOOK)',
                      """VALUES('{"KEY":"%s","DATA":"committed"}')""" % value)
            admin('L400JRNRCV', 'FILE(QGPL/CASHBOOK)', 'OP(CREATE)', 'RCV(CLOSEDAY)')
            admin('GRTOBJAUT', 'OBJ(QGPL/CASHBOOK)', 'OBJTYPE(*FILE)', 'USER(ALICE)', 'AUT(*ALL)')
            exercise('alice')
            admin('CRTLIB', 'LIB(PERSIST)')
            sql('CREATE TABLE public.restart_proof(k int PRIMARY KEY); INSERT INTO public.restart_proof VALUES (400)')
            compose('stop')
            compose(*start, '--no-recreate')
            proof.observe(compose)
            compose('stop')
            subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', directory / 'replacement'],
                           check=True)
            (directory / 'replacement.pub').replace(keys / 'alice.pub')
            compose(*start, '--force-recreate')
            proof.observe(compose)
            self.assertEqual(guest('cat', '/etc/l400/ssh_host_ed25519_key.pub'), host)
            self.assertEqual(sql('SELECT k FROM public.restart_proof'), '400')
            guest('test', '-d', '/l400/PERSIST')
            exercise('replacement')
        proof.finish()


if __name__ == '__main__':
    unittest.main()
