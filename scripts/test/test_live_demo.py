#!/usr/bin/env python3
"""Important opt-in/profile, protocol and source preparation contracts."""
import importlib.util
import json
from pathlib import Path
import struct
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('live_demo', Path(__file__).resolve().parents[1]/'runtime/l400_live_demo.py')
demo = importlib.util.module_from_spec(spec)
spec.loader.exec_module(demo)


class DemoTests(unittest.TestCase):
    def test_only_explicit_live_existing_root_dev_degraded(self):
        for profile in ('dev','degraded'):
            self.assertTrue(demo.allowed('quiet l400.demo=postgres', 'live\n', 'artifact_profile='+profile, 0))
        for args in (('', 'live', 'artifact_profile=degraded', 0),
                     ('l400.demo=postgres', 'installed', 'artifact_profile=degraded', 0),
                     ('l400.demo=postgres', 'install', 'artifact_profile=degraded', 0),
                     ('l400.demo=postgres', 'rescue', 'artifact_profile=degraded', 0),
                     ('l400.demo=postgres', 'live', 'artifact_profile=full', 0),
                     ('l400.demo=postgres', 'live', 'artifact_profile=degraded', 1000),
                     ('evil-l400.demo=postgres', 'live', 'artifact_profile=dev', 0)):
            self.assertFalse(demo.allowed(*args))

    def test_peer_identity_is_verified(self):
        with patch.object(demo.socket, 'socket'), patch.object(demo.Session, 'call', return_value={'session':{'uid':1000,'profile':'QSECOFR'}}):
            with self.assertRaisesRegex(RuntimeError, 'identity'):
                demo.Session()
        with patch.object(demo.socket, 'socket'), patch.object(demo.Session, 'call', return_value={'session':{'uid':0,'profile':'OTHER'}}):
            with self.assertRaisesRegex(RuntimeError, 'identity'):
                demo.Session()

    def test_partial_response_and_disconnect(self):
        session = object.__new__(demo.Session)
        class Socket:
            def __init__(self): self.chunks=iter([b'a',b'bc',b''])
            def recv(self,count): return next(self.chunks)
        session.socket=Socket()
        self.assertEqual(session.receive(3),b'abc')
        with self.assertRaises(EOFError): session.receive(1)

    def test_oversize_and_error_fail_without_replay(self):
        session=object.__new__(demo.Session)
        with patch.object(session,'receive',return_value=struct.pack('!I',4*1024*1024+1)):
            with patch.object(demo.socket,'socket') as socket:
                session.socket=socket.return_value
                with self.assertRaisesRegex(RuntimeError,'Oversize'): session.call('WRKJOB')
                self.assertEqual(session.socket.sendall.call_count,1)
        body=json.dumps({'code':'CPF9802','message':'denied'}).encode()
        with patch.object(session,'receive',side_effect=[struct.pack('!I',len(body)),body]):
            with self.assertRaisesRegex(RuntimeError,'denied'): session.call('CALL')

    def test_preparation_revision_and_real_call_contract(self):
        class Session:
            def __init__(self): self.calls=[]
            def call(self,*args,**kwargs):
                self.calls.append(args)
                return {'tables':[{'rows':[['member','revision-1']]}]}
        session=Session();demo.prepare(session)
        self.assertEqual(session.calls[-1],('CRTPGM','PGM(QGPL/BATCHPG)','SRCFILE(QGPL/BATCHSRC)','SRCMBR(BATCHDB)'))
        self.assertIn('REVISION(revision-1)',session.calls[-2])
        self.assertIn('L400_RUNTIME_FD',demo.SOURCE)
        self.assertIn('getuid()!=0',demo.SOURCE)
        self.assertIn('pg_sleep(10)',demo.SOURCE)
        self.assertNotIn('system(',demo.SOURCE)

    def test_environment_drops_inherited_descriptor(self):
        with patch.dict(demo.os.environ,{'L400_RUNTIME_FD':'8','L400_RUNTIME_SOCKET':'/real/socket'}):
            env=demo.environment()
            self.assertNotIn('L400_RUNTIME_FD',env)
            self.assertNotIn('L400_RUNTIME_SOCKET',env)
            self.assertEqual(env['L400_ROOT'],'/run/l400-live-demo/objects')

    def test_redacts_synthetic_role_passwords(self):
        self.assertEqual(demo.redact("PASSWORD 'abcdef' password=foo"),'PASSWORD [redacted] password=[redacted]')


if __name__=='__main__': unittest.main()
