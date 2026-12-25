"""Synthetic timings and recovery receipts. No host devices are touched."""
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from recovery_reference import assessment, configure, verify


class ReferenceRecovery(unittest.TestCase):
    def setUp(self):
        sample = dict(bytes=10*1024**3, records=163840, journal=163840, database_bytes=11*1024**3,
                      last_us=1_700_000_000_000_000, sha256='3'*64, memory_kib=8*1024**2-50000, cpu=4)
        self.result = {phase: dict(dataset=sample.copy(), uuid=phase) for phase in ('prepare', 'compare')}
        for phase in ('save', 'restore'):
            self.result[phase] = dict(metadata=dict(disk_bytes=48*1024**3))
        # Test both exact upper bounds and the first unit beyond each.
        self.events = [dict(event=name, monotonic_ns=t*10**9, source_exists=(name == 'saving'),
                            wall_us=sample['last_us'] + t*10**6)
                       for name, t in [('saving', 5), ('loss', 900), ('verified', 4500)]]

    def test_reference_root_rejects_a_legacy_install_and_a_full_volume_before_writes(self):
        import installed_disaster_probe as probe
        from types import SimpleNamespace
        with patch.object(probe, 'Session') as session:
            for total, free in [(6, 4), (22, 15)]:
                with patch.object(probe.shutil, 'disk_usage',
                                  return_value=SimpleNamespace(total=total*1024**3, free=free*1024**3)):
                    with self.assertRaisesRegex(RuntimeError, 'before preparation'):
                        probe.materialize(True)
            session.assert_not_called()
        with patch('builtins.print'):
            probe.check_volume(SimpleNamespace(total=21*1024**3, free=17*1024**3))

    def test_all_keys_are_exercised_once_in_bounded_statements(self):
        import installed_disaster_probe as probe
        self.assertEqual(probe.PAYLOAD * probe.COUNT, 10 * 1024**3)
        for limit, size in [(probe.WRITE_ROWS, 2), (probe.READ_ROWS, 4)]:
            self.assertLessEqual(limit * probe.PAYLOAD, size * 1024**2)
            next_key = 1
            for first, last in probe.ranges(limit):
                self.assertEqual(first, next_key)
                self.assertLessEqual(first, last)
                self.assertLessEqual(last - first + 1, limit)
                next_key = last + 1
            self.assertEqual(next_key, 163841)
        with patch.object(probe, 'COUNT', 33):
            self.assertEqual(list(probe.ranges(32)), [(1, 32), (33, 33)])

    def test_journal_scan_is_bounded_read_only_and_requires_every_record(self):
        import installed_disaster_probe as probe
        expected = [probe.COUNT, probe.COUNT * probe.PAYLOAD, probe.COUNT, 0, 12 * 1024**3]
        with patch.object(probe.subprocess, 'check_output', return_value="|".join(map(str, expected))) as psql:
            self.assertEqual(probe.inspect_journal(), (probe.COUNT, expected[-1]))
            sql = psql.call_args.args[0][-1]
            self.assertTrue(sql.startswith("BEGIN READ ONLY;"))
            self.assertIn("SET LOCAL temp_file_limit = '64MB'", sql)
            for index, delta in [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (3, 1)]:
                bad = expected.copy()
                bad[index] += delta
                psql.return_value = "|".join(map(str, bad))
                with self.assertRaisesRegex(RuntimeError, "Unexpected journal inventory"):
                    probe.inspect_journal()
            psql.reset_mock()
            psql.side_effect = probe.subprocess.CalledProcessError(1, 'psql')
            with self.assertRaises(probe.subprocess.CalledProcessError):
                probe.inspect_journal()
            psql.assert_called_once()

    def test_rotation_closes_each_job_and_stops_without_replay_on_uncertain_result(self):
        import installed_disaster_probe as probe
        from unittest.mock import MagicMock

        for failure in [False, True]:
            jobs = [MagicMock(), MagicMock()]
            steps = []

            def perform(job, start, end):
                steps.append((job, start, end))
                if failure and start == 129:
                    raise TimeoutError('Unknown result')

            with patch.object(probe, 'COUNT', 130), patch.object(probe, 'Session', side_effect=jobs):
                if failure:
                    with self.assertRaises(TimeoutError):
                        probe.apply_ranges(1, perform)
                else:
                    probe.apply_ranges(1, perform)
            self.assertEqual(steps, [(jobs[i // 128], i + 1, i + 1) for i in range(129 if failure else 130)])
            for job in jobs:
                job.close.assert_called_once()

    def test_reconcile_requires_exact_evidence_in_both_stores(self):
        import installed_disaster_probe as probe
        for start, end in [(1, 32), (33, 64)]:
            with patch.object(probe, 'observe_write') as evidence, patch('builtins.print'):
                evidence.return_value = (1, end, 1, end, end, 32, 32)
                self.assertTrue(probe.confirmed_write('a'*32, start, end))
                evidence.return_value = (1, start-1, int(start > 1), start-1, start-1, 0, 0)
                self.assertFalse(probe.confirmed_write('a'*32, start, end))
                for bad in [(0, 0, 0, 0, 0, 0, 0), (1, end, 1, end, end, 31, 32),
                            (1, end, 1, end, end-1, 32, 32), (1, end, 1, end, end, 32, 31)]:
                    evidence.return_value = bad
                    with self.assertRaisesRegex(RuntimeError, 'Unknown N06'):
                        probe.confirmed_write('a'*32, start, end)
        with patch.object(probe.subprocess, 'check_output', return_value='f\n') as query, \
                patch.object(probe.time, 'sleep'), self.assertRaisesRegex(RuntimeError, 'still present'):
            probe.observe_write('a'*32, 1, 32)
        self.assertEqual(query.call_count, 12)
        with self.assertRaises(ValueError):
            probe.observe_write("'invalid", 1, 32)

    def test_only_a_confirmed_absence_can_split_an_interrupted_write(self):
        import installed_disaster_probe as probe
        from unittest.mock import MagicMock
        for state in [True, False, None]:
            jobs = [MagicMock(), MagicMock()]
            calls = []
            jobs[0].info = {"job_id": 'a'*32}

            def write(job, start, end):
                calls.append((start, end))
                if len(calls) == 1:
                    raise probe.UnexpectedResponse("STRSQL", (), {
                        "code": "CPF0001",
                        "message": "SQLSTATE unknown (Transport/Unknown): Database request timed out. Inspect."})

            def observe(*args):
                jobs[0].close.assert_called_once()
                self.assertEqual(args, ('a'*32, 1, 32))
                if state is None:
                    raise RuntimeError('uncertain')
                return state

            with patch.object(probe, 'COUNT', 64), patch.object(probe, 'Session', side_effect=jobs), \
                    patch.object(probe, 'confirmed_write', side_effect=observe):
                if state is None:
                    with self.assertRaisesRegex(RuntimeError, 'uncertain'):
                        probe.apply_ranges(32, write, reconcile_writes=True)
                    self.assertEqual(calls, [(1, 32)])
                else:
                    probe.apply_ranges(32, write, reconcile_writes=True)
                    self.assertEqual(calls, [(1, 32)] + ([] if state else [(1, 16), (17, 32)]) + [(33, 64)])
            self.assertFalse(probe.write_timeout(probe.UnexpectedResponse("STRSQL", (),
                             {"code": "CPF0001", "message": "SQLSTATE 42501"})))

    def test_replay_requires_original_log_and_metrics(self):
        self.result['reference'] = assessment(self.result, self.events)
        self.assertEqual(900_000_000, self.result['reference']['rpo_us'])
        self.assertEqual(3600_000_000_000, self.result['reference']['rto_ns'])
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'timing.log'
            path.write_text(''.join(json.dumps(row)+'\n' for row in self.events))
            self.result['logs'] = {path.name: hashlib.sha256(path.read_bytes()).hexdigest()}
            verify(Path(tmp), self.result)
            self.result['reference']['rpo_us'] -= 1
            with self.assertRaises(ValueError):
                verify(Path(tmp), self.result)
            self.result['reference']['rpo_us'] += 1
            path.write_bytes(b' ' + path.read_bytes())
            with self.assertRaises(ValueError):
                verify(Path(tmp), self.result)

    def test_incomplete_machine_dataset_or_journal_is_refused(self):
        for key, value in [('cpu', 2), ('memory_kib', 1024), ('bytes', 10**10), ('journal', 163839),
                           ('records', 163841), ('database_bytes', 0), ('sha256', '4'*64), ('last_us', 1)]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                altered = copy.deepcopy(self.result)
                altered['compare']['dataset'][key] = value
                assessment(altered, self.events)

    def test_elapsed_time_and_observed_medium_loss_are_mandatory(self):
        for index, key, delta in [(1, 'wall_us', 1), (2, 'monotonic_ns', 1), (0, 'wall_us', -7_000_000),
                                  (1, 'monotonic_ns', -3_000_000_000)]:
            with self.subTest(index=index, key=key), self.assertRaises(ValueError):
                altered = copy.deepcopy(self.events)
                altered[index][key] += delta
                assessment(self.result, altered)
        self.events[1]['source_exists'] = True
        with self.assertRaises(ValueError):
            assessment(self.result, self.events)
        with self.assertRaises(ValueError):
            assessment(self.result, self.events[:1])

    def test_reference_hardware_and_probe_flag_require_kvm(self):
        argv = ['qemu-system-x86_64', '-accel', 'tcg', '-m', '2048', '-smp', '2', '-nic', 'none',
                '-append', 'console=ttyS0 rdinit=/probe/init']
        with self.assertRaises(ValueError):
            configure(argv)
        argv[2] = 'kvm'
        configure(argv)
        self.assertEqual(argv[3:9], ['-m', '8192', '-smp', '4', '-nic', 'none'])
        self.assertEqual(argv[-1].split(), ['console=ttyS0', 'rdinit=/probe/init', 'l400.dr=reference'])

    def test_direct_io_preserves_flush_and_never_reconfigures_iso_or_memory(self):
        with tempfile.TemporaryDirectory() as tmp:
            args = ['qemu-system-x86_64','-machine','q35','-accel','kvm','-m','2048','-smp','2',
                    '-drive','if=none,id=orders,format=qcow2,file=synthetic',
                    '-drive','if=none,id=transfer,format=raw,file=/proc/self/fd/9',
                    '-drive','if=ide,media=cdrom,format=raw,file=image']
            configure(args,Path(tmp))
            self.assertIn('if=none,id=orders,format=qcow2,file=synthetic,cache=none',args)
            self.assertIn('if=ide,media=cdrom,format=raw,file=image',args)
            self.assertIn('if=none,id=transfer,format=raw,file=/proc/self/fd/9',args)
            with self.assertRaises(ValueError):
                configure(args,Path(tmp))

    def test_reference_disks_require_private_directory_and_anonymous_ram(self):
        with tempfile.TemporaryDirectory() as tmp:
            argv = ['qemu-system-x86_64', '-machine', 'q35', '-accel', 'kvm', '-m', '2048', '-smp', '2']
            valid = argv.copy()
            configure(valid, Path(tmp))
            self.assertIn('q35', valid)
            self.assertFalse(any('memory-backend' in item or 'mem-path' in item for item in valid))
            with patch.dict('os.environ', L400_TEST_FILE_RAM='1'), self.assertRaisesRegex(ValueError, 'retired'):
                configure(argv.copy(), Path(tmp))
            for override in ('cache=unsafe', 'cache.no-flush=on'):
                bad = argv + ['-drive', f'if=none,id=orders,format=qcow2,file=test,{override}']
                with self.assertRaisesRegex(ValueError, 'caching'):
                    configure(bad, Path(tmp))
            Path(tmp).chmod(0o750)
            with self.assertRaises(ValueError):
                configure(argv, Path(tmp))
