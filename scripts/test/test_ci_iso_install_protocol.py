"""Synthetic protocol checks only. Never boot QEMU or invoke the build."""
import hashlib
import os
from pathlib import Path
from command_schema import command_schema
import subprocess
import tempfile
import unittest
from unittest import mock

from test_ci_iso_install import (
    Guest, command_succeeded, disk_only_arguments, install_arguments, install_selection, installed_session,
    confirm_destination, installation_visible, persistence_visible, remote_disabled, verify_digest, verify_upgrade_displays,
)

MARKER = '1ABBCCDDEEFF'
SQL_MARKER = 'A123456789BC'
SELECT = "RUNSQL SQL('SELECT trim(data) AS val FROM qgpl.rcsql')"
READ = 'RTVDTAARA DTAARA(QGPL/RCBOOT)'
CREATE = f'CRTDTAARA DTAARA(QGPL/RCBOOT) TYPE(*CHAR) LEN(12) VALUE({MARKER})'


def response(command, message):
    return f'\x1b[2J\x1b[HCommand Entry\r\n CMD: {command}\r\n CPF0000 {message}\r\n'


def restored_trace():
    end = '\x1b[?25h'
    return (response('SESSION', 'Session context') + end
            + response(READ, MARKER) + end
            + response(SELECT, 'Query completed') + f'val\r\n{SQL_MARKER}' + end)


class SerialFixture:
    """Feed terminal snapshots and record all input to a single guest."""

    def __init__(self, session, result, create=False, value=SQL_MARKER, brand='Waimanu Linux'):
        self.password = 'synthetic-fixture'
        menu = f'{brand} Main Menu\r\nSelection or command'
        title = 'Sign On' if brand == 'Linux/400' else 'Waimanu Linux Sign On'
        screens = [title + ' Password Enter=Sign on', menu, session, menu, result, menu]
        if create:
            screens.extend([response('CRTPF FILE(QGPL/RCSQL)', 'Physical file created'), menu,
                            response(f'WRTPFM FILE(QGPL/RCSQL) KEY(BOOT) DATA({SQL_MARKER})',
                                     'Record written: RRN(1)'), menu])
        screens.extend([response(SELECT, 'Query completed') + f'val\r\n{value}\r\n', menu,
                        f'Confirm power down of {brand}?'])
        self.screens = iter(screens)
        self.sent = []
        self.off = False

    def send(self, data):
        self.sent.append(data)

    def see(self, label, check, seconds=360):
        if not check(next(self.screens)):
            raise TimeoutError(label)

    def poweroff(self):
        self.off = True


