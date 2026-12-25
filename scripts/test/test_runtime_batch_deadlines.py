"""A captured timeout never certifies an unknown service result."""
import unittest

from runtime_batch_database_probe import deadline_settlement, verify_log_display


KILLED = """CPF0001 CALL stopped: elapsed execution deadline exceeded; check committed effects
Command history:
1 req=1 depth=0 CALL INTENT
2 req=1 depth=0 CALL CPF0001"""
NATIVE = KILLED.replace('Command history:', """Native program output (Signal(9)):
BATCHDB-NATIVE uid=1000 pid=245
BATCHDB-NATIVE-WAIT

Command history:""")
INTERRUPTED = """CPF0001 Private CALL cancelled before result delivery (elapsed execution deadline exceeded). Check committed effects. No replay.
Native program output (Interrupted):
BATCHDB-NATIVE uid=1000 pid=245

Command history:
1 req=1 depth=0 CALL INTENT
2 req=2 depth=1 RUNSQL INTENT
3 req=2 depth=1 RUNSQL CPF0000
4 req=4 depth=1 RUNSQL INTENT
5 req=4 depth=1 RUNSQL CPF0001
6 req=1 depth=0 CALL CPF0001"""


class BatchDeadlineTests(unittest.TestCase):
    def setUp(self):
        self.killed = dict(DATABASE_CONTEXT='POSTGRESQL', EFFECTIVE_EXECUTION_SECONDS='1',
                           STATE='Failed', RESULT='Signal(9)', PID='245', UID='1000')
        self.stopped = dict(self.killed, STATE='Interrupted', RESULT='Interrupted')
        self.active = dict(self.stopped, EFFECTIVE_EXECUTION_SECONDS='4')
        self.native = dict(self.killed, EFFECTIVE_EXECUTION_SECONDS='4')

    def test_observed_boundary_selects_one_result_for_the_original_race(self):
        self.assertEqual(deadline_settlement('deadline', self.killed, KILLED), 'Failed')
        self.assertEqual(deadline_settlement('deadline', self.stopped, INTERRUPTED), 'Interrupted')
        self.assertEqual(deadline_settlement('nativecut', self.native, NATIVE), 'Failed')
        self.assertEqual(deadline_settlement('sqlcut', self.active, INTERRUPTED), 'Interrupted')

    def test_controlled_scenarios_cannot_substitute_for_each_other(self):
        for mode, row, log in [
                ('nativecut', self.active, INTERRUPTED),
                ('nativecut', self.native, KILLED),
                ('nativecut', self.native, NATIVE.replace('pid=245', 'pid=25')),
                ('nativecut', self.native, NATIVE.replace('BATCHDB-NATIVE-WAIT', '')),
                ('nativecut', self.native, NATIVE.replace('BATCHDB-NATIVE-WAIT', 'BATCHDB-POSTGRES-OK')),
                ('nativecut', self.native, NATIVE.replace('2 req=1', '2 req=2 depth=1 RUNSQL INTENT\n3 req=1')),
                ('sqlcut', dict(self.killed, EFFECTIVE_EXECUTION_SECONDS='4'), KILLED),
                ('sqlcut', self.stopped, INTERRUPTED),
                ('deadline', self.active, INTERRUPTED),
                ('deadline', self.stopped, KILLED),
                ('deadline', self.killed, INTERRUPTED),
                ('deadline', dict(self.killed, RESULT='Exit(1)'), KILLED),
                ('deadline', dict(self.killed, DATABASE_CONTEXT='NONE'), KILLED),
                ('deadline', dict(self.stopped, RESULT='InterruptedAcknowledged'), INTERRUPTED)]:
            with self.subTest(mode=mode, row=row), self.assertRaises(ValueError):
                deadline_settlement(mode, row, log)

    def test_unattributed_stop_or_different_worker_is_not_proof(self):
        for actual in [
                INTERRUPTED.replace('elapsed execution deadline exceeded', 'explicit cancellation requested'),
                INTERRUPTED.replace('elapsed execution deadline exceeded', 'calling session disconnected'),
                'CPF0001 Failed\n' + INTERRUPTED,
                INTERRUPTED.replace('uid=1000', 'uid=1001'),
                INTERRUPTED.replace('pid=245', 'pid=2456'),
                INTERRUPTED.replace('RUNSQL INTENT', 'CALL INTENT'),
                INTERRUPTED.replace('RUNSQL CPF0000', 'RUNSQL CPF0001'),
                INTERRUPTED.replace('RUNSQL CPF0001', 'RUNSQL CPF0000'),
                INTERRUPTED.replace('CALL CPF0001', 'CALL CPF0000'),
                INTERRUPTED.replace('Command history:', 'BATCHDB-POSTGRES-OK\nCommand history:')]:
            with self.subTest(log=actual), self.assertRaises(ValueError):
                deadline_settlement('sqlcut', self.active, actual)


class BatchConsoleTests(unittest.TestCase):
    def setUp(self):
        self.job = dict(NUMBER='5', UID='1000', PID='3333', STATE='Interrupted', RESULT='Interrupted')
        # More than one viewport, with some repeated lines in the middle.
        self.lines = ['CPF0001 Private CALL', 'BATCHDB-NATIVE uid=1000 pid=3333']
        self.lines += [f'{index} RUNSQL' for index in range(13)] + ['CALL CPF0001']
        self.log = '\n'.join(self.lines)
        self.observed = dict(number=5, uid=1000, pid=3333, result='Interrupted', help=['RCVJOB'], captures=[])
        for width, height in ((80, 24), (132, 27)):
            count = height - 13
            pages = []
            for segment in (self.lines[:count], self.lines[-count:]):
                header = [' WRKJOB Number 5 ', ' Tab: Log ', '', '', '']
                pages.append([s.ljust(width) for s in header + [' ' + line for line in segment] + [''] * 7])
            self.observed['captures'].append(dict(width=width, height=height, pages=pages))

    def test_both_sizes_reconstruct_history_and_distinguish_acknowledgement(self):
        verify_log_display(self.job, self.log, self.observed)
        self.job['RESULT'] = 'InterruptedAcknowledged'
        self.observed.update(result='InterruptedAcknowledged', help=['Interruption already acknowledged.'])
        verify_log_display(self.job, self.log, self.observed)
        with self.assertRaises(ValueError):
            verify_log_display(self.job, self.log, dict(self.observed, help=['RCVJOB']))

    def test_wrong_attempt_missing_geometry_and_stale_or_empty_help_are_rejected(self):
        for changes in (dict(number=6), dict(uid=1001), dict(pid=3334),
                        dict(result='InterruptedAcknowledged'), dict(help=[]),
                        dict(captures=self.observed['captures'][:1])):
            with self.subTest(changes=changes.keys()), self.assertRaises(ValueError):
                verify_log_display(self.job, self.log, dict(self.observed, **changes))

    def test_clipping_or_mutating_either_page_fails_even_with_the_other_geometry(self):
        for capture in self.observed['captures']:
            for page, row in ((0, 5), (1, -8)):
                rows = capture['pages'][page]
                original = rows[row]
                rows[row] = ' ' * len(original)
                with self.subTest(width=capture['width'], row=row), self.assertRaises(ValueError):
                    verify_log_display(self.job, self.log, self.observed)
                rows[row] = original


if __name__ == '__main__':
    unittest.main()
