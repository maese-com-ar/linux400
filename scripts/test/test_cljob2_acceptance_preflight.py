#!/usr/bin/env python3
"""CLJOB2 own reviewed host preflight without PostgreSQL or credentials.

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
    report = {'state': 'RUNNING', 'scope': 'Real CLJOB2 publication, wire gate and linked own Resource admission; no database or credentials',
              'checks': [], 'runtime_sha256': digest(args.runtime), 'bootstrap_sha256': digest(args.bootstrap),
              'database_configured': False, 'credentials_created': False, 'initial_available': initial,
              'minimum_available': initial, 'maximum_growth': 64 * 1024**2, 'minimum_final': 5 * 1024**3,
              'deadline_seconds': 90, 'runtime_exits': [], 'fixture_host_sha256': digest(args.fixture_host)}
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

    def start(label, service_id=None):
        nonlocal child, session
        if stop.is_set():
            raise RuntimeError(guard_reason)
        with (work / (label + '.log')).open('w') as log:
            command = [str(args.runtime)] if service_id is None else [str(args.fixture_host), 'serve', '--service-id', service_id]
            child = subprocess.Popen(command + ['--root', str(root), '--socket', str(socket),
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

    try:
        from runtime_g06_cljob2_probe import prepare, admit
        metadata = json.loads(subprocess.check_output([str(args.fixture_host), 'describe'], env=env, timeout=10))
        check('fixed fixture description is metadata only', metadata['metadata_only'])
        check('fixture does not enable CLJOB2 wire PARM', metadata['wire_cljob2_parm_enabled'], False)
        with (evidence / 'bootstrap.log').open('w') as log:
            status = subprocess.run([str(args.bootstrap), '--root', str(root), '--quiet'], env=env, stdout=log, stderr=log, timeout=20).returncode
        check('existing bootstrap prepares only the new private namespace', status, 0)
        subprocess.run([str(args.fixture_host), 'prepare', '--root', str(root)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True, timeout=10)
        package = snapshot(root / 'QGPL/CLPPKG')
        rejected = subprocess.run([str(args.fixture_host), 'prepare', '--root', str(root)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)
        check('repeated metadata preparation refuses existing construction', rejected.returncode != 0)
        check('refused preparation preserves existing bytes OBJID and grants', snapshot(root / 'QGPL/CLPPKG'), package)
        start('publication-runtime')
        service_id = prepare(session, check, metadata, lambda name: snapshot(root / 'QGPL' / name))
        report['service_id'] = service_id
        report['contract'] = metadata['contract']
        stop_runtime()
        start('reviewed-fixture-runtime', service_id)
        unadmitted = Session(socket)
        job_id = unadmitted.info['job_id']
        try:
            before = unadmitted.call('CALL', 'PGM(QGPL/CLCALL)', 'PARM(0 1)', succeeds=False)
        finally:
            unadmitted.close()
        def rejected_job_closed():
            try:
                return json.loads((root / '.interactive-logs' / (job_id + '.json')).read_text()).get('closure') is True
            except (FileNotFoundError, json.JSONDecodeError):
                return False
        wait_until(rejected_job_closed, 'unadmitted Job durable closure', 5)
        check('metadata alone does not admit the linked own caller', True)
        admit(session, check, metadata['contract'])
        failed = session.call('CALL', 'PGM(QGPL/CLCALL)', 'PARM(0 1)', succeeds=False)
        check('admitted caller without shared SQL fails closed', 'SQL' in failed['message'] or 'database' in failed['message'].lower())
        check('administrative admission changes the rejection boundary', before['message'] != failed['message'])
        report['no_database_error'] = failed['message']
        stop_runtime()
        report['state'] = 'PASS_CLJOB2_NO_DATABASE_PREFLIGHT'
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
    return 0 if report['state'] == 'PASS_CLJOB2_NO_DATABASE_PREFLIGHT' else 1


if __name__ == '__main__':
    raise SystemExit(main())
