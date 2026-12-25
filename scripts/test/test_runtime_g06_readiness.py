#!/usr/bin/env python3
"""Model the real entrypoint window where pg_isready is true before CREATE DB."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from runtime_g06_readiness import command


class ReadinessTests(unittest.TestCase):
    def test_temporary_server_is_not_final_ready_even_when_pg_isready_succeeds(self):
        with tempfile.TemporaryDirectory(prefix='g06-ready-') as tmp:
            root = Path(tmp)
            (root / 'cat').write_text('#!/bin/sh\nprintf "%s" "$G06_TEST_PID1_COMM"\n')
            (root / 'pg_isready').write_text('#!/bin/sh\nexit "$G06_TEST_PG_READY"\n')
            for path in root.iterdir():
                path.chmod(0o700)
            env = os.environ.copy()
            env.pop('ORACLE_SSH_PRIVATE_KEY', None)
            env['PATH'] = str(root) + ':/usr/bin:/bin'
            for pid1, ready_exit, expected in [('sh', 0, False), ('postgres', 0, True), ('postgres', 1, False)]:
                env['G06_TEST_PID1_COMM'] = pid1
                env['G06_TEST_PG_READY'] = str(ready_exit)
                result = subprocess.run(command(), env=env, capture_output=True, timeout=5)
                self.assertEqual(result.returncode == 0, expected, pid1)


if __name__ == '__main__':
    unittest.main()
