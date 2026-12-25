"""Protocol checks only. No kernel attachments, block devices or real mounts."""
import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from test_ci_iso_install import catalog_guid

module = Path(__file__).resolve().parents[1] / "runtime/l400_installed_storage.py"
spec = importlib.util.spec_from_file_location("installed_storage", module)
storage = importlib.util.module_from_spec(spec)
spec.loader.exec_module(storage)


class InstalledStorage(unittest.TestCase):
    uuid = "e5b7c642-b362-4119-9802-ddbce87de001"
    pool = "l400_1234567890abcdef"

    def test_receipt_requires_four_live_bindings_and_the_measured_artifact(self):
        current = storage.instance(os.getpid())
        self.assertEqual(current.split(":")[2], str(os.getpid()))
        identities = ("loader", current, "runtime", "postgres")
        workers = "L400-WORKERS-1 loader runtime\n"
        digest = "b" * 64
        report = dict.fromkeys(("loader_status_trusted", "loader_hooks_ok", "loader_policy_ok", "loader_catalog_ok",
                                "loader_enforcement_ready", "phase3_enforcement_ready"), "yes")
        report.update(job_cgroup_enforcement="active", loader_bpf_sha256=digest)
        self.assertEqual(storage.receipt(10, digest, identities, workers, report),
                         f"L400PLAT1 10 {digest} loader {current} runtime postgres\n".encode())
        for key in report:
            with self.subTest(key=key), self.assertRaises(RuntimeError):
                storage.receipt(10, digest, identities, workers, {**report, key: "no"})
        for bad in (workers * 2, workers.replace("loader", "other"), workers.replace("runtime", "stale")):
            with self.assertRaises(RuntimeError):
                storage.receipt(10, digest, identities, bad, report)
        with self.assertRaises(RuntimeError):
            storage.receipt(10, digest, (*identities[:3], current), workers, report)

    def test_exact_pool_and_partition_required(self):
        record = f"l400-zfs-1 {self.pool} 123 {self.uuid}\n"
        self.assertEqual(storage.parse_record(record), (self.pool, "123", self.uuid))
        for bad in ["", record * 2, record.rstrip(), record.replace("123 ", "0 "),
                    record.replace(self.pool, "-a"), record.replace("123 ", str(2**64) + " "),
                    record.replace(self.uuid, "/dev/sdb1")]:
            with self.subTest(record=bad), self.assertRaises(RuntimeError):
                storage.parse_record(bad)

    def test_missing_or_wrong_disk_never_imports(self):
        with (patch.object(storage, "platform"), patch.object(storage, "target_disk", return_value=("disk", self.uuid)),
              patch.object(storage, "read_record", return_value=(self.pool, "123", "other")),
              patch.object(storage, "enable_controllers") as activate, patch.object(storage, "run") as run):
            with self.assertRaisesRegex(RuntimeError, "partition identity"):
                with storage.installed():
                    self.fail("unexpected startup")
            activate.assert_not_called()
            run.assert_not_called()

    def test_existing_mount_contents_are_never_hidden(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "l400").mkdir()
            (root / "l400/QGPL").mkdir()
            with patch.object(storage, "run") as run, self.assertRaisesRegex(RuntimeError, "hide"):
                storage.mount_catalog(root, self.pool, "123", "/dev/vda3")
            run.assert_not_called()

    def test_pool_requires_healthy_single_device_and_sa(self):
        good = ["123", "pool ONLINE\n /dev/vda3 ONLINE", "ONLINE", "legacy", "sa", "off", "off"]
        with patch.object(storage, "run", side_effect=good):
            storage.validate(self.pool, "123", "/dev/vda3")
        for index, wrong in enumerate(["456", "/dev/vdb3 ONLINE", "DEGRADED", "auto", "dir", "on", "on"]):
            answers = list(good)
            answers[index] = wrong
            with self.subTest(index=index), patch.object(storage, "run", side_effect=answers), self.assertRaises(RuntimeError):
                storage.validate(self.pool, "123", "/dev/vda3")

    def test_live_sample_binds_health_and_guid_to_one_observation(self):
        replies = {'findmnt': self.pool, 'zpool': 'health\tONLINE\nguid\t123',
                   'zfs': 'sa', storage.LOADER: 'loader_status_trusted=yes'}
        def observe(*args, timeout):
            self.assertEqual(timeout, 8)
            if args[0] == 'zpool':
                self.assertEqual(args[1:], ('get', '-Hpo', 'property,value', 'guid,health', self.pool))
            return replies[args[0]]

        with patch.object(storage, 'run', side_effect=observe) as commands:
            self.assertEqual(storage.sample(self.pool, '123'), {'loader_status_trusted': 'yes'})
            self.assertEqual(commands.call_count, 4)
            for name, value in [('findmnt', 'other'), ('zpool', 'guid\t456\nhealth\tONLINE'),
                                ('zpool', 'guid\t123\nhealth\tDEGRADED'),
                                ('zpool', 'guid\t123\nhealth\tONLINE\nguid\t123'),
                                ('zfs', 'on'), (storage.LOADER, 'invalid')]:
                with self.subTest(name=name), patch.dict(replies, {name:value}):
                    with self.assertRaises((RuntimeError, ValueError)):
                        storage.sample(self.pool, '123')
        with patch.object(storage, 'run', side_effect=TimeoutError('delayed')):
            with self.assertRaises(TimeoutError):
                storage.sample(self.pool, '123')

    def test_export_rechecks_the_original_pool_and_stops_on_a_busy_mount(self):
        with patch.object(storage, 'target_disk', return_value=(Path('/fixture'), self.uuid)), \
                patch.object(storage, 'read_record', return_value=(self.pool, '123', self.uuid)), \
                patch.object(storage, 'validate') as checked, patch.object(storage, 'run') as run:
            with self.assertRaisesRegex(RuntimeError, 'unrelated'):
                storage.export(Path('/'), expected_guid='456')
            run.assert_not_called()
            run.side_effect = [self.pool, OSError('busy')]
            with self.assertRaisesRegex(OSError, 'busy'):
                storage.export(Path('/'), expected_guid='123')
            self.assertEqual(run.call_count, 2)
            run.assert_called_with('umount', Path('/l400'))
            checked.assert_called_once_with(self.pool, '123', Path('/fixture'))
            run.side_effect = [self.pool, '', '']
            storage.export(Path('/'), expected_guid='123')
            run.assert_called_with('zpool', 'export', self.pool)

    def test_serial_requires_one_matching_export_after_startup(self):
        start = "Linux/400 ZFS 456 xattr=sa /l400 | BPF LSM 25 | BTF | cgroup2 cpu memory pids\r\n"
        end = "Linux/400 ZFS 456 exported /l400\r\n"
        self.assertEqual(catalog_guid(start + end, require_export=True), "456")
        for bad in [start, end + start, start + end * 2, start + end.replace('456', '123'),
                    start + end.strip(), start + end + "Linux/400 IPL failed"]:
            with self.assertRaises(ValueError):
                catalog_guid(bad, require_export=True)

    def test_serial_requires_single_complete_boot(self):
        good = "Linux/400 ZFS 456 xattr=sa /l400 | BPF LSM 25 | BTF | cgroup2 cpu memory pids\r\n"
        self.assertEqual(catalog_guid(good), "456")
        for bad in ["", good * 2, good.replace("25", "12"), good.replace("sa", "on"),
                    good + "Linux/400 IPL failed", good.replace("456", "0")]:
            with self.assertRaises(ValueError):
                catalog_guid(bad)
