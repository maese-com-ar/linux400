#!/usr/bin/python3 -IB
"""Installed, administrator-reviewed entry point for the organization ARM64 runner."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import pwd
import re
import shutil
import stat
import subprocess
import sys
import tempfile


BASE = Path('/opt/oracle-ci-toolchains/linux400')
RUNS = Path('/var/lib/oracle-ci/maese/runner/_work')
CONTRACT = 'linux400-auto-native-v1'
REPO = 'maese-com-ar/linux400'
FLOW = '.github/workflows/oracle-ci.yml'
PATHS = (FLOW, 'scripts/ci/oracle_auto_ci.sh', 'scripts/ci/oracle_ci_selector.py',
         'scripts/ci/oracle_runner.py', 'scripts/ci/rust.version', 'scripts/test/test_workspace.py',
         'scripts/ci/oracle_libtest.py', 'scripts/ci/sealed_execution.txt',
         'Cargo.lock', 'source_tools/Cargo.lock', 'web/requirements.txt',
         'web/oracle/deploy.py', 'web/oracle/publish.py')
BRANCHES = ['wip/cloud-f05-writers-2026-10-08', 'develop', 'testing', 'main']


def require(condition, reason):
    if not condition:
        raise SystemExit('Linux/400 admission failed: ' + reason)


def event(env, sha):
    ref = env['GITHUB_REF']
    flow = f'{REPO}/{FLOW}@{ref}'
    require(env['GITHUB_REPOSITORY'] == REPO and env['GITHUB_REPOSITORY_ID'] == '1197487873'
            and env['GITHUB_JOB'] == 'oracle-native', 'repository or job')
    require(env['GITHUB_ACTOR'] == env['GITHUB_TRIGGERING_ACTOR'] == 'andrescastiglia', 'actor')
    require(re.fullmatch('[0-9a-f]{40}', sha) and sha == env['GITHUB_SHA'] == env['GITHUB_WORKFLOW_SHA']
            and env['GITHUB_WORKFLOW_REF'] == env['CI_WORKFLOW_REF'] == flow, 'workflow revision')
    require(env['GITHUB_EVENT_NAME'] == 'push' and sha == env['CI_SOURCE_SHA']
            and ref in ['refs/heads/' + b for b in BRANCHES], 'untrusted push')
    run, attempt = env['GITHUB_RUN_ID'], env['GITHUB_RUN_ATTEMPT']
    require(all(re.fullmatch('[1-9][0-9]*', k) for k in (run, attempt)), 'run identity')
    return f'linux400-{run}-{attempt}'


def trusted(path):
    for item in (path, *path.parents):
        s = item.lstat()
        require(not item.is_symlink() and s.st_uid == 0 and not s.st_mode & 0o022, 'platform path')
    return path


def sandbox(root, sha, scratch):
    manifest = trusted(BASE / 'platform.json')
    settings = json.loads(manifest.read_bytes())
    require(settings['revision'] == CONTRACT and settings['gates']['arm64-native-ci'] == 'qualified',
            'platform qualification')
    for name in PATHS:
        path = root / name
        require(path.resolve(strict=True) == path and
                hashlib.sha256(path.read_bytes()).hexdigest() == settings['inputs'][name], name)
    require(hashlib.sha256(Path(__file__).read_bytes()).hexdigest() == settings['inputs']['scripts/ci/oracle_runner.py'],
            'installed launcher')
    version = (root / 'scripts/ci/rust.version').read_text().strip()
    require(re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', version), 'stable toolchain')
    sdk = trusted(BASE / ('rust-' + version))
    cache = trusted(BASE / settings['inputs']['Cargo.lock'])
    require(shutil.disk_usage(scratch).free > 8 * 1024**3, 'scratch disk space')
    with (trusted(BASE / 'lease').open('rb') as lease,
          tempfile.TemporaryDirectory(prefix='linux400-', dir=scratch) as tmp,
          tempfile.TemporaryDirectory(prefix='linux400-zone-', dir=scratch) as zone_root):
        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
        work = Path(tmp)
        for name in ('tmp', 'home', 'cargo'):
            (work / name).mkdir(mode=0o700)
        shutil.copyfile(trusted(cache / 'config.toml'), work / 'cargo/config.toml')
        uid, gid = os.getuid(), os.getgid()
        # These names are authorization fixtures, not additional host accounts.
        require(uid not in (0, 1, 65534) and gid not in (0, 1, 65534), 'worker identifiers')
        (work / 'passwd').write_text('root:x:0:0::/root:/bin/sh\n'
                                    'daemon:x:1:1::/nonexistent:/usr/sbin/nologin\n'
                                    'nobody:x:65534:65534::/nonexistent:/usr/sbin/nologin\n'
                                    f'ci-maese:x:{uid}:{gid}::/work/home:/bin/sh\n')
        (work / 'group').write_text(f'root:x:0:\ndaemon:x:1:\nnogroup:x:65534:\nci-maese:x:{gid}:\n')
        (work / 'hosts').write_text('127.0.0.1 localhost\n::1 localhost\n')
        # The calendar checks that timezone files and the namespace root have
        # the same owner. Keep this snapshot outside the writable /work tree.
        zones = Path(zone_root) / 'zoneinfo'
        shutil.copytree(trusted(Path('/usr/share/zoneinfo')), zones, symlinks=True)
        # No host home, credentials, sockets, other checkouts or network. Keep
        # an executable temporary directory and the real kernel boot identity.
        cmd = ['/usr/bin/bwrap', '--unshare-all', '--new-session', '--die-with-parent',
               '--cap-drop', 'ALL', '--clearenv', '--ro-bind', '/usr', '/usr', '--tmpfs', '/usr/local',
               '--ro-bind', str(zones), '/usr/share/zoneinfo',
               '--symlink', 'usr/bin', '/bin', '--symlink', 'usr/sbin', '/sbin', '--symlink', 'usr/lib', '/lib',
               '--dev', '/dev', '--proc', '/proc', '--dir', '/run', '--dir', '/var',
               '--bind', tmp, '/work', '--bind', str(work / 'tmp'), '/tmp',
               '--ro-bind', str(root), '/source', '--ro-bind', str(sdk), '/rust',
               '--ro-bind', str(trusted(BASE / 'cobol-3.2')), '/cobol',
               '--ro-bind', str(trusted(BASE / 'site-py-4.4.0')), '/site-py',
               '--ro-bind', str(trusted(cache / 'vendor')), '/vendor', '--ro-bind', str(manifest), '/platform.json',
               '--chdir', '/source']
        for name in ('ld.so.cache', 'alternatives', 'nsswitch.conf'):
            cmd.extend(('--ro-bind', '/etc/' + name, '/etc/' + name))
        for name in ('passwd', 'group', 'hosts'):
            cmd.extend(('--ro-bind', str(work / name), '/etc/' + name))
        for key, value in dict(HOME='/work/home', USER='ci-maese', LANG='C.UTF-8', TERM='xterm-256color',
                               PATH='/rust/bin:/usr/bin:/bin:/usr/sbin:/cobol/usr/bin', GIT_CONFIG_NOSYSTEM='1',
                               L400_COBOL_ROOT='/cobol', WAIMANU_PYTHON='/site-py',
                               CARGO_HOME='/work/cargo', CARGO_BIN='/rust/bin/cargo', RUSTC_BIN='/rust/bin/rustc',
                               ORACLE_CI_MANIFEST_SHA256=hashlib.sha256(manifest.read_bytes()).hexdigest(),
                               ORACLE_CI_SANDBOX_CONTRACT=CONTRACT, ORACLE_CI_ROOT_MANIFEST_REVISION=CONTRACT,
                               ORACLE_CI_PLATFORM_MANIFEST='/platform.json').items():
            cmd.extend(('--setenv', key, value))
        cmd.extend(('/bin/bash', '/source/scripts/ci/oracle_auto_ci.sh', '/source', sha, '/work'))
        subprocess.run(cmd, check=True, stdin=subprocess.DEVNULL, close_fds=True)
        result = json.loads((work / 'native-profile.json').read_bytes())
        require(result['source_sha'] == sha and result['status'] == 'passed', 'native evidence')
        if os.environ['GITHUB_REF'] == 'refs/heads/main':
            site = work / 'site.tar'
            info = site.lstat()
            require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1 and info.st_uid == uid
                    and 0 < info.st_size <= 12 * 1024**2, 'site artifact')
            run, attempt = os.environ['GITHUB_RUN_ID'], os.environ['GITHUB_RUN_ATTEMPT']
            output = root.parent / f'waimanu-{run}-{attempt}-{sha}.tar'
            with site.open('rb') as src, output.open('xb') as dest:
                shutil.copyfileobj(src, dest)
        for name in ('native-terminal.json', 'native-profile.json'):
            print(name, (work / name).read_text().strip(), flush=True)


def main():
    os.umask(0o077)
    require(len(sys.argv) == 4, 'arguments')
    root, sha, scratch = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
    name = event(os.environ, sha)
    require(platform.machine() == 'aarch64' and pwd.getpwuid(os.geteuid()).pw_name == 'ci-maese', 'identity')
    require('0::/oracleci.slice/oracle-ci-maese.service' in Path('/proc/self/cgroup').read_text().splitlines(),
            'execution context')
    require(scratch == scratch.resolve(strict=True) == RUNS / '_temp' and
            root == root.resolve(strict=True) == RUNS / 'linux400/linux400' / name, 'workspace')
    sandbox(root, sha, scratch)


if __name__ == '__main__':
    main()
