"""Offline release/repository coherence; no download or rootfs acceptance."""
import os
import json
from pathlib import Path
import subprocess
import tempfile
import tarfile
import unittest
import sys

SCRIPT = Path(__file__).resolve().parents[1] / 'build/build_alpine_base.sh'


class AlpineInputsTests(unittest.TestCase):
    def inputs(self, **overrides):
        environment = dict(os.environ)
        for key in ('ALPINE_RELEASE', 'ALPINE_VERSION', 'ARCH'):
            environment.pop(key, None)
        environment.update(overrides)
        return subprocess.run(['bash', '-c', 'source "$1"; printf "%s\\n" "$ALPINE_RELEASE" "$ALPINE_VERSION" "$MINIROOT_URL"', 'inputs', str(SCRIPT)],
                              env=environment, capture_output=True, text=True, timeout=10)

    def test_verified_release_is_default_not_minor_zero(self):
        result = self.inputs()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), ['3.24.2', '3.24',
            'https://dl-cdn.alpinelinux.org/alpine/v3.24/releases/x86_64/alpine-minirootfs-3.24.2-x86_64.tar.gz'])

    def test_explicit_release_drives_its_repository_branch(self):
        result = self.inputs(ALPINE_RELEASE='3.23.0', ARCH='aarch64')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), ['3.23.0', '3.23',
            'https://dl-cdn.alpinelinux.org/alpine/v3.23/releases/aarch64/alpine-minirootfs-3.23.0-aarch64.tar.gz'])

    def test_invalid_or_mixed_releases_fail_before_network(self):
        for values in ({'ALPINE_RELEASE': 'latest'}, {'ALPINE_RELEASE': '3.24.2', 'ALPINE_VERSION': '3.23'}):
            with self.subTest(values=values):
                result = self.inputs(**values)
                self.assertEqual(result.returncode, 2)
                self.assertIn('ALPINE_VERSION must match', result.stderr)
                self.assertEqual(result.stdout, '')

    def download(self, root, mode):
        tools = root / 'tools'
        tools.mkdir(exist_ok=True)
        curl = tools / 'curl'
        curl.write_text('''#!/usr/bin/env python3
import os,sys,shutil
from pathlib import Path
Path(os.environ['REQUEST_LOG']).write_text(' '.join(sys.argv[1:]))
output=Path(sys.argv[sys.argv.index('-o')+1])
if os.environ['MODE']=='valid':
 shutil.copyfile(os.environ['ARCHIVE'],output)
else:
 output.write_text('<html>Forbidden</html>')
sys.exit(22 if os.environ['MODE']=='http-error' else 0)
''')
        curl.chmod(0o700)
        env = dict(os.environ, PATH=str(tools)+':'+os.environ['PATH'],
                   OUTPUT_DIR=str(root/'output'), REQUEST_LOG=str(root/'request'),
                   ARCHIVE=str(root/'fixture.tar.gz'), MODE=mode)
        for key in ('ALPINE_RELEASE', 'ALPINE_VERSION'):
            env.pop(key, None)
        return subprocess.run(['bash', '-c', 'source "$1"; download_minrootfs', 'download', str(SCRIPT)],
                              env=env, capture_output=True, text=True, timeout=10)

    def fixture(self, root):
        payload=root/'alpine-release'
        payload.write_text('3.24.2\n')
        with tarfile.open(root/'fixture.tar.gz','w:gz') as archive:
            archive.add(payload,arcname='etc/alpine-release')

    def test_valid_download_is_published_and_reused_without_network(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);self.fixture(root)
            first=self.download(root,'valid')
            self.assertEqual(first.returncode,0,first.stderr)
            request=(root/'request').read_text()
            self.assertIn('--fail',request)
            self.assertIn('--proto =https',request)
            self.assertEqual(list((root/'output').iterdir()),[root/'output/alpine-minirootfs-3.24.2-x86_64.tar.gz'])
            (root/'request').unlink()
            self.assertEqual(self.download(root,'http-error').returncode,0)
            self.assertFalse((root/'request').exists())

    def test_http_or_invalid_payload_never_poisons_download_cache(self):
        for mode in ('http-error','invalid'):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as temporary:
                root=Path(temporary);self.fixture(root)
                result=self.download(root,mode)
                self.assertNotEqual(result.returncode,0)
                self.assertEqual(list((root/'output').iterdir()),[])
                self.assertTrue((root/'request').exists())

    def test_invalid_existing_cache_is_preserved_and_not_refetched(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);(root/'output').mkdir()
            cached=root/'output/alpine-minirootfs-3.24.2-x86_64.tar.gz'
            cached.write_bytes(b'previous interrupted download')
            result=self.download(root,'valid')
            self.assertNotEqual(result.returncode,0)
            self.assertIn('cached Alpine minirootfs is invalid',result.stderr)
            self.assertEqual(cached.read_bytes(),b'previous interrupted download')
            self.assertFalse((root/'request').exists())

    def packaging(self, root, action, path=None, **extra):
        environment = dict(os.environ, L400_SRC_DIR=str(root/'source'),
                           OUTPUT_DIR=str(root/'output'), ROOTFS_DIR=str(root/'rootfs'))
        for key in ('ALPINE_RELEASE', 'ALPINE_VERSION'):
            environment.pop(key, None)
        if path is not None:
            environment['PATH'] = str(path)
        environment.update(extra)
        return subprocess.run(['/bin/bash', '-c', 'source "$1"; '+action, 'packaging', str(SCRIPT)],
                              env=environment, capture_output=True, text=True, timeout=10)

    def test_missing_apk_fails_before_touching_previous_rootfs_or_building(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);(root/'tools').mkdir();(root/'rootfs').mkdir()
            marker=root/'rootfs/previous';marker.write_text('preserve')
            result=self.packaging(root,'main',root/'tools')
            self.assertNotEqual(result.returncode,0)
            self.assertIn('apk is required',result.stderr)
            self.assertNotIn('Rootfs Linux/400 listo',result.stdout)
            self.assertEqual(marker.read_text(),'preserve')
            self.assertFalse((root/'output').exists())

    def apk(self, root, fail_update=False):
        tools=root/'tools';tools.mkdir()
        (root/'rootfs/etc/apk').mkdir(parents=True)
        executable=tools/'apk'
        executable.write_text(f'#!{sys.executable}\nimport sys,json,os\n'
            'with open(os.environ["APK_REQUESTS"],"a") as stream: stream.write(json.dumps(sys.argv[1:])+"\\n")\n'
            f'sys.exit(23 if {fail_update!r} and "update" in sys.argv else 0)\n')
        executable.chmod(0o700)
        return self.packaging(root,'status=0; maybe_install_extra_packages || status=$?; exit "$status"',
                              str(tools)+os.pathsep+os.environ['PATH'],APK_REQUESTS=str(root/'requests'))

    def test_required_package_request_targets_rootfs_and_includes_cobol_runtime(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);result=self.apk(root)
            self.assertEqual(result.returncode,0,result.stderr)
            requests=[json.loads(line) for line in (root/'requests').read_text().splitlines()]
            self.assertEqual(len(requests),2)
            for request in requests:
                self.assertEqual(request[:2],['--root',str(root/'rootfs')])
            self.assertEqual(requests[0][-1],'update')
            for package in ['gnucobol','gcc','musl-dev','postgresql18-client','python3']:
                self.assertIn(package,requests[1])
            repositories=(root/'rootfs/etc/apk/repositories').read_text()
            self.assertIn('/v3.24/community',repositories)
            self.assertNotIn('/edge/',repositories)

    def test_failed_apk_update_does_not_continue_to_add_or_report_ready(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);result=self.apk(root,True)
            self.assertEqual(result.returncode,23)
            self.assertEqual(len((root/'requests').read_text().splitlines()),1)
            self.assertNotIn('Rootfs Linux/400 listo',result.stdout)

    def test_old_userspace_missing_backup_tool_cannot_replace_previous_rootfs(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);(root/'rootfs').mkdir();marker=root/'rootfs/previous';marker.write_text('preserve')
            userspace=root/'output/userspace'
            for subdirectory in ['bin','lib','include']:(userspace/subdirectory).mkdir(parents=True)
            for name in ['os400-tui','l400-loader','c400c','cob400c','l400-dds','clc','l400cmd',
                         'l400-runtime','l400-session','sbmjob','l400-bootstrap']:
                p=userspace/'bin'/name;p.write_text('#!/bin/sh\nexit 0\n');p.chmod(0o700)
            for name in ['lib/libl400.a','include/l400_runtime.h','include/l400-runtime.cpy','profile']:
                (userspace/name).write_text('synthetic fixture')
            build=root/'source/scripts/build/build_userspace.sh';build.parent.mkdir(parents=True)
            build.write_text('#!/bin/sh\nexit 0\n');build.chmod(0o700)
            result=self.packaging(root,'ensure_userspace')
            self.assertNotEqual(result.returncode,0)
            self.assertIn('required userspace artifacts are missing',result.stderr)
            self.assertEqual(marker.read_text(),'preserve')


if __name__ == '__main__':
    unittest.main()
