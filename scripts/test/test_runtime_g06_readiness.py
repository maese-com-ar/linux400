#!/usr/bin/env python3
"""Model the real entrypoint window where pg_isready is true before CREATE DB."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from runtime_g06_readiness import command
from test_runtime_database import POSTGRES_INIT, POSTGRES_SEND, postgres_admin, start_postgres


class ReadinessTests(unittest.TestCase):
    def test_container_credentials_use_stdin_on_start_restart_and_admin(self):
        with patch('test_runtime_database.run') as run:
            for _ in range(2):
                start_postgres('fixture', 'private-input')
            postgres_admin('fixture', 'private-input', 'SELECT 1')
        self.assertEqual(len(run.call_args_list), 5)
        for index, call in enumerate(run.call_args_list):
            self.assertNotIn('private-input', ' '.join(call.args))
            if index in (0, 2):
                self.assertEqual(call.args, ('docker', 'start', 'fixture'))
            else:
                self.assertEqual(call.args[:4], ('docker', 'exec', '-i', 'fixture'))
                self.assertEqual(call.kwargs, {'input': 'private-input\n'})

    def test_bootstrap_removes_fifo_before_exec_and_recreates_on_restart(self):
        with tempfile.TemporaryDirectory() as tmp:
            def script(source):
                return ['sh', '-ec', source.replace('/run/l400-auth/', './')]

            for _ in range(2):
                check = 'test "$POSTGRES_PASSWORD" = private-input && test ! -e init'
                with subprocess.Popen([*script(POSTGRES_INIT), 'bootstrap', 'sh', '-ec', check],
                                      cwd=tmp, stdin=subprocess.DEVNULL) as child:
                    try:
                        subprocess.run(script(POSTGRES_SEND), cwd=tmp, input=b'private-input\n',
                                       timeout=5, check=True)
                        self.assertEqual(child.wait(timeout=5), 0)
                    finally:
                        if child.poll() is None:
                            child.kill()
                self.assertEqual(list(Path(tmp).iterdir()), [])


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