class InstallationProtocolTests(unittest.TestCase):
    def test_installer_requires_exact_disk_and_english_prompts_on_new_media(self):
        dialog = 'Selected target: /dev/vda\r\nType INSTALL to proceed with formatting: '
        self.assertTrue(confirm_destination(dialog, False))
        self.assertFalse(confirm_destination(dialog.replace('vda', 'vda1'), False))
        self.assertFalse(confirm_destination(dialog.replace('vda', 'vdb'), False))
        self.assertTrue(remote_disabled('Remote access disabled.', False))
        self.assertFalse(remote_disabled('Remote access enabled.', False))
        screen = 'Waimanu Linux Installation Manager\n=== Waimanu Linux installed ==='
        self.assertTrue(installation_visible(screen, 'Waimanu Linux', 'a' * 40))
        self.assertFalse(installation_visible(screen.replace('installed', 'failed'), 'Waimanu Linux', 'a' * 40))

    def test_order_preparation_uses_the_installed_maintenance_base(self):
        from installed_order_display import order_menu
        self.assertEqual(order_menu('0.2.0'), 'Linux/400 Main Menu')
        self.assertEqual(order_menu('0.3.0'), 'Waimanu Linux Main Menu')
        self.assertEqual(order_menu('0.3.1'), 'Waimanu Linux Main Menu')

    def test_installer_selection_tracks_the_visible_menu_on_old_and_current_media(self):
        live = "Waimanu Linux Live\n"
        demo = "Waimanu Linux Live PostgreSQL demo (ephemeral)\n"
        install = "Waimanu Linux Install"
        self.assertEqual(install_selection(live + install), ("Waimanu Linux", b"\x1b[B\r"))
        self.assertEqual(install_selection(live + demo + install), ("Waimanu Linux", b"\x1b[B\x1b[B\r"))
        for menu, moves in ((live + install, 1), (live + demo + install, 2)):
            old = menu.replace("Waimanu Linux", "Linux/400")
            with self.assertRaises(ValueError):
                install_selection(old)
            self.assertEqual(install_selection(old, upgrading=True), ("Linux/400", b"\x1b[B" * moves + b"\r"))
        with self.assertRaises(ValueError):
            install_selection(live + install.replace("Waimanu Linux", "Linux/400"), upgrading=True)
        for menu in (live, install, demo + install, live * 2 + install, live + "Waimanu Linux Rescue" + install):
            with self.assertRaises(ValueError):
                install_selection(menu)

    def test_previous_install_and_restored_session_require_the_source_brand(self):
        session = response('SESSION', 'Session context')
        old = 'Linux/400'
        for create in (True, False):
            result = response(CREATE, 'Data area created') if create else response(READ, MARKER)
            guest = SerialFixture(session, result, create=create, brand=old)
            installed_session(guest, MARKER, SQL_MARKER, create, lambda _: None, brand=old)
            self.assertTrue(guest.off)
        for brand, wrong in ((old, 'Waimanu Linux'), ('Waimanu Linux', old)):
            for index in (0, 1, 3, -1):
                guest = SerialFixture(session, response(READ, MARKER), brand=brand)
                screens = list(guest.screens)
                if index == 0:
                    title = 'Sign On' if wrong == old else 'Waimanu Linux Sign On'
                    screens[index] = title + ' Password Enter=Sign on'
                else:
                    screens[index] = screens[index].replace(brand, wrong)
                guest.screens = iter(screens)
                options = {'brand': old} if brand == old else {}
                with self.subTest(brand=brand, index=index), self.assertRaises(TimeoutError):
                    installed_session(guest, MARKER, SQL_MARKER, False, lambda _: None, **options)
                self.assertFalse(guest.off)

    def test_replay_requires_original_rollback_and_current_upgraded_menus(self):
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            (work / 'recovery').mkdir()
            (work / 'install.log').write_text(
                'Linux/400 Live\nLinux/400 Install\nLinux/400 Installation Manager\n=== Linux/400 installed ===')
            original = ('installed-boot.log', 'installed-reopen.log', 'recovery/recovered-boot.log')
            upgraded = ('recovery/upgrade-boot.log', 'recovery/upgrade-reopen.log')
            for name in original + upgraded:
                label = 'Linux/400' if name in original else 'Waimanu Linux'
                title = 'Sign On' if name in original else 'Waimanu Linux Sign On'
                (work / name).write_text(f'{title} Password Enter=Sign on\x1b[?25h\x1b[2J\x1b[H'
                                         f'{label} Main Menu\x1b[?25h\r\nSelection or command\x1b[?25h')
            verify_upgrade_displays(work)
            with self.assertRaises(ValueError):
                verify_upgrade_displays(work, '42d5eb1eb1038e1e7faa6001a343846d652bedb2')
            for name in original + upgraded:
                log = work / name
                before = log.read_bytes()
                wrong = b'Waimanu Linux' if name in original else b'Linux/400'
                title = b'Linux/400' if name in original else b'Waimanu Linux'
                log.write_bytes(before.replace(title + b' Main Menu', wrong + b' Main Menu'))
                with self.subTest(name=name), self.assertRaises(ValueError):
                    verify_upgrade_displays(work)
                log.write_bytes(before)

    def test_event_panel_uses_the_command_of_the_selected_revision(self):
        from installed_services_probe import RC18, labels, match
        parts = ('STARTSSH COMPLETED', 'ENDSSH COMPLETED')
        current = 'Command: DSPLOG\nCPF0000 DSPLOG\nSTARTSSH COMPLETED\nENDSSH COMPLETED'
        old = current.replace('DSPLOG', 'L400OPS OP(EVENTS)')
        for commit, valid, other in [(RC18, old, current), ('a' * 40, current, old)]:
            expected = labels('DSPLOG', parts, commit)
            self.assertTrue(match(valid, expected))
            self.assertFalse(match(other, expected))
            self.assertFalse(match(valid.replace('CPF0000', 'CPF0001'), expected))
            self.assertFalse(match(valid.replace('ENDSSH COMPLETED', 'ENDSSH FAILED'), expected))

    def test_historical_profiles_and_service_menus_are_bound_to_the_build(self):
        from installed_services_probe import FILES, RC18, labels, profile_steps, steps, verify
        from test_ci_iso_boot import LEGACY_BRAND
        old_menu = (f'{LEGACY_BRAND} Main Menu', 'Selection or command')
        for commit in (RC18, '42d5eb1eb1038e1e7faa6001a343846d652bedb2'):
            with self.subTest(commit=commit), tempfile.TemporaryDirectory() as directory:
                work = Path(directory)
                controls = {}
                for stage, log in FILES.items():
                    trace = ''
                    controls[stage] = []
                    expected = [lines for _, lines in profile_steps(stage, old_menu)]
                    for cmd, *parts in steps(stage, False) + steps(stage, True):
                        expected.extend((labels(cmd, parts, commit), old_menu))
                    for lines in expected:
                        trace += '\x1b[2J\x1b[H' + '\r\n'.join(lines)
                        controls[stage].append(len(trace))
                    (work / log).write_bytes(trace.encode())
                verify(work, dict(source_commit=commit, operator_controls=controls))
                with self.assertRaisesRegex(ValueError, 'Main Menu'):
                    verify(work, dict(source_commit='a' * 40, operator_controls=controls))

    def test_service_history_rejects_a_failed_trial_or_missing_acceptance(self):
        from installed_services_probe import FILES, MENU, labels, profile_steps, steps, verify
        controls = {}
        receipt = dict(operator_controls=controls)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            for stage, log in FILES.items():
                trace = ''
                offsets = controls[stage] = []
                for _, lines in profile_steps(stage):
                    trace += '\x1b[2J\x1b[H' + '\r\n'.join(lines)
                    offsets.append(len(trace))
                for cmd, *parts in steps(stage, False) + steps(stage, True):
                    for lines in [labels(cmd, parts), MENU]:
                        trace += '\x1b[2J\x1b[H' + '\r\n'.join(lines)
                        offsets.append(len(trace))
                (work / log).write_bytes(trace.encode())
            verify(work, receipt)
            second = work / FILES['retrieve']
            saved = second.read_bytes()
            for original, changed in [(b'TRIAL COMPLETED', b'TRIAL CANCELLED'),
                                      (b'REVISION 3', b'REVISION 2'), (b'SSH ACTIVE', b'SSH HALTED'),
                                      (b'X [ X ] *AUDIT', b'X [ ] *AUDIT'),
                                      (b'NEWOPER', b'UNKNOWN')]:
                second.write_bytes(saved.replace(original, changed))
                with self.assertRaises(ValueError):
                    verify(work, receipt)
            second.write_bytes(saved)
            controls['retrieve'].pop()
            with self.assertRaises(ValueError):
                verify(work, receipt)

    def test_console_receipt_depends_on_order_total_and_private_disk_overlay(self):
        from installed_console_probe import LOG, steps, verify
        oid = 'QA' + SQL_MARKER[:8]
        positions = []
        trace = ''
        for _, title, value in steps(oid, operations=True):
            trace += f'\x1b[2J\x1b[H{title}\r\n{value}'
            positions.append(len(trace))
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            drive = 'if=virtio,format=qcow2,file=guest.qcow2'
            argv = ['-nic', 'none', '-drive', drive]
            console = dict(oid=oid, positions=positions, original_disk='b' * 64, operations=True,
                           argv=[*argv[:-1], drive + ',snapshot=on'])
            receipt = dict(console=console, sql_marker=SQL_MARKER, disk_only_argv=argv,
                           serial_sha256={LOG: hashlib.sha256(trace.encode()).hexdigest()})
            (work / LOG).write_bytes(trace.encode())
            verify(work, receipt)
            with self.assertRaisesRegex(ValueError, 'Linux/400 Main Menu'):
                verify(work, dict(receipt, source_commit='42d5eb1eb1038e1e7faa6001a343846d652bedb2'))
            with self.assertRaises(ValueError):
                verify(work, dict(receipt, console=dict(console, operations=False)))
            with self.assertRaises(ValueError):
                verify(work, dict(receipt, console=dict(console, argv=argv)))
            with self.assertRaises(ValueError):
                verify(work, dict(receipt, console=dict(console, positions=positions[:-1])))
            wrong = trace.replace('Net 3.20', 'Net 0.00')
            (work / LOG).write_bytes(wrong.encode())
            receipt['serial_sha256'][LOG] = hashlib.sha256(wrong.encode()).hexdigest()
            with self.assertRaises(ValueError):
                verify(work, receipt)

    def test_read_preserves_utf8_across_arbitrary_serial_boundaries(self):
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch('test_ci_iso_install.subprocess.Popen'), \
                mock.patch('test_ci_iso_install.os.read', side_effect=[b'caf\xc3', b'\xa9s']):
            log = Path(directory) / 'install.log'
            with Guest([], log, 'private') as guest:
                guest.read()
                guest.read()
                self.assertEqual(guest.serial, 'cafés')
            self.assertEqual(log.read_text(), 'cafés')

    def test_fragmented_ipl_failure_is_rejected_with_its_cause_and_no_secrets(self):
        prefix = b'Linux/400 IPL failed (C'
        for suffix, expected, log_tail in [
                (b'alledProcessError) umount /l400\n', 'Guest failed', 'umount /l400\n'),
                (b'alledProcessError) secret\n', 'echoed', '[redacted]\n'),
                (b'', 'Guest failed', '(C')]:
            with self.subTest(suffix=suffix), tempfile.TemporaryDirectory() as directory, \
                    mock.patch('test_ci_iso_install.subprocess.Popen'), \
                    mock.patch('test_ci_iso_install.select.select', return_value=([True], [], [])), \
                    mock.patch('test_ci_iso_install.os.read', side_effect=[prefix, suffix]):
                log = Path(directory) / 'install.log'
                with self.assertRaisesRegex(RuntimeError, expected), Guest([], log, 'secret') as guest:
                    guest.read()
                self.assertTrue(log.read_text().endswith(log_tail))

    def test_truncated_ipl_failure_does_not_wait_for_another_byte_indefinitely(self):
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch('test_ci_iso_install.subprocess.Popen'), \
                mock.patch('test_ci_iso_install.select.select', return_value=([], [], [])) as waiting, \
                mock.patch('test_ci_iso_install.os.read', return_value=b'Linux/400 IPL failed'):
            with self.assertRaisesRegex(RuntimeError, 'Guest failed'), \
                    Guest([], Path(directory) / 'install.log', 'secret') as guest:
                guest.read()
            self.assertLessEqual(waiting.call_args.args[3], 2)

    def test_same_private_disk_without_iso_or_network(self):
        files = [Path('/test') / name for name in ('candidate.iso', 'code', 'vars', 'guest.qcow2')]
        install = install_arguments(*files)
        boot = disk_only_arguments(*files)
        for command in (install, boot):
            self.assertEqual(command[command.index('-nic') + 1], 'none')
            self.assertEqual(command[command.index('-monitor') + 1], 'none')
            self.assertIn('if=virtio,format=qcow2,file=/test/guest.qcow2', command)
        self.assertIn('if=ide,media=cdrom,format=raw,readonly=on,file=/test/candidate.iso', install)
        self.assertNotIn('cdrom', ' '.join(boot))
        self.assertNotIn('candidate.iso', ' '.join(boot))
        self.assertIn('order=c', boot)

    def test_only_successful_rendered_runtime_result_confirms_persistence(self):
        output = response(READ, MARKER)
        self.assertTrue(command_succeeded(output, READ, MARKER))
        for wrong in (output.replace('CPF0000', 'CPF0001'), output.replace(READ, CREATE),
                      output + '\x1b[2J', output + '\x1b[3;10H0', READ + '\r\n' + MARKER):
            self.assertFalse(command_succeeded(wrong, READ, MARKER))

    def test_replay_matches_incrementally_drawn_results_and_rejects_stale_or_incomplete_frames(self):
        report = dict(dtaara_marker=MARKER, sql_marker=SQL_MARKER)
        # Leave the sixth digit on the SQL result row from the preceding
        # screen. The guest writes only the other eleven digits.
        trace = restored_trace()
        sql_start = trace.rindex('\x1b[2J')
        left, right = SQL_MARKER[:5], SQL_MARKER[6:]
        kept = '\x1b[5;6H' + SQL_MARKER[5] + '\x1b[?25h'
        redraw = (trace[:sql_start] + kept
                  + trace[sql_start:].removeprefix('\x1b[2J').replace(SQL_MARKER, left + '\x1b[5;7H' + right))
        self.assertNotIn(SQL_MARKER, redraw)
        self.assertTrue(persistence_visible(redraw + '\x1b[2J', report))
        end = '\x1b[?25h'
        for bad in (redraw.replace(kept, ''), redraw.replace(kept, kept + '\x1b[2J'),
                    redraw.replace('5;7H', '5;8H'), redraw.replace(READ, 'SESSION'),
                    redraw.replace('CPF0000 Query', 'CPF0001 Query'), redraw.removesuffix(end),
                    trace.removesuffix(end) + '\x1b[5;1HX' + end, trace[sql_start:] + trace[:sql_start],
                    MARKER + end + SQL_MARKER + end):
            with self.subTest(bad=bad):
                self.assertFalse(persistence_visible(bad, report))

    def test_distinct_boot_sessions_return_to_menu_and_shutdown_without_reseeding(self):
        session = response('SESSION', 'Session context')
        create = SerialFixture(session, response(CREATE, 'Data area created'), create=True)
        retrieve = SerialFixture(session, response(READ, MARKER))
        for guest in (create, retrieve):
            installed_session(guest, MARKER, SQL_MARKER, guest is create, lambda _: None)
            self.assertTrue(guest.off)
            self.assertIn(b'SESSION\r', guest.sent)
            self.assertEqual(guest.sent[-2:], [b'PWRDWNSYS\r', b'\r'])
        self.assertEqual(create.sent.count((CREATE + '\r').encode()), 1)
        self.assertIn((READ + '\r').encode(), retrieve.sent)
        self.assertNotIn(MARKER.encode(), b''.join(retrieve.sent))
        self.assertNotIn(SQL_MARKER.encode(), b''.join(retrieve.sent))
        self.assertIn((SELECT + '\r').encode(), retrieve.sent)
        self.assertNotIn(b'CRTDTAARA', b''.join(retrieve.sent))

    def test_no_runtime_or_wrong_marker_blocks_acceptance(self):
        session = response('SESSION', 'Session context')
        for guest in (SerialFixture('Runtime unavailable', response(READ, MARKER)),
                      SerialFixture(session, response(READ, 'AAAAAAAAAAAA')),
                      SerialFixture(session, response(READ, MARKER), value=MARKER)):
            with self.assertRaises(TimeoutError):
                installed_session(guest, MARKER, SQL_MARKER, False, lambda _: None)
            self.assertFalse(guest.off)

    def test_upgrade_requires_distinct_media_machines_levels_and_the_same_application(self):
        import copy
        import json
        import uuid
        from test_upgrade_ipl import verify

        revision, pin = '2' * 40, '3' * 64
        receipt = {phase: dict(uuid=str(uuid.uuid4()), phase=phase)
                   for phase in ('prepare', 'save', 'upgrade', 'restore', 'compare', 'recheck')}
        receipt.update(machine=str(uuid.uuid4()), recovered_sha256='4' * 64, original_sha256='1' * 64,
                       transition=dict(machine=str(uuid.uuid4()), iso_sha256=pin, source_commit=revision,
                                       disk_sha256='6' * 64), logs={})
        report = dict(source_commit='1' * 40, iso_sha256='8' * 64, recovery=receipt,
                      dtaara_marker=MARKER, sql_marker=SQL_MARKER)
        before = dict(commands=103, database=7, upgrade=None)
        after = dict(commands=int(command_schema()), database=8, upgrade='CONFIRMED')
        for phase in ('prepare', 'compare', 'recheck'):
            receipt[phase].update(levels=after if phase == 'recheck' else before.copy(), digest='7' * 64,
                                  checks=['order', 'stock'])
        for phase in ('save', 'upgrade'):
            receipt[phase].update(pin='a' * 64, metadata={'profile': 'degraded'})
        with tempfile.TemporaryDirectory() as work:
            root = Path(work) / 'recovery'
            root.mkdir()

            def log(name, content):
                data = content.encode()
                (root / name).write_bytes(data)
                receipt['logs'][name] = hashlib.sha256(data).hexdigest()

            log('upgrade.log', 'PASS UPDSYS on an independent spare with pending IPL and prior SAVSYS intact\n'
                'L400-IMAGE-OK ' + json.dumps(receipt['upgrade']))
            log('application-recheck.log', 'PASS order\nPASS stock\nL400-APP-OK ' + json.dumps(receipt['recheck']))
            log('upgrade-boot.log', restored_trace())
            log('upgrade-reopen.log', SQL_MARKER + '\n' + MARKER)
            with self.assertRaisesRegex(ValueError, 'lacks original data'):
                verify(work, report, revision, pin)
            log('upgrade-reopen.log', restored_trace())
            verify(work, report, revision, pin)
            for phase, key, bad in (
                    ('save', 'pin', '1' * 64), ('restore', 'uuid', receipt['upgrade']['uuid']),
                    ('transition', 'machine', receipt['machine']), ('transition', 'iso_sha256', report['iso_sha256']),
                    ('transition', 'source_commit', '7' * 40), ('transition', 'disk_sha256', receipt['original_sha256']),
                    ('compare', 'digest', '8' * 64), ('compare', 'levels', after),
                    ('recheck', 'levels', dict(after, upgrade='TRYING')), ('prepare', 'levels', dict(before, database=8))):
                altered = copy.deepcopy(report)
                altered['recovery'][phase][key] = bad
                with self.subTest(phase=phase, key=key), self.assertRaises(ValueError):
                    verify(work, altered, revision, pin)
            (root / 'application-recheck.log').write_bytes(b'changed')
            with self.assertRaises(ValueError):
                verify(work, report, revision, pin)
            receipt['recheck']['digest'] = '5' * 64
            log('application-recheck.log', 'PASS order\nPASS stock\nL400-APP-OK ' + json.dumps(receipt['recheck']))
            with self.assertRaises(ValueError):
                verify(work, report, revision, pin)
            receipt['recheck']['digest'] = '7' * 64
            log('application-recheck.log', 'PASS order\nPASS stock\nL400-APP-OK ' + json.dumps(receipt['recheck']))
            log('upgrade-reopen.log', MARKER)
            with self.assertRaises(ValueError):
                verify(work, report, revision, pin)

    def test_digest_must_match_before_and_after(self):
        with tempfile.TemporaryDirectory() as directory:
            iso = Path(directory) / 'candidate.iso'
            iso.write_bytes(b'fixture')
            digest = hashlib.sha256(iso.read_bytes()).hexdigest()
            verify_digest(iso, digest)
            for content in (b'changed', b''):
                iso.write_bytes(content)
                with self.assertRaises(ValueError):
                    verify_digest(iso, digest)

    def test_echoed_password_split_across_reads_fails_and_is_redacted(self):
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch('test_ci_iso_install.subprocess.Popen'), \
                mock.patch('test_ci_iso_install.os.read', side_effect=[b'begin ABC', b'DEF end']):
            log = Path(directory) / 'install.log'
            with self.assertRaisesRegex(RuntimeError, 'echoed'):
                with Guest([], log, 'ABCDEF') as guest:
                    guest.read()
                    guest.read()
            self.assertEqual(log.read_bytes(), b'begin [redacted] end')

    def test_direct_install_gate_rejects_skip_missing_path_or_missing_digest(self):
        script = Path(__file__).with_name('test_release_rc.sh').resolve()
        with tempfile.TemporaryDirectory() as directory:
            env = dict(PATH=os.environ['PATH'], L400_SRC_DIR=directory,
                       L400_RELEASE_GATE='install-qemu', RUN_E2E_INSTALL='1')
            for overrides, required in (({'RUN_E2E_INSTALL': '0'}, 'RUN_E2E_INSTALL=1'),
                                        ({}, 'L400_RC_ISO_PATH'),
                                        ({'L400_RC_ISO_PATH': 'unused.iso'}, 'L400_RC_ISO_SHA256')):
                result = subprocess.run(['bash', script], env={**env, **overrides},
                                        text=True, capture_output=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(required, result.stderr)
            self.assertFalse(list(Path(directory).iterdir()))


if __name__ == '__main__':
    unittest.main()
