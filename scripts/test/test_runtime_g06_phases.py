#!/usr/bin/env python3
"""Separate source publication and worker setup from the retained SQL job."""
import unittest
from unittest.mock import Mock, patch

from test_runtime_database import prepare_workers

from runtime_g06_cl_probe import exercise, prepare_cl


class ReachedDataPhase(Exception):
    pass


class FreshJob:
    def __init__(self, identity):
        self.identity = identity
        self.compiled = False
        self.requests = []

    def call(self, command, *arguments, **kwargs):
        self.requests.append(command)
        if command == 'SESSION':
            return {'session': {'job_id': self.identity}}
        if command == 'STRSQL':
            if not self.compiled:
                raise AssertionError('Data phase would park SQL before source publication')
            raise ReachedDataPhase()
        if command == 'L400SRC' and 'OP(READ)' in arguments:
            return {'tables': [{'rows': [['source', 'revision-1']]}]}
        if command in {'CRTSRCPF', 'ADDPFM', 'L400SRC'}:
            return {}
        if command == 'CRTCLPGM':
            if 'CRTSRCPF' not in self.requests or 'L400SRC' not in self.requests:
                raise AssertionError('Compile needs its own source setup')
            self.compiled = True
            return {}
        raise AssertionError('Unexpected setup request: ' + command)


class PhaseTests(unittest.TestCase):
    def test_order_workers_are_configured_in_a_fresh_job_for_the_same_uid(self):
        caller = Mock(info=dict(uid=10, job_id="business"))
        with patch("test_runtime_database.Session") as connect:
            operator = connect.return_value
            operator.info = dict(uid=10, job_id="ops")
            operator.call.side_effect = [
                {"tables": [{"columns": ["OBJECT_ID"], "rows": [[identity]]}]}
                for identity in ("S1", "Q2")
            ] + [{}] * 4
            self.assertEqual(prepare_workers("socket", caller, "TESTS", "TESTQ"), ("S1", "Q2"))
            self.assertEqual([call.args for call in operator.call.call_args_list], [
                ("L400CRTSBSD", "SBS(QSYS/TESTS)"), ("L400CRTJOBQ", "JOBQ(QSYS/TESTQ)"),
                ("L400ADDSBSD", "SBS(QSYS/TESTS)", "OBJID(S1)", "MAXACT(2)"),
                ("L400ADDJOBQE", "JOBQ(QSYS/TESTQ)", "OBJID(Q2)", "SBS(QSYS/TESTS)",
                 "SBSID(S1)", "MAXACT(2)"),
                ("STRSBS", "SBS(TESTS)"), ("RLSJOBQ", "JOBQ(TESTQ)")])
            operator.close.assert_called_once()
            caller.call.assert_not_called()

    def test_worker_setup_rejects_caller_reuse_or_wrong_identity_before_creation(self):
        caller = Mock(info=dict(uid=10, job_id="sql"))
        for info in (caller.info, dict(uid=11, job_id="other")):
            with patch("test_runtime_database.Session") as connect:
                operator = connect.return_value
                operator.info = info
                with self.assertRaises(ValueError):
                    prepare_workers("socket", caller, "TESTS", "TESTQ")
                operator.call.assert_not_called()
                operator.close.assert_called_once()

    def test_integrated_preflight_requests_explicit_job_context(self):
        first = FreshJob('one')
        original = first.call
        compilation = []

        def call(command, *arguments, **kwargs):
            if command == 'CRTCLPGM':
                compilation.append(arguments)
            return original(command, *arguments, **kwargs)

        first.call = call
        prepare_cl(first, lambda *args: None, integrated=True)
        self.assertIn('L400CTX(*JOB)', compilation[0])

    def test_same_fresh_job_publishes_source_before_its_first_sql(self):
        first, other = FreshJob('one'), FreshJob('two')

        def check(label, actual, expected=True):
            self.assertEqual(actual, expected, label)

        with self.assertRaises(ReachedDataPhase):
            exercise(first, other, check)
        self.assertTrue(first.compiled)
        self.assertEqual(other.requests, ['SESSION'])
        self.assertLess(first.requests.index('CRTCLPGM'), first.requests.index('STRSQL'))


if __name__ == '__main__':
    unittest.main()
