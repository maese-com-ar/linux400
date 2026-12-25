#!/usr/bin/env python3
"""Regressions for the SSH fixture's image/build-host library boundary."""
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from test_ssh_tui_e2e import dependencies


class DependencyBoundary(unittest.TestCase):
    def test_keeps_image_glibc_loader_and_stages_other_dependencies(self):
        listing = """
        libcrypto.so.3 => /lib/x86_64-linux-gnu/libcrypto.so.3 (0x123)
        libc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x123)
        libm.so.6 => /lib/x86_64-linux-gnu/libm.so.6 (0x123)
        libresolv.so.2 => /lib/x86_64-linux-gnu/libresolv.so.2 (0x123)
        /lib64/ld-linux-x86-64.so.2 (0x123)
        """
        with patch("test_ssh_tui_e2e.run", return_value=SimpleNamespace(stdout=listing)):
            self.assertEqual(dependencies([Path("/usr/sbin/sshd")]), [Path("/lib/x86_64-linux-gnu/libcrypto.so.3"), Path("/usr/sbin/sshd")])

    def test_missing_dependency_fails_before_container_creation(self):
        with patch("test_ssh_tui_e2e.run", return_value=SimpleNamespace(stdout="libcrypto.so.3 => not found")):
            with self.assertRaisesRegex(RuntimeError, "Unavailable dependency"):
                dependencies([Path("/usr/sbin/sshd")])

    def test_shared_dependencies_are_copied_once(self):
        listing = "libcrypto.so.3 => /lib/x86_64-linux-gnu/libcrypto.so.3 (0x123)"
        with patch("test_ssh_tui_e2e.run", return_value=SimpleNamespace(stdout=listing)):
            files = dependencies([Path("/usr/sbin/sshd"), Path("/usr/bin/ssh")])
            self.assertEqual(files.count(Path("/lib/x86_64-linux-gnu/libcrypto.so.3")), 1)
            self.assertEqual(len(files), 3)


if __name__ == "__main__":
    unittest.main()
