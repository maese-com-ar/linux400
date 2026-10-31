#!/usr/bin/env python3
"""Explicit CL-only own host qualification without any SQL/display driver or credentials.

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
            'authority_sha256': hashlib.sha256(os.getxattr(path, 'user.l400.auth')).hexdigest(),
            'attribute': os.getxattr(path, 'user.l400.objattr').decode(),
            'authority_manifest_sha256': hashlib.sha256(os.getxattr(path, 'user.l400.auth.manifest')).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ['runtime', 'bootstrap', 'library-dir', 'fixture-host', 'work-dir', 'evidence']:
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--cooperative-shutdown', action='store_true',
                        help='Use the fixture Service with an owned stdin shutdown pipe; send no signals')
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
    report = {'state': 'RUNNING', 'scope': 'Actual CL-only Resource caller frame, aliases/literals, authority/quotas and own wire; normal wire stays closed, no SQL/display/credential',
              'checks': [], 'runtime_sha256': digest(args.runtime), 'bootstrap_sha256': digest(args.bootstrap),
              'database_configured': False, 'credentials_created': False, 'initial_available': initial,
              'minimum_available': initial, 'maximum_growth': 64 * 1024**2, 'minimum_final': 5 * 1024**3,
              'deadline_seconds': 90, 'runtime_exits': [], 'fixture_host_sha256': digest(args.fixture_host), 'cooperative_shutdown': args.cooperative_shutdown,
              'ordinary_phase_uses_fixture_service': args.cooperative_shutdown}
    child = None
    session = None
    peers = []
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
                    if args.cooperative_shutdown:
                        child.stdin.close()
                    else:
                        os.killpg(child.pid, signal.SIGTERM)
                return

    watcher = threading.Thread(target=monitor, daemon=True)
    watcher.start()
    socket = work / 'runtime.sock'
    config = work / 'toolchain.json'
    with open(config, 'x', opener=lambda path, flags: os.open(path, flags, 0o600)) as stream:
        stream.write(json.dumps({'library_directory': str(args.library_dir.absolute())}))

    def start(label, service_id=None, candidate=False, direct=False):
        nonlocal child, session
        if stop.is_set():
            raise RuntimeError(guard_reason)
        with (work / (label + '.log')).open('w') as log:
            command = [str(args.fixture_host), 'serve'] if args.cooperative_shutdown or candidate or service_id is not None else [str(args.runtime)]
            if args.cooperative_shutdown:
                command += ['--shutdown-stdin']
            if service_id is not None:
                command += ['--service-id', service_id]
            if direct:
                command += ['--candidate-ingress']
            child = subprocess.Popen(command + ['--root', str(root), '--socket', str(socket),
                                      '--toolchain-config', str(config)], env=env,
                                     stdout=log, stderr=log, start_new_session=True,
                                     stdin=subprocess.PIPE if args.cooperative_shutdown else None)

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
        if args.cooperative_shutdown:
            child.stdin.close()
        else:
            child.terminate()
        status = child.wait(timeout=10)
        report['runtime_exits'].append(status)
        child = None
        check('runtime closes cleanly ' + str(len(report['runtime_exits'])), status, 0)
        check('runtime retires its own socket ' + str(len(report['runtime_exits'])), not socket.exists())

    def closed_job(job):
        try:
            return json.loads((root / '.interactive-logs' / (job + '.json')).read_text()).get('closure') is True
        except (FileNotFoundError, json.JSONDecodeError):
            return False

    def peer():
        result = Session(socket)
        result.socket.settimeout(10)
        peers.append(result)
        return result

    def close_peer(value):
        value.close()
        wait_until(lambda: closed_job(value.info['job_id']), 'own peer durable closure', 5)

    try:
        from runtime_cl_only_probe import prepare, publish, admit, native
        metadata = json.loads(subprocess.check_output([str(args.fixture_host), 'describe'], env=env, timeout=10))
        check('CL-only manifest explicitly declares its own capability', metadata['cl_capability'])
        check('CL-only manifest declares no SQL or display', not metadata['sql_capability'] and not metadata['display_capability'])
        check('fixture metadata does not grant review or wire activation', metadata['metadata_only'] and not metadata['wire_cljob2_parm_enabled'])
        with (evidence / 'bootstrap.log').open('w') as log:
            status = subprocess.run([str(args.bootstrap), '--root', str(root), '--quiet'], env=env, stdout=log, stderr=log, timeout=20).returncode
        check('existing bootstrap prepares only the new private namespace', status, 0)
        start('ordinary-runtime')
        prepare(session, check, lambda name: snapshot(root / 'QGPL' / name))
        stop_runtime()
        subprocess.run([str(args.fixture_host), 'prepare', '--root', str(root)], env=env, capture_output=True, check=True, timeout=10)
        package = snapshot(root / 'QGPL/CLCPKG')
        repeat = subprocess.run([str(args.fixture_host), 'prepare', '--root', str(root)], env=env, capture_output=True, timeout=10)
        check('repeated own construction is refused without replacement', repeat.returncode != 0)
        check('construction refusal preserves catalog identity and grants', snapshot(root / 'QGPL/CLCPKG'), package)
        start('candidate-publication', candidate=True)
        service_id = publish(session, check, metadata)
        session.call('L400BNDSRV', 'SRVPGM(QGPL/CLCSRV)', f"CONTRACT({metadata['contract']})", 'ACTION(*PGM)', 'PGM(QGPL/CLDIRECT)', 'EXPORT(CL_REQUEST)')
        check('explicit context-only anchor is cataloged without native admission', True)
        from runtime_g06_cljob2_probe import WIRE_VECTORS
        closed_target = snapshot(root / 'QGPL/CLT4')
        for i, arguments in enumerate(WIRE_VECTORS):
            failed = session.call('CALL', 'PGM(QGPL/CLT4)', *arguments, succeeds=False)
            expected = 'CALL DSPMODE supports *NONE/*CHANNEL' if i == 6 else 'Resource caller frame'
            check(f'new core default wire gate{i} remains closed without opt-in', expected in failed['message'])
            check(f'new core default wire gate{i} preserves program identity/grants', snapshot(root / 'QGPL/CLT4'), closed_target)
            check(f'new core default wire gate{i} retains exact authenticated Job', failed['session']['job_id'], session.info['job_id'])
        report['actual_service_id'] = service_id
        report['contract'] = metadata['contract']
        stop_runtime()
        start('candidate-reviewed', service_id, direct=True)
        before_admit = peer()
        before_admit.call('CALL', 'PGM(QGPL/CLCCALL)', 'PARM(0 3)', succeeds=False)
        close_peer(before_admit)
        check('actual linked code still requires administrative admission', True)
        admit(session, check, metadata['contract'])
        host_log = work / 'candidate-reviewed.log'
        def observations():
            return [json.loads(line.split('CL_TEXT_OBSERVATION ', 1)[1]) for line in host_log.read_text().splitlines() if line.startswith('CL_TEXT_OBSERVATION ')]
        def latest():
            values = observations()
            if not values:
                raise AssertionError('No actual Resource entry observation')
            return values[-1]
        direct_replies = []
        for name, width in [('CLT4', 4), ('CLT2', 2)]:
            reply = session.call('CALL', f'PGM(QGPL/{name})', f'PARM((3 (*INT {width})) (3 (*INT {width})))')
            check(f'direct INT{width} uses exact authenticated Job', reply['session']['job_id'], session.info['job_id'])
            check(f'direct INT{width} returns message result without native copyout', reply['message'].count('CLOOP'), 3)
            check(f'direct INT{width} has no constant copyout tables', not reply.get('tables'))
            direct_replies.append(reply)
        check('direct ingress never enters the native producer', len(observations()), 0)
        alias_peer = peer()
        rejected = alias_peer.call('CALL', 'PGM(QGPL/CLT4)', 'PARM(&N &N)', succeeds=False)
        check('direct client aliases reject before creating variable storage', 'ForeignScope' in rejected['message'])
        rejected = alias_peer.call('CALL', 'PGM(QGPL/CLT2)', 'PARM((3 (*INT 4)) (3 (*INT 4)))', succeeds=False)
        check('direct width mismatch has no accepted tables', not rejected.get('tables'))
        recovered = alias_peer.call('CALL', 'PGM(QGPL/CLT4)', 'PARM((0 (*INT 4)) (0 (*INT 4)))')
        check('rejected invocation preserves the same retained Job without replay', recovered['session']['job_id'], alias_peer.info['job_id'])
        close_peer(alias_peer)
        quota_peer = peer()
        rejected = quota_peer.call('CALL', 'PGM(QGPL/CLTLIMIT)', 'PARM((3 (*INT 4)) (3 (*INT 4)))', succeeds=False)
        check('direct infinite control is bounded without output acceptance', not rejected.get('tables') and 'Capacity' in rejected['message'])
        close_peer(quota_peer)
        check('all direct variants still skip the native entry', len(observations()), 0)
        report['direct_ingress_replies'] = direct_replies
        for mode, count, after in [(0, 3, 1), (1, 3, 3), (6, 3, 1), (7, 3, 3), (0, 0, 1), (12, 3, 3), (13, 3, 3)]:
            native(session, check, mode, count, after, latest)
        for mode, fault, after in [(2, 'ForeignScope', 3), (3, 'TypeMismatch', 3), (4, 'DuplicateName', 3), (5, 'UnknownVariable', 3), (8, 'Capacity', 3), (9, 'TypeMismatch', 3), (10, 'TypeMismatch', 3), (11, 'Undeclared CL SQL capability', 1), (14, 'ForeignScope', 3), (15, 'TypeMismatch', 3), (16, 'TypeMismatch', 3), (17, 'Unsupported', 3), (18, 'Unsupported', 3)]:
            rejected = peer()
            count_before = len(observations())
            result = rejected.call('CALL', 'PGM(QGPL/CLCCALL)', f'PARM({mode} 3)', succeeds=False)
            check(f'mode{mode} enters the real producer once', len(observations()), count_before + 1)
            value = latest()
            check(f'mode{mode} rejects its actual typed capability fault', fault in value['outcome'])
            check(f'mode{mode} preserves only prior authorized caller writes', value['after'], after)
            check(f'mode{mode} cannot accept caught scalar or copyout', not result.get('tables'))
            close_peer(rejected)
        # The completion envelope comes from the real borrowed Session, not Request fields.
        expected_completion_jobs = {19: session.info['job_id'], 23: session.info['job_id']}
        for mode in [19, 23]:
            native(session, check, mode, 3, 3, latest)
        for mode in [20, 21, 22]:
            rejected = peer()
            expected_completion_jobs[mode] = rejected.info['job_id']
            result = rejected.call('CALL', 'PGM(QGPL/CLCCALL)', f'PARM({mode} 3)', succeeds=False)
            check(f'response mode{mode} cannot accept caught scalar or copyout', not result.get('tables'))
            close_peer(rejected)
        response_observations = [json.loads(line.split('CL_WIRE_RESPONSE ', 1)[1])
                                 for line in host_log.read_text().splitlines() if line.startswith('CL_WIRE_RESPONSE ')]
        check('all five new completion modes enter once', len(response_observations), 5)
        for value in response_observations:
            mode, response = value['mode'], value['response']
            check(f'response mode{mode} has exact completion CPF', response['code'], 'CPF0000' if mode in [19, 23] else 'CPF0001')
            check(f'response mode{mode} has no constant copyout tables', not response.get('tables'))
            check(f'response mode{mode} derives UID from actual kernel caller', response['session']['uid'], os.geteuid())
            check(f'response mode{mode} retains exact live Job identity', response['session']['job_id'], expected_completion_jobs[mode])
        check('successful envelopes retain outer authenticated Job',
              all(v['response']['session']['job_id'] == session.info['job_id'] for v in response_observations if v['mode'] in [19, 23]))
        report['completion_observations'] = response_observations
        sql_peer = peer()
        native(sql_peer, check, 0, 0, 1, latest)
        sql_peer.call('STRSQL', 'SELECT 1', succeeds=False)
        check('bound CL-only Job cannot gain an implicit SQL facade', True)
        close_peer(sql_peer)
        session.call('L400BNDSRV', 'SRVPGM(QGPL/CLCSRV)', f"CONTRACT({metadata['contract']})", 'ACTION(*REVOKE)')
        revoked = peer()
        count_before = len(observations())
        revoked.call('CALL', 'PGM(QGPL/CLCCALL)', 'PARM(0 3)', succeeds=False)
        check('revoked actual provider cannot enter again', len(observations()), count_before)
        close_peer(revoked)
        denied_direct = peer()
        rejected = denied_direct.call('CALL', 'PGM(QGPL/CLT4)', 'PARM((3 (*INT 4)) (3 (*INT 4)))', succeeds=False)
        check('revoked actual context provider prevents direct entry and success tables', not rejected.get('tables'))
        close_peer(denied_direct)
        report['entry_observations'] = observations()
        report['pure_resource_entry_executed'] = True
        report['sql_driver_or_session_created'] = False
        stop_runtime()
        report['state'] = 'PASS_CL_ONLY_NO_DATABASE'

    except Exception as error:
        report['state'] = 'FAILED'
        report['error'] = str(error)
    finally:
        for own_peer in peers:
            own_peer.close()
        if session is not None:
            session.close()
        if child is not None and child.poll() is None:
            if args.cooperative_shutdown:
                child.stdin.close()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    report['state'] = 'FAILED'
                    report['error'] = 'Cooperative shutdown incomplete; no signal or root deletion permitted'
                    raise
            else:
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
    return 0 if report['state'] == 'PASS_CL_ONLY_NO_DATABASE' else 1


if __name__ == '__main__':
    raise SystemExit(main())
