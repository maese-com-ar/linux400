#!/usr/bin/env python3
"""Important opt-in/profile, protocol and source preparation contracts."""
import importlib.util
import json
from pathlib import Path
import struct
import stat
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

spec = importlib.util.spec_from_file_location('live_demo', Path(__file__).resolve().parents[1]/'runtime/l400_live_demo.py')
demo = importlib.util.module_from_spec(spec)
spec.loader.exec_module(demo)


class DemoTests(unittest.TestCase):
    def invoke(self, metadata, allowed=True):
        with patch.object(demo,'validate_mode',side_effect=None if allowed else RuntimeError('not explicit live')) as validate, patch.object(demo.os,'open',return_value=9) as opened, patch.object(demo.os,'fstat',return_value=metadata), patch.object(demo.os,'fchmod') as change, patch.object(demo.os,'close') as closed:
            error=None
            try:demo.prepare_demo_null()
            except RuntimeError as caught:error=caught
            return error,validate,opened,change,closed

    def metadata(self,mode=0o660,uid=0,gid=0,device=None,kind=stat.S_IFCHR):
        return SimpleNamespace(st_mode=kind|mode,st_uid=uid,st_gid=gid,st_rdev=demo.os.makedev(1,3) if device is None else device)

    def test_exact_null_transition_only(self):
        error,validate,opened,change,closed=self.invoke(self.metadata())
        self.assertIsNone(error);validate.assert_called_once()
        self.assertTrue(opened.call_args.args[1] & demo.os.O_NOFOLLOW)
        change.assert_called_once_with(9,0o666);closed.assert_called_once_with(9)

    def test_existing_standard_mode_no_effect(self):
        error,_,_,change,closed=self.invoke(self.metadata(mode=0o666))
        self.assertIsNone(error);change.assert_not_called();closed.assert_called_once()

    def test_other_devices_owners_groups_or_modes_never_changed(self):
        for metadata in [self.metadata(kind=stat.S_IFREG),self.metadata(device=demo.os.makedev(1,5)),self.metadata(uid=101),self.metadata(gid=101),self.metadata(mode=0o600),self.metadata(mode=0o2660)]:
            error,_,_,change,closed=self.invoke(metadata)
            self.assertIsNotNone(error);change.assert_not_called();closed.assert_called_once()

    def test_mode_guard_precedes_even_open(self):
        error,_,opened,change,closed=self.invoke(self.metadata(),allowed=False)
        self.assertIsNotNone(error);opened.assert_not_called();change.assert_not_called();closed.assert_not_called()

    def test_descriptor_is_closed_on_stat_and_chmod_errors(self):
        for stage in ('fstat', 'fchmod'):
            with self.subTest(stage=stage), patch.object(demo, 'validate_mode'), \
                 patch.object(demo.os, 'open', return_value=9), \
                 patch.object(demo.os, 'fstat', return_value=self.metadata()) as inspected, \
                 patch.object(demo.os, 'fchmod') as change, \
                 patch.object(demo.os, 'close') as closed:
                failed = inspected if stage == 'fstat' else change
                failed.side_effect = OSError('device operation failed')
                with self.assertRaisesRegex(OSError, 'device operation failed'):
                    demo.prepare_demo_null()
                closed.assert_called_once_with(9)
                if stage == 'fstat':
                    change.assert_not_called()

    def test_null_guard_is_before_any_database_setup(self):
        with patch.object(demo, 'prepare_demo_null', side_effect=RuntimeError('guard failed')), \
             patch.object(demo.pwd, 'getpwnam') as account, \
             patch.object(demo.subprocess, 'run') as run, \
             patch.object(demo.subprocess, 'Popen') as spawn:
            with self.assertRaisesRegex(RuntimeError, 'guard failed'):
                demo.serve()
            account.assert_not_called()
            run.assert_not_called()
            spawn.assert_not_called()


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

    def test_image_compiler_config_uses_existing_trusted_paths(self):
        source=Path(__file__).resolve().parents[1]/'runtime/live-demo-toolchain.json'
        config=json.loads(source.read_text())
        self.assertEqual(config,{'library_directory':'/lib/l400','c':'/opt/l400/bin/c400c',
                                 'cl':'/opt/l400/bin/clc','cobol':'/opt/l400/bin/cob400c'})
        self.assertEqual(str(demo.TOOLCHAIN),'/opt/l400/live-demo-toolchain.json')
        self.assertNotIn('password',config)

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
        with patch.object(session,'receive',return_value=struct.pack('!I',1024*1024+1)):
            with patch.object(demo.socket,'socket') as socket:
                session.socket=socket.return_value
                with self.assertRaisesRegex(RuntimeError,'Oversize'): session.call('WRKJOB')
                self.assertEqual(session.socket.sendall.call_count,1)
        body=json.dumps({'version':1,'code':'CPF9802','message':'denied'}).encode()
        with patch.object(session,'receive',side_effect=[struct.pack('!I',len(body)),body]):
            with self.assertRaisesRegex(RuntimeError,'denied'): session.call('CALL')

    def test_zero_frame_and_wrong_protocol_version(self):
        session=object.__new__(demo.Session);session.socket=Mock()
        with patch.object(session,'receive',return_value=struct.pack('!I',0)):
            with self.assertRaisesRegex(RuntimeError,'Oversize'): session.call('SESSION')
        body=json.dumps({'version':2,'code':'CPF0000'}).encode()
        with patch.object(session,'receive',side_effect=[struct.pack('!I',len(body)),body]):
            with self.assertRaisesRegex(RuntimeError,'version'): session.call('SESSION')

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
        self.assertIn('getuid()!=account->pw_uid',demo.SOURCE)
        self.assertIn('getpwnam("nobody")',demo.SOURCE)
        self.assertIn('getgroups(0,NULL)!=0',demo.SOURCE)
        self.assertIn('PR_GET_NO_NEW_PRIVS',demo.SOURCE)
        self.assertIn('pg_sleep(10)',demo.SOURCE)
        self.assertNotIn('system(',demo.SOURCE)

    def test_environment_drops_inherited_descriptor(self):
        with patch.dict(demo.os.environ,{'L400_RUNTIME_FD':'8','L400_RUNTIME_SOCKET':'/real/socket'}):
            env=demo.environment()
            self.assertNotIn('L400_RUNTIME_FD',env)
            self.assertNotIn('L400_RUNTIME_SOCKET',env)
            self.assertEqual(env['L400_ROOT'],'/run/l400-live-demo/objects')

    def test_recorded_failure_cannot_restart_or_reinitialize(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)
            (base/'failed').write_text('first startup cause\n')
            original=Path.lstat
            def metadata(path,*args,**kwargs):
                if path == base:
                    return SimpleNamespace(st_uid=0,st_mode=0o40700)
                return original(path,*args,**kwargs)
            with patch.object(demo,'BASE',base), patch.object(Path,'lstat',metadata), patch.object(demo.subprocess,'Popen',side_effect=AssertionError('unsafe retry')) as spawn, patch.object(demo.sys,'stderr'):
                with self.assertRaisesRegex(RuntimeError,'failed previously'): demo.console()
                spawn.assert_not_called()
                self.assertEqual((base/'failed').read_text(),'first startup cause\n')

    def test_database_waits_for_accepting_not_merely_socket_path(self):
        pg=Mock();pg.poll.return_value=None
        with patch.object(demo.subprocess,'run',side_effect=[Mock(returncode=1),Mock(returncode=1),Mock(returncode=0)]) as run, patch.object(demo.time,'sleep') as sleep:
            demo.wait_postgres(pg,Path('/usr/libexec/postgresql18'))
            self.assertEqual(run.call_count,3)
            self.assertEqual(sleep.call_count,2)
            self.assertIn('/run/l400-live-demo/pgsocket',run.call_args.args[0])
            self.assertEqual(run.call_args.kwargs['timeout'],5)

    def test_database_death_fails_without_external_fallback(self):
        pg=Mock();pg.poll.return_value=1
        with patch.object(demo.subprocess,'run') as run:
            with self.assertRaisesRegex(RuntimeError,'ready'): demo.wait_postgres(pg,Path('/private'))
            run.assert_not_called()

    def test_database_startup_has_deadline(self):
        pg=Mock();pg.poll.return_value=None
        with patch.object(demo.time,'monotonic',side_effect=[0,61]), patch.object(demo.subprocess,'run') as run:
            with self.assertRaisesRegex(RuntimeError,'ready'): demo.wait_postgres(pg,Path('/private'))
            run.assert_not_called()

    def test_redacts_synthetic_role_passwords(self):
        self.assertEqual(demo.redact("PASSWORD 'abcdef' password=foo"),'PASSWORD [redacted] password=[redacted]')


if __name__=='__main__': unittest.main()
