"""Regression tests for the boot menu and the live root's terminal routes."""

import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import console_login as login


class ConsoleEntry(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(TemporaryDirectory()))
        self.put("etc/passwd", b"qsecofr:x:0:0:Linux/400 Security Officer:/home/qsecofr:/usr/local/bin/l400-session\n")
        self.put("etc/shadow", b"qsecofr:fixture:20000:0:99999:7:::\n", 0o640)
        self.put("etc/motd", b"")
        self.put("opt/l400/profile", b"artifact_profile=degraded\n")
        self.put("etc/inittab",
                 b"tty1::respawn:/sbin/getty -n -l /usr/local/bin/l400-console-autologin 115200 tty1 linux\n"
                 b"ttyS0::respawn:/sbin/getty -L -n -l /usr/local/bin/l400-console-autologin 115200 ttyS0 vt100\n")
        self.put("etc/profile.d/l400-env.sh", b'export L400_ROOT="/l400"\n')
        self.put("home/qsecofr/.profile", b"exec /usr/local/bin/l400-session\n")
        for name, source in login.SCRIPTS.items():
            self.put(name, (login.RUNTIME / source).read_bytes(), 0o755)
        for name in login.ELFS:
            self.put(name, b"\x7fELFfixture", 0o755)
        (self.root / login.TUI).symlink_to("/opt/l400/bin/os400-tui")

    def put(self, name, data, mode=0o644):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        path.chmod(mode)

    def test_profile_and_console_routes(self):
        self.assertEqual(login.inspect(self.root, "degraded")["consoles"], ["tty1", "ttyS0"])
        with self.assertRaises(ValueError):
            login.inspect(self.root, "full")
        self.put("etc/inittab", (self.root / "etc/inittab").read_bytes() + b"ttyS0::respawn:/bin/sh\n")
        with self.assertRaises(ValueError):
            login.inspect(self.root)

    def test_duplicate_account_blank_credential_and_installed_marker(self):
        for path, addition in (("etc/passwd", b"other:x:0:0:root:/:/bin/sh\n"),
                               ("etc/shadow", b"root:fixture:20000:0:99999:7:::\n"),
                               ("etc/shadow", b"qsecofr:fixture:20000:0:99999:7:::\n")):
            file = self.root / path
            original = file.read_bytes()
            file.write_bytes(original + addition)
            with self.assertRaises(ValueError):
                login.inspect(self.root)
            file.write_bytes(original)
        shadow = self.root / "etc/shadow"
        original = shadow.read_bytes()
        shadow.write_bytes(original.replace(b"fixture", b""))
        with self.assertRaises(ValueError):
            login.inspect(self.root)
        shadow.write_bytes(original)
        self.put(login.MARKER, b"installed")
        with self.assertRaises(ValueError):
            login.inspect(self.root)

    def test_changed_script_non_executable_unsafe_mode_and_link(self):
        for field, mode in (("etc/shadow", 0o644), (login.ELFS[1], 0o700),
                            ("usr/local/bin/l400-session", 0o777),
                            ("usr/local/bin/l400-session", 0o711)):
            path = self.root / field
            original = path.stat().st_mode
            path.chmod(mode)
            with self.assertRaises(ValueError):
                login.inspect(self.root)
            path.chmod(original)
        script = "usr/local/bin/l400-session"
        self.put(script, b"exit 1\n", 0o755)
        with self.assertRaises(ValueError):
            login.inspect(self.root)
        (self.root / script).unlink()
        (self.root / script).symlink_to(login.RUNTIME / login.SCRIPTS[script])
        with self.assertRaises(ValueError):
            login.inspect(self.root)

    def test_assembled_menu_exposes_demo_only_when_supported(self):
        builder = (login.RUNTIME.parent / "build/build_iso.sh").read_text().rsplit('\nmain "$@"', 1)[0]
        self.put("opt/l400/kernel-lsm", b"lsm=landlock,bpf\n")
        grub = self.root / "iso_work/iso_root/boot/grub"
        grub.mkdir(parents=True)
        for profile in ("dev", "degraded", "full"):
            self.put("opt/l400/profile", f"artifact_profile={profile}\n".encode())
            subprocess.run(["bash", "-c", builder + "\nwrite_grub_cfg"], timeout=10, check=True,
                           env=dict(PATH=os.defpath, ROOTFS_DIR=str(self.root), OUTPUT_DIR=str(self.root),
                                    L400_SRC_DIR=str(login.RUNTIME.parents[1]), ARTIFACT_PROFILE="degraded"))
            menu = (grub / "grub.cfg").read_text()
            login.boot_menu(menu, profile)
            self.assertEqual("l400.demo=postgres" in menu, profile != "full")
            self.assertEqual(menu.count("lsm=landlock,bpf"), 3 if profile == "full" else 0)
            for changed in (menu.replace("default=0", "default=1"), menu.replace("l400.install", "l400.live"),
                            menu.replace("l400.live=1", "l400.live=1 l400.demo=postgres", 1)):
                with self.assertRaises(ValueError):
                    login.boot_menu(changed, profile)
            with self.assertRaises(ValueError):
                login.boot_menu(menu, "dev" if profile == "full" else "full")

    def test_hash_is_required_before_extraction(self):
        self.put("image.iso", b"wrong")
        with patch.object(login.subprocess, "run") as run, self.assertRaises(ValueError):
            login.inspect_iso(self.root / "image.iso", "0"*64, "full")
        run.assert_not_called()

    def test_installed_console_must_use_product_sign_on(self):
        # Execute the trusted entry script only, with absolute targets
        # substituted by local recorders. No login or installer runs.
        entry = (login.RUNTIME / "l400-console-autologin.sh").read_text()
        entry = entry.replace("/etc/l400/installed", '"$L400_RUN_DIR/installed"')
        entry = entry.replace("/home/qsecofr", '"$L400_RUN_DIR"')
        for name, route in (("/usr/local/bin/l400-installer", "installer"),
                            ("/usr/local/bin/l400-session", "sign-on"), ("/bin/busybox", "live")):
            self.assertIn("exec " + name, entry)
            entry = entry.replace("exec " + name, "exec /bin/echo " + route)

        def boot(mode):
            self.put("boot-mode", mode.encode())
            return subprocess.run(["/bin/sh", "-c", entry], stdin=subprocess.DEVNULL, text=True,
                                  capture_output=True, timeout=5,
                                  env=dict(L400_RUN_DIR=str(self.root), PATH=os.defpath))

        self.assertEqual(boot("install").stdout.strip(), "installer")
        self.assertEqual(boot("live").stdout.strip(), "live login -f qsecofr")
        before = boot("installed")
        self.assertNotEqual(before.returncode, 0)
        self.assertEqual(before.stdout, "")
        self.put("installed", b"ok")
        self.assertEqual(boot("installed").stdout.strip(), "sign-on")
