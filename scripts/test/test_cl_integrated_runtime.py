#!/usr/bin/env python3
"""Current-UID CLJOB1 daemon consumer without a database or credentials.

Uses only a newly owned fixture, existing bootstrap/native-library selectors,
and the supplied runtime. It neither compiles dependencies nor downloads images.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import threading
import time

from test_runtime_database import Session, wait_until


def digest(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def available(path):
    st = os.statvfs(path)
    return st.f_bavail * st.f_frsize


def snapshot(path):
    st = path.stat()
    return {'inode': st.st_ino, 'device': st.st_dev, 'bytes': st.st_size,
            'sha256': digest(path), 'objid': os.getxattr(path, 'user.l400.id').decode(),
            'authority_sha256': hashlib.sha256(os.getxattr(path, 'user.l400.auth')).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ['runtime', 'bootstrap', 'library-dir', 'work-dir', 'evidence']:
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--expect-return', action='store_true')
    parser.add_argument('--expect-known-control', action='store_true')
    parser.add_argument('--expect-jobparm', action='store_true')
    args = parser.parse_args()
    work, evidence = args.work_dir.absolute(), args.evidence.absolute()
    assert not work.exists() and not evidence.exists(), 'Never adopt an existing fixture or evidence'
    assert not evidence.is_relative_to(work), 'Evidence must survive fixture cleanup'
    initial = available(work.parent)
    assert initial >= 5 * 1024**3 + 64 * 1024**2, 'Private fixture requires its measured budget above the existing floor'
    work.mkdir(mode=0o700)
    evidence.mkdir(mode=0o700)
    owned_inode = work.stat().st_ino
    marker = os.urandom(16).hex()
    (work / 'owner-nonce').write_text(marker)
    root = work / 'root'
    root.mkdir(mode=0o700)
    env = os.environ.copy()
    env.pop('ORACLE_SSH_PRIVATE_KEY', None)
    for key in ['L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD']:
        env.pop(key, None)
    env.update(L400_ROOT=str(root), L400_RUN_DIR=str(work / 'run'), TMPDIR=str(work))
    report = {'state': 'RUNNING', 'scope': 'Real current-UID Unix daemon/source compiler/CLJOB1 CALL, no database',
              'checks': [], 'runtime_sha256': digest(args.runtime), 'bootstrap_sha256': digest(args.bootstrap),
              'database_configured': False, 'credentials_created': False, 'initial_available': initial,
              'minimum_available': initial, 'maximum_growth': 64 * 1024**2, 'minimum_final': 5 * 1024**3,
              'deadline_seconds': 90, 'return_selected': args.expect_return,
              'parameter_format_selected': args.expect_jobparm, 'runtime_exits': []}
    child = None
    session = None
    started = time.monotonic()
    finished = threading.Event()
    stop = threading.Event()
    guard_reason = []

    def save():
        (evidence / 'result.json').write_text(json.dumps(report, indent=2) + '\n')

    def check(label, actual, expected=True):
        if actual != expected:
            raise AssertionError(f'{label}: {actual!r} != {expected!r}')
        report['checks'].append(label)
        print('PASS', label, flush=True)
        save()

    def monitor():
        while not finished.wait(0.1):
            n = available(work.parent)
            report['minimum_available'] = min(report['minimum_available'], n)
            reason = None
            if n < report['minimum_final'] or initial - n >= report['maximum_growth']:
                reason = 'fixture capacity'
            if time.monotonic() - started >= report['deadline_seconds']:
                reason = 'fixture deadline'
            if reason:
                guard_reason.append(reason)
                stop.set()
                if child is not None and child.poll() is None:
                    os.killpg(child.pid, signal.SIGTERM)
                return

    watcher = threading.Thread(target=monitor, daemon=True)
    watcher.start()
    socket = work / 'runtime.sock'
    config = work / 'toolchain.json'
    config.write_text(json.dumps({'library_directory': str(args.library_dir.absolute())}))
    config.chmod(0o600)

    def start(label):
        nonlocal child, session
        if stop.is_set():
            raise RuntimeError(guard_reason)
        with (work / (label + '.log')).open('w') as log:
            child = subprocess.Popen([str(args.runtime), '--root', str(root), '--socket', str(socket),
                                      '--toolchain-config', str(config)], env=env,
                                     stdout=log, stderr=log, start_new_session=True)

        def ready():
            if child.poll() is not None:
                raise RuntimeError((work / (label + '.log')).read_text())
            return socket.exists() and 'runtime ready' in (work / (label + '.log')).read_text()

        wait_until(ready, 'private runtime startup', 15)
        session = Session(socket)
        session.socket.settimeout(10)
        check(label + ' authenticates current kernel UID', session.info['uid'], os.geteuid())

    def stop_runtime():
        nonlocal child, session
        job = session.info['job_id']
        session.close()
        session = None

        def closed():
            try:
                return json.loads((root / '.interactive-logs' / (job + '.json')).read_text()).get('closure') is True
            except (FileNotFoundError, json.JSONDecodeError):
                return False

        wait_until(closed, 'durable interactive job closure', 5)
        check('interactive job closed durably ' + str(len(report['runtime_exits']) + 1), True)
        child.terminate()
        status = child.wait(timeout=10)
        report['runtime_exits'].append(status)
        child = None
        check('runtime closes cleanly ' + str(len(report['runtime_exits'])), status, 0)
        check('runtime retires its own socket ' + str(len(report['runtime_exits'])), not socket.exists())

    def publish(program, source, *, replace=False, succeeds=True, parameterized=False):
        document = session.call('L400SRC', 'OP(READ)', 'FILE(QGPL/CLSOURCE)', 'MBR(MAIN)', structured=True)
        revision = document['tables'][0]['rows'][0][1]
        quote = "'" + source.replace("'", "''") + "'"
        session.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CLSOURCE)', 'MBR(MAIN)',
                     f'REVISION({revision})', f'CONTENT({quote})')
        options = ['REPLACE(*YES)'] if replace else []
        return session.call('CRTCLPGM', f'PGM(QGPL/{program})', 'SRCFILE(QGPL/CLSOURCE)',
                            'SRCMBR(MAIN)', 'L400CTX(*JOBPARM)' if parameterized else 'L400CTX(*JOB)',
                            *options, succeeds=succeeds)

    try:
        with (evidence / 'bootstrap.log').open('w') as log:
            status = subprocess.run([str(args.bootstrap), '--root', str(root), '--quiet'],
                                    env=env, stdout=log, stderr=log, timeout=20).returncode
        check('existing bootstrap prepares only the new private namespace', status, 0)
        start('first-runtime')
        first_job = session.info['job_id']
        session.call('CRTSRCPF', 'FILE(QGPL/CLSOURCE)')
        session.call('ADDPFM', 'FILE(QGPL/CLSOURCE)', 'MBR(MAIN)', 'SRCTYPE(CLP)')
        good = "PGM\nSNDPGMMSG MSG('same caller: it''s é')\nENDPGM\n"
        publish('CLGOOD', good)
        program = root / 'QGPL/CLGOOD'
        original = snapshot(program)
        check('authenticated source compiler publishes explicit CLJOB1', os.getxattr(program, 'user.l400.objattr'), b'CLJOB1')
        called = session.call('CALL', 'PGM(QGPL/CLGOOD)')
        check('real daemon returns the exact literal', called['message'], "[L400 SNDPGMMSG] same caller: it's é\n")
        check('CALL preserves the authenticated job', called['session']['job_id'], first_job)
        denied_parameters = session.call('CALL', 'PGM(QGPL/CLGOOD)', "PARM('3')", succeeds=False)
        check('wire PARM remains explicitly rejected', 'no parameters' in denied_parameters['message'])
        check('rejected PARM preserves the selected program', snapshot(program), original)
        publish('CLGOOD', 'PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nENDPGM\n', replace=True, succeeds=False)
        check('parameter source remains rejected without replacing the object', snapshot(program), original)
        view = session.call('DSPPGM', 'PGM(QGPL/CLGOOD)', structured=True)
        check('DSPPGM identifies the integrated context', 'CLJOB1' in view['tables'][0]['rows'][0][2])
        publish('CLGOOD', 'PGM\nCALL PGM(QGPL/OTHER)\nENDPGM\n', replace=True, succeeds=False)
        check('rejected source replacement preserves bytes OBJID and grants', snapshot(program), original)
        check('published program survives later source edits', 'same caller' in session.call('CALL', 'PGM(QGPL/CLGOOD)')['message'])
        publish('CLNOSQL', "PGM\nRUNSQL SQL('UPDATE absent SET x=1')\nSNDPGMMSG MSG('never')\nENDPGM\n")
        denied = session.call('CALL', 'PGM(QGPL/CLNOSQL)', succeeds=False)
        check('SQL without a configured shared adapter fails closed', 'configured shared data adapter' in denied['message'])
        check('failed SQL publishes no later success message', 'never' not in denied['message'])
        check('same job remains usable after the explicit rejection', session.call('SESSION')['session']['job_id'], first_job)
        if args.expect_return:
            publish('CLRETURN', "PGM\nSNDPGMMSG MSG('before')\nRETURN\nRUNSQL SQL('UPDATE absent SET x=1')\nSNDPGMMSG MSG('after')\nENDPGM\n")
            returned = session.call('CALL', 'PGM(QGPL/CLRETURN)')
            check('RETURN skips following SQL and message in the actual daemon', returned['message'], '[L400 SNDPGMMSG] before\n')
            check('RETURN returns to the same caller job', returned['session']['job_id'], first_job)
            check('caller continues after RETURN', 'same caller' in session.call('CALL', 'PGM(QGPL/CLGOOD)')['message'])
            before = snapshot(root / 'QGPL/CLRETURN')
            publish('CLRETURN', 'PGM\nRETURN\nCALL PGM(QGPL/OTHER)\nENDPGM\n', replace=True, succeeds=False)
            check('RETURN does not hide unsupported source during validation', snapshot(root / 'QGPL/CLRETURN'), before)
        if args.expect_known_control:
            controls = [
                ("PGM\nDCL VAR(&N) TYPE(*INT) VALUE(3)\nCHGVAR VAR(&N) VALUE(&N * 2 - 1)\nIF COND(*NOT (&N NE 5) *AND 1 EQ 1) THEN(SNDPGMMSG MSG('chosen'))\nELSE CMD(SNDPGMMSG MSG('wrong'))\nENDPGM", '[L400 SNDPGMMSG] chosen\n'),
                ("PGM\nDCL VAR(&N) TYPE(*INT) VALUE(3)\nDOWHILE COND(&N GT 0)\nSNDPGMMSG MSG('loop')\nCHGVAR VAR(&N) VALUE(&N - 1)\nENDDO\nENDPGM", '[L400 SNDPGMMSG] loop\n' * 3),
                ("PGM\nDCL VAR(&N) TYPE(*INT)\nDOWHILE COND(&N GT 0)\nRUNSQL SQL('UPDATE absent SET x=1')\nENDDO\nSNDPGMMSG MSG('done')\nENDPGM", '[L400 SNDPGMMSG] done\n'),
                ("PGM\nDCL VAR(&N) TYPE(*INT) VALUE(3)\nDOWHILE COND(&N GT 0)\nSNDPGMMSG MSG('before')\nRETURN\nENDDO\nRUNSQL SQL('UPDATE absent SET x=1')\nENDPGM", '[L400 SNDPGMMSG] before\n'),
            ]
            for index, (source, expected) in enumerate(controls):
                name = f'CLCTL{index}'
                publish(name, source)
                result = session.call('CALL', f'PGM(QGPL/{name})')
                check(f'known control {index} exact output in real daemon', result['message'], expected)
                check(f'known control {index} retains the same caller', result['session']['job_id'], first_job)
        if args.expect_jobparm:
            publish('CLPARM', 'PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE(&N + 1)\nENDPGM', parameterized=True)
            parameter_program = root / 'QGPL/CLPARM'
            parameter_snapshot = snapshot(parameter_program)
            check('explicit JOBPARM publishes CLJOB2 in the actual daemon', os.getxattr(parameter_program, 'user.l400.objattr'), b'CLJOB2')
            check('CLJOB2 has its versioned source header', parameter_program.read_bytes().startswith(b'L400CLJOB2\n'))
            parameter_view = session.call('DSPPGM', 'PGM(QGPL/CLPARM)', structured=True)
            check('DSPPGM identifies the Resource-only parameter context', 'CLJOB2' in parameter_view['tables'][0]['rows'][0][2])
            for raw in [(), ('PARM((3 (*INT 4)))',)]:
                denied = session.call('CALL', 'PGM(QGPL/CLPARM)', *raw, succeeds=False)
                check('CLJOB2 wire CALL stays closed ' + str(bool(raw)), 'authenticated Resource caller frame' in denied['message'])
            publish('CLPARM', 'PGM\nENDPGM', replace=True, succeeds=False, parameterized=True)
            check('failed parameter recompile preserves bytes OBJID and grants', snapshot(parameter_program), parameter_snapshot)
        stop_runtime()
        check('clean shutdown preserves the cataloged program', snapshot(program), original)
        start('second-runtime')
        check('reopen creates a distinct authenticated job', session.info['job_id'] != first_job)
        check('reopened daemon calls the same compiled object', 'same caller' in session.call('CALL', 'PGM(QGPL/CLGOOD)')['message'])
        check('reopen preserves original program identity and bytes', snapshot(program), original)
        if args.expect_jobparm:
            check('reopen preserves the parameter artifact identity and bytes', snapshot(parameter_program), parameter_snapshot)
            reopened = session.call('DSPPGM', 'PGM(QGPL/CLPARM)', structured=True)
            check('reopened daemon validates CLJOB2 without native fallback', 'CLJOB2' in reopened['tables'][0]['rows'][0][2])
        stop_runtime()
        report['state'] = 'PASS_NO_DATABASE_CL_RUNTIME'
    except Exception as error:
        report['state'] = 'FAILED'
        report['error'] = str(error)
    finally:
        if session is not None:
            session.close()
        if child is not None and child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait(timeout=5)
        finished.set()
        watcher.join(timeout=2)
        for path in work.glob('*.log'):
            shutil.copyfile(path, evidence / path.name)
        report.update(elapsed_seconds=time.monotonic() - started, guard_reason=guard_reason,
                      fixture_children_closed=child is None or child.poll() is not None)
        assert work.stat().st_ino == owned_inode and (work / 'owner-nonce').read_text() == marker
        shutil.rmtree(work)
        report.update(fixture_removed=not work.exists(), final_available=available(work.parent))
        if guard_reason:
            report['state'] = 'FAILED'
        save()
        print(json.dumps({k: report[k] for k in ['state', 'elapsed_seconds', 'fixture_children_closed', 'fixture_removed', 'final_available']}), flush=True)
    return 0 if report['state'] == 'PASS_NO_DATABASE_CL_RUNTIME' else 1


if __name__ == '__main__':
    raise SystemExit(main())
