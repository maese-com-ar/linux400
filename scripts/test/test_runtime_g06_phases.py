#!/usr/bin/env python3
"""The actual service rejects source publication after SQL resource binding."""
import unittest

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
