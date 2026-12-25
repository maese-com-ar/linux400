#!/usr/bin/env python3
"""Pure typed-text Resource contract diagnostic; never claims successful execution.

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
    report = {'state': 'RUNNING', 'scope': 'Current no-SQL Resource contract rejection plus existing closed pure-CL execution and wire rejection; no DB/credential or successful typed Resource call',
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
        from runtime_g06_cljob2_probe import WIRE_VECTORS
        help_result = subprocess.run([str(args.fixture_host), '--help'], env=env, capture_output=True, text=True, timeout=10)
        check('intended pure host is an actual linked executable', help_result.returncode, 0)
        serve_help = subprocess.run([str(args.fixture_host), 'serve', '--help'], env=env, capture_output=True, text=True, timeout=10)
        check('pure host has no database configuration selector', '--database-config' not in serve_help.stdout)
        rejected = subprocess.run([str(args.fixture_host), 'describe'], env=env, capture_output=True, text=True, timeout=10)
        (evidence / 'no-sql-contract.log').write_text(rejected.stdout + rejected.stderr)
        check('no-SQL/no-display Resource construction fails at the real contract', rejected.returncode != 0 and 'At least one explicit resource capability required' in rejected.stderr)
        report['blocked_action'] = 'Construct/publish the intended pure typed-text Resource registry'
        report['blocked_target'] = 'Requirements { sql: false, display: None }'
        report['blocked_reason'] = 'Existing explicit resource-capability gate rejects this registry before metadata, admission or entry execution'
        report['block_kind'] = 'IMPLEMENTATION_CONTRACT_NOT_PERMISSION_DENIAL'
        report['functional_pure_resource_call'] = False
        report['pure_host_entry_executed'] = False
        with (evidence / 'bootstrap.log').open('w') as log:
            status = subprocess.run([str(args.bootstrap), '--root', str(root), '--quiet'], env=env, stdout=log, stderr=log, timeout=20).returncode
        check('existing bootstrap prepares only the new namespace', status, 0)
        before_prepare = sorted(p.name for p in (root / 'QGPL').iterdir())
        rejected = subprocess.run([str(args.fixture_host), 'prepare', '--root', str(root)], env=env, capture_output=True, text=True, timeout=10)
        check('contract rejection creates no construction object', rejected.returncode != 0 and not (root / 'QGPL/CLTPKG').exists())
        check('contract rejection preserves the existing namespace contents', sorted(p.name for p in (root / 'QGPL').iterdir()), before_prepare)
        start('ordinary-runtime')
        caller = session.info['job_id']
        session.call('CRTSRCPF', 'FILE(QGPL/CLTSRC)')
        session.call('ADDPFM', 'FILE(QGPL/CLTSRC)', 'MBR(MAIN)', 'SRCTYPE(CLP)')
        def publish(name, source, mode):
            document = session.call('L400SRC', 'OP(READ)', 'FILE(QGPL/CLTSRC)', 'MBR(MAIN)', structured=True)
            revision = document['tables'][0]['rows'][0][1]
            quoted = "'" + source.replace("'", "''") + "'"
            session.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CLTSRC)', 'MBR(MAIN)', f'REVISION({revision})', f'CONTENT({quoted})')
            session.call('CRTCLPGM', f'PGM(QGPL/{name})', 'SRCFILE(QGPL/CLTSRC)', 'SRCMBR(MAIN)', f'L400CTX({mode})')
        publish('CLTPURE', "PGM\nSNDPGMMSG MSG('PUREOK')\nENDPGM\n", '*JOB')
        before = snapshot(root / 'QGPL/CLTPURE')
        result = session.call('CALL', 'PGM(QGPL/CLTPURE)')
        check('existing closed CLJOB1 messages execute without SQL or a Resource registry', '[L400 SNDPGMMSG] PUREOK' in result['message'])
        check('closed pure message CALL retains the authenticated Job', result['session']['job_id'], caller)
        check('closed pure message CALL preserves its program identity and authority', snapshot(root / 'QGPL/CLTPURE'), before)
        source = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(1)\nCHGVAR VAR(&B) VALUE(&A + 1)\nSNDPGMMSG MSG('TYPEDPURE')\nENDPGM\n"
        publish('CLT4', source, '*JOBPARM')
        before = snapshot(root / 'QGPL/CLT4')
        check('pure CLJOB2 source publishes its explicit format without DB', before['attribute'], 'CLJOB2')
        report['wire_rejections'] = []
        for i, arguments in enumerate(WIRE_VECTORS):
            result = session.call('CALL', 'PGM(QGPL/CLT4)', *arguments, succeeds=False)
            report['wire_rejections'].append({'vector': i, 'message': result['message']})
            expected = 'CALL DSPMODE supports *NONE/*CHANNEL' if i == 6 else 'Resource caller frame'
            check(f'wire gate{i} rejects at its existing validation boundary', expected in result['message'])
            check(f'wire gate{i} preserves bytes OBJID and grants', snapshot(root / 'QGPL/CLT4'), before)
            check(f'wire gate{i} retains the authenticated Job', result['session']['job_id'], caller)
        result = session.call('CALL', 'PGM(QGPL/CLTPURE)')
        check('wire rejections leave the existing pure closed CALL usable', '[L400 SNDPGMMSG] PUREOK' in result['message'])
        stop_runtime()
        report['state'] = 'BOUNDARIES_PASS_PURE_RESOURCE_EXECUTION_BLOCKED'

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
    return 0 if report['state'] == 'BOUNDARIES_PASS_PURE_RESOURCE_EXECUTION_BLOCKED' else 1


if __name__ == '__main__':
    raise SystemExit(main())
