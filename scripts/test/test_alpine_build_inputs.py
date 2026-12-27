"""Offline release/repository coherence; no download or rootfs acceptance."""
import hashlib
import io
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import tarfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'build/build_alpine_base.sh'
STAGE = SCRIPT.with_name('stage_ci_rootfs.sh')
NOTICES = ('LICENSE', 'NOTICE')


class AlpineInputsTests(unittest.TestCase):
    def test_local_media_preserves_the_guest_kernel_and_live_boot_checks(self):
        media = SCRIPT.with_name('build_alpine_media.sh').read_text()
        self.assertIn('require_distribution_notices', media)
        self.assertIn('require_distribution_logo', media)
        self.assertIn('-v "$L400_SRC_DIR/$DIST_LOGO:/src/$DIST_LOGO:ro"', media.split('docker run ', 1)[1])
        self.assertIn('for name in "${DIST_NOTICES[@]}"', media)
        self.assertIn('notices+=(-v "$L400_SRC_DIR/$name:/src/$name:ro")', media)
        self.assertIn('"${notices[@]}"', media.split('docker run ', 1)[1])
        self.assertIn('export KERNEL_MODULE_ROOT="$OUTPUT_DIR/kernel"', media)
        self.assertIn('export L400_BUSYBOX="$KERNEL_MODULE_ROOT/bin/busybox.static"', media)
        self.assertIn('export KERNEL_VERSION', media)
        self.assertIn('export EMBED_LIVE_ROOTFS=0 SQUASHFS_COMPRESSION=zstd', media)
        self.assertLess(media.index('build_initramfs.sh'), media.index('build_iso.sh'))
        self.assertNotIn('chown -R', media)
        iso = SCRIPT.with_name('build_iso.sh').read_text()
        for tool in ('mksquashfs', 'grub-mkrescue', 'grub-mkstandalone', 'mformat', 'mcopy'):
            self.assertIn(tool, iso)
        gates = Path(__file__).with_name('test_release_rc.sh').read_text()
        self.assertEqual(gates.count('scripts/test/test_ci_iso_boot.py'), 2)
        self.assertIn('--work-dir "$L400_RC_EVIDENCE_DIR/live"', gates)
        self.assertIn('--postgres-demo --work-dir "$L400_RC_EVIDENCE_DIR/live-postgres"', gates)
        self.assertIn('scripts/test/test_ci_iso_install.py', gates)

    def ci_stage(self, root, image='sha256:' + 'a' * 64, mode=0o4111, status=0, versions=('7.3.11-0-virt',)):
        output = root / 'output'
        (output / 'recovery-tools').mkdir(parents=True, exist_ok=True)
        result = self.packaging(root, """
            mkdir -p "$USERSPACE_DIR"/{bin,lib,include}
            (cd "$USERSPACE_DIR/bin" && touch "${ROOTFS_USERSPACE_BINARIES[@]}")
            chmod +x "$USERSPACE_DIR"/bin/*
            echo artifact_profile=degraded >"$USERSPACE_DIR/profile"
            touch "$USERSPACE_DIR/lib/libl400.a" "$USERSPACE_DIR"/include/{l400_runtime.h,l400_service_v1.h,l400-runtime.cpy}
        """)
        self.assertEqual(result.returncode, 0, result.stderr)
        with tarfile.open(root / 'stage.tar', 'w') as archive:
            for name, permissions in [('rootfs-build/bin/bbsuid', mode),
                                      ('kernel/bin/busybox.static', 0o755), ('kernel/boot/vmlinuz-virt', 0o644),
                                      *((f'kernel/lib/modules/{v}/modules.order', 0o644) for v in versions)]:
                entry = tarfile.TarInfo(name)
                entry.uid = entry.gid = 12345
                entry.mode = permissions
                entry.size = 1
                archive.addfile(entry, io.BytesIO(b'x'))
        (root / 'docker').write_text("""#!/bin/sh
set -eu
printf '%s\\n' "$@" > "$LAB/args"
cat > "$LAB/script"
cat "$LAB/stage.tar"
exit "$EXPORT_STATUS"
""")
        (root / 'depmod').write_text("""#!/bin/sh
set -eu
test "$1" = -b
test "$2" = "$OUTPUT_DIR/kernel"
test -s "$2/lib/modules/$3/modules.order"
""")
        for binary in ('docker', 'depmod'):
            (root / binary).chmod(0o700)
        env = dict(PATH=f"{root}:{os.environ['PATH']}", LAB=str(root), OUTPUT_DIR=str(output),
                   GITHUB_OUTPUT=str(root / 'metadata'), EXPORT_STATUS=str(status))
        return subprocess.run(['bash', STAGE, image], env=env, capture_output=True, text=True, timeout=15)

    def test_ci_stream_preserves_permissions_and_publishes_one_version(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            result = self.ci_stage(root)
            self.assertEqual(result.returncode, 0, result.stderr)
            args = (root / 'args').read_text().splitlines()
            self.assertIn('--pull=never', args)
            self.assertIn('--log-driver=none', args)
            self.assertEqual(args[args.index('--ulimit') + 1], 'nofile=4096:4096')
            self.assertEqual(args[-3:], ['sha256:' + 'a' * 64, 'sh', '-eu'])
            mounts = [args[i+1] for i, arg in enumerate(args) if arg == '-v']
            self.assertTrue(mounts and all(mount.endswith(':ro') for mount in mounts))
            for name in (*NOTICES, 'branding/waimanu-linux.png'):
                self.assertIn(f'{SCRIPT.parents[2]}/{name}:/src/{name}:ro', mounts)
            before, after = (root / 'script').read_text().split('bash /src/scripts/build/build_alpine_base.sh')
            self.assertLess(before.index(' upgrade --no-self-upgrade'), before.index('apk add '))
            install, = [shlex.split(line) for line in before.splitlines() if line.startswith('apk add ')]
            self.assertTrue({'bash', 'curl', 'python3', 'tar'}.issubset(install))
            self.assertIn('--no-scripts add linux-virt busybox-static', after)
            helper = (root / 'output/rootfs-build/bin/bbsuid').stat()
            self.assertEqual((helper.st_uid, helper.st_mode & 0o7777), (os.getuid(), 0o4111))
            self.assertEqual((root / 'metadata').read_text(), 'kernel_version=7.3.11-0-virt\n')
            (root / 'args').unlink()
            self.assertEqual(self.ci_stage(root).returncode, 2)
            self.assertFalse((root / 'args').exists())

    def test_ci_rejects_tags_stripped_mode_bad_exports_and_ambiguous_kernels(self):
        for change in ({'image': 'alpine:latest'}, {'mode': 0o111}, {'status': 1},
                       {'versions': ()}, {'versions': ('7.3.11-0-lts',)},
                       {'versions': ('7.3.11-0-virt', '7.3.12-0-virt')}):
            with self.subTest(change=change), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                self.assertNotEqual(self.ci_stage(root, **change).returncode, 0)
                self.assertFalse((root / 'metadata').exists())
                self.assertEqual((root / 'args').exists(), 'image' not in change)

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
        self.assertEqual(result.stdout.splitlines(), ['3.25.1', '3.25',
            'https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/x86_64/alpine-minirootfs-3.25.1-x86_64.tar.gz'])

    def test_explicit_release_drives_its_repository_branch(self):
        result = self.inputs(ALPINE_RELEASE='3.23.0', ARCH='aarch64')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), ['3.23.0', '3.23',
            'https://dl-cdn.alpinelinux.org/alpine/v3.23/releases/aarch64/alpine-minirootfs-3.23.0-aarch64.tar.gz'])

    def test_invalid_or_mixed_releases_fail_before_network(self):
        for values in ({'ALPINE_RELEASE': 'latest'}, {'ALPINE_RELEASE': '3.25.1', 'ALPINE_VERSION': '3.23'}):
            with self.subTest(values=values):
                result = self.inputs(**values)
                self.assertEqual(result.returncode, 2)
                self.assertIn('ALPINE_VERSION must match', result.stderr)
                self.assertEqual(result.stdout, '')

    def download(self, root, mode, use_fixture_hash=True):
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
        if use_fixture_hash and (root/'fixture.tar.gz').exists():
            env['FIXTURE_HASH'] = hashlib.sha256((root/'fixture.tar.gz').read_bytes()).hexdigest()
        else:
            env.pop('FIXTURE_HASH', None)
        return subprocess.run(['bash', '-c', 'source "$1"; MINIROOT_SHA256="${FIXTURE_HASH:-$MINIROOT_SHA256}"; download_minrootfs', 'download', str(SCRIPT)],
                              env=env, capture_output=True, text=True, timeout=10)

    def fixture(self, root):
        payload=root/'alpine-release'
        payload.write_text('3.25.1\n')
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
            self.assertEqual(list((root/'output').iterdir()),[root/'output/alpine-minirootfs-3.25.1-x86_64.tar.gz'])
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
            cached=root/'output/alpine-minirootfs-3.25.1-x86_64.tar.gz'
            cached.write_bytes(b'previous interrupted download')
            result=self.download(root,'valid')
            self.assertNotEqual(result.returncode,0)
            self.assertIn('cached Alpine minirootfs is invalid',result.stderr)
            self.assertEqual(cached.read_bytes(),b'previous interrupted download')
            self.assertFalse((root/'request').exists())

    def test_valid_archive_with_wrong_digest_is_never_published_or_reused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.fixture(root)
            self.assertNotEqual(self.download(root, 'valid', False).returncode, 0)
            self.assertEqual(list((root/'output').iterdir()), [])
            self.assertEqual(self.download(root, 'valid').returncode, 0)
            (root/'request').unlink()
            self.assertNotEqual(self.download(root, 'valid', False).returncode, 0)
            self.assertFalse((root/'request').exists())
            self.assertEqual(len(list((root/'output').iterdir())), 1)

    def packaging(self, root, action, path=None, **extra):
        environment = dict(os.environ, L400_SRC_DIR=str(root/'source'),
                           OUTPUT_DIR=str(root/'output'), ROOTFS_DIR=str(root/'rootfs'))
        for key in ('ALPINE_RELEASE', 'ALPINE_VERSION', 'L400_APK_CACHE', 'L400_RPG_RUST_HOME'):
            environment.pop(key, None)
        if path is not None:
            environment['PATH'] = str(path)
        environment.update(extra)
        return subprocess.run(['/bin/bash', '-c', 'source "$1"; '+action, 'packaging', str(SCRIPT)],
                              env=environment, capture_output=True, text=True, timeout=10)

    def test_private_checkout_produces_a_readable_operator_shell_and_sdk(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            src = SCRIPT.parents[2]
            for pattern in (*NOTICES, 'scripts/runtime/*.sh', 'scripts/runtime/*.py', 'scripts/runtime/*.json',
                            'scripts/build/release_version.py', 'libl400/Cargo.toml',
                            'examples/order_entry/*', 'examples/order_close/*'):
                for original in src.glob(pattern):
                    copy = root / 'source' / original.relative_to(src)
                    copy.parent.mkdir(parents=True, exist_ok=True)
                    copy.write_bytes(original.read_bytes())
                    copy.chmod(0o700 if original.suffix == '.sh' else 0o600)
            result = self.packaging(root, '''
                umask 077
                mkdir -p "$USERSPACE_DIR"/{bin,lib,include}
                for name in "${ROOTFS_USERSPACE_BINARIES[@]}"; do
                    echo binary >"$USERSPACE_DIR/bin/$name"
                done
                echo artifact_profile=degraded >"$USERSPACE_DIR/profile"
                touch "$USERSPACE_DIR/lib/libl400.a" "$USERSPACE_DIR"/include/{l400_runtime.h,l400_service_v1.h,l400-runtime.cpy}
                install_userspace
                test "$(umask)" = 0077
            ''')
            self.assertEqual(result.returncode, 0, result.stderr)
            for path, mode in [('usr/local/bin/l400-session', 0o755), ('usr/local/bin/l400-live-demo', 0o755),
                               ('opt/l400/bin/os400-tui', 0o755), ('usr/include/l400_runtime.h', 0o644),
                               ('usr/share/gnucobol/copy/l400-runtime.cpy', 0o644), ('lib/l400/libl400.a', 0o644),
                               ('opt/l400/scripts/runtime/l400_installed_access.py', 0o644),
                               ('opt/l400/examples/order_entry', 0o755), ('opt/l400/examples/order_close/close.cob', 0o644),
                               ('opt/l400/live-demo-toolchain.json', 0o600)]:
                self.assertEqual((root / 'rootfs' / path).stat().st_mode & 0o7777, mode, path)
            self.assertEqual((root / 'source/scripts/runtime/l400-session.sh').stat().st_mode & 0o7777, 0o700)
            doc = Path('usr/share/doc/linux400')
            self.assertEqual((root / 'rootfs' / doc).stat().st_mode & 0o7777, 0o755)
            archive = root / 'terminal.tar'
            subprocess.run([sys.executable, '-IB', SCRIPT.with_name('terminal_rootfs.py'),
                            root / 'rootfs', archive], check=True, timeout=15)
            with tarfile.open(archive) as image:
                for name in NOTICES:
                    expected = (src / name).read_bytes()
                    file = root / 'rootfs' / doc / name
                    self.assertFalse(file.is_symlink())
                    self.assertEqual(file.stat().st_mode & 0o7777, 0o644)
                    self.assertEqual(file.read_bytes(), expected)
                    entry = image.getmember(f'./{doc}/{name}')
                    self.assertTrue(entry.isfile())
                    self.assertEqual((entry.mode, entry.uid, entry.gid), (0o644, 0, 0))
                    self.assertEqual(image.extractfile(entry).read(), expected)

    def test_missing_empty_or_linked_notice_prevents_staging(self):
        for name, kind in zip(NOTICES, ('missing', 'empty', 'symlink')):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                source = root / 'source'
                source.mkdir()
                for other in NOTICES:
                    if other != name:
                        (source / other).write_text('fixture')
                if kind == 'empty':
                    (source / name).touch()
                elif kind == 'symlink':
                    (source / name).symlink_to(SCRIPT.parents[2] / name)
                result = self.packaging(root, 'install_userspace')
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('distribution notice: ' + name, result.stderr)
                self.assertFalse((root / 'rootfs').exists())

    def test_missing_apk_fails_before_touching_previous_rootfs_or_building(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);(root/'tools').mkdir();(root/'rootfs').mkdir()
            marker=root/'rootfs/previous';marker.write_text('preserve')
            result=self.packaging(root,'main',root/'tools')
            self.assertNotEqual(result.returncode,0)
            self.assertIn('apk is required',result.stderr)
            self.assertNotIn('Linux/400 root file system ready',result.stdout)
            self.assertEqual(marker.read_text(),'preserve')
            self.assertFalse((root/'output').exists())

    def apk(self, root, fail_update=False, older=False, **options):
        tools=root/'tools';tools.mkdir()
        (root/'rootfs/etc/apk').mkdir(parents=True)
        executable=tools/'apk'
        executable.write_text(f'#!{sys.executable}\nimport sys,json,os\n'
            'with open(os.environ["APK_REQUESTS"],"a") as stream: stream.write(json.dumps(sys.argv[1:])+"\\n")\n'
            f'if {older!r} and "version" in sys.argv: print("libapk")\n'
            f'sys.exit(23 if {fail_update!r} and "update" in sys.argv else 0)\n')
        executable.chmod(0o700)
        return self.packaging(root,'status=0; maybe_install_extra_packages || status=$?; exit "$status"',
                              str(tools)+os.pathsep+os.environ['PATH'],APK_REQUESTS=str(root/'requests'), **options)

    def test_offline_apk_uses_signed_local_indexes_and_preserves_release_urls(self):
        for complete in [False, True]:
            with self.subTest(complete=complete), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                for repo in ['main', 'community'] if complete else ['main']:
                    index = root/'cache'/repo/'x86_64'/'APKINDEX.tar.gz'
                    index.parent.mkdir(parents=True)
                    index.write_bytes(b'fixture')
                (root/'output/userspace/rpg').mkdir(parents=True)
                (root/'output/userspace/profile').write_text('artifact_profile=full\n')
                result = self.apk(root, L400_APK_CACHE=str(root/'cache'))
                if not complete:
                    self.assertNotEqual(result.returncode, 0)
                    self.assertFalse((root/'requests').exists())
                    continue
                self.assertEqual(result.returncode, 0, result.stderr)
                upgrade, request, check = [json.loads(line) for line in (root/'requests').read_text().splitlines()]
                self.assertEqual(upgrade[-2:], ['upgrade','--no-self-upgrade'])
                self.assertEqual(check[-4:], ['-q','version','-l','<'])
                for invocation in (upgrade, request, check):
                    self.assertIn('--no-network',invocation)
                    self.assertNotIn('--allow-untrusted',invocation)
                for arg in ['--no-network', 'add', 'rust', 'zfs', 'sfdisk', 'postgresql19']:
                    self.assertIn(arg, request)
                self.assertNotIn('--allow-untrusted', request)
                urls = (root/'rootfs/etc/apk/repositories').read_text()
                self.assertNotIn(str(root), urls)
                self.assertIn('/v3.25/main', urls)

    def test_private_rpg_sdk_does_not_mix_two_rust_distributions(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'output/userspace/rpg').mkdir(parents=True)
            result = self.apk(root, L400_RPG_RUST_HOME='/opt/l400/rust')
            self.assertEqual(result.returncode, 0, result.stderr)
            request = json.loads((root/'requests').read_text().splitlines()[-2])
            self.assertNotIn('rust', request)
            self.assertNotIn('age', request)
            for package in ['gcc', 'musl-dev', 'gnucobol', 'postgresql19']:
                self.assertIn(package, request)

    def test_required_package_request_targets_rootfs_and_includes_cobol_runtime(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);result=self.apk(root)
            self.assertEqual(result.returncode,0,result.stderr)
            requests=[json.loads(line) for line in (root/'requests').read_text().splitlines()]
            self.assertEqual(len(requests),4)
            self.assertEqual(requests[1][-2:],['upgrade','--no-self-upgrade'])
            self.assertEqual(requests[3][-4:],['-q','version','-l','<'])
            for request in requests:
                self.assertEqual(request[:2],['--root',str(root/'rootfs')])
            self.assertEqual(requests[0][-1],'update')
            for package in ['gnucobol','gcc','musl-dev','postgresql19-client','python3','python3-zstd']:
                self.assertIn(package,requests[2])
            repositories=(root/'rootfs/etc/apk/repositories').read_text()
            self.assertIn('/v3.25/community',repositories)
            self.assertNotIn('/edge/',repositories)

    def test_outdated_target_after_upgrade_fails_the_build(self):
        with tempfile.TemporaryDirectory() as temporary:
            result = self.apk(Path(temporary), older=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('libapk', result.stderr)

    def test_failed_apk_update_does_not_continue_to_add_or_report_ready(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);result=self.apk(root,True)
            self.assertEqual(result.returncode,23)
            self.assertEqual(len((root/'requests').read_text().splitlines()),1)
            self.assertNotIn('Linux/400 root file system ready',result.stdout)

    def test_old_userspace_missing_backup_tool_cannot_replace_previous_rootfs(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);(root/'rootfs').mkdir();marker=root/'rootfs/previous';marker.write_text('preserve')
            userspace=root/'output/userspace'
            for subdirectory in ['bin','lib','include']:(userspace/subdirectory).mkdir(parents=True)
            for name in ['os400-tui','l400-loader','c400c','cob400c','l400-dds','clc','l400cmd',
                         'l400-runtime','l400-session','sbmjob','l400-bootstrap']:
                p=userspace/'bin'/name;p.write_text('#!/bin/sh\nexit 0\n');p.chmod(0o700)
            for name in ['lib/libl400.a','include/l400_runtime.h','include/l400_service_v1.h','include/l400-runtime.cpy','profile']:
                (userspace/name).write_text('synthetic fixture')
            build=root/'source/scripts/build/build_userspace.sh';build.parent.mkdir(parents=True)
            build.write_text('#!/bin/sh\nexit 0\n');build.chmod(0o700)
            result=self.packaging(root,'ensure_userspace')
            self.assertNotEqual(result.returncode,0)
            self.assertIn('required userspace artifacts are missing',result.stderr)
            self.assertEqual(marker.read_text(),'preserve')


if __name__ == '__main__':
    unittest.main()
