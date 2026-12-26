#!/usr/bin/env python3
"""Exercise the distribution entry in a disposable PTY; never configure SSH."""
import errno
import json
import os
from pathlib import Path
import pty
import subprocess
import tempfile
import unittest


class SshTerminalEntry(unittest.TestCase):
    def setUp(self):
        self.owner = tempfile.TemporaryDirectory(prefix="linux400-ssh-entry-")
        self.addCleanup(self.owner.cleanup)
        self.root = Path(self.owner.name)
        self.record = self.root / "entry.json"
        self.marker = self.root / "shell-escaped"
        self.tui = self.root / "product"
        self.tui.write_text("#!/usr/bin/python3\nimport json,os,sys\nfrom pathlib import Path\nPath(os.environ['ENTRY_RECORD']).write_text(json.dumps({'uid':os.getuid(),'term':os.environ['TERM'],'active':os.environ.get('L400_TUI_ACTIVE'),'argv':sys.argv[1:]}))\nsys.exit(int(os.environ.get('ENTRY_EXIT','0')))\n")
        self.tui.chmod(0o700)
        source = Path(__file__).resolve().parents[1] / "runtime/l400-session.sh"
        self.entry = self.root / "session"
        self.entry.write_text(source.read_text().replace("/usr/local/bin/os400-tui", str(self.tui)).replace("/opt/l400/bin/os400-tui", str(self.tui)))
        self.entry.chmod(0o700)

    def run_entry(self, *, terminal=True, args=(), extra=None):
        environment = {k: v for k, v in os.environ.items() if not k.startswith(("SSH_", "L400_"))}
        environment.update(SSH_CONNECTION="192.0.2.1 12345 192.0.2.2 22", TERM="vt100", ENTRY_RECORD=str(self.record))
        environment.update(extra or {})
        if not terminal:
            result = subprocess.run([str(self.entry), *args], env=environment, stdin=subprocess.DEVNULL, capture_output=True, timeout=3)
            return result.returncode, result.stdout + result.stderr
        master, slave = pty.openpty()
        try:
            process = subprocess.Popen([str(self.entry), *args], env=environment, stdin=slave, stdout=slave, stderr=slave)
            try:
                code = process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                self.fail("Entry respawned or failed to close instead of returning")
            os.close(slave)
            slave = -1
            output = b""
            while True:
                try:
                    data = os.read(master, 4096)
                    if not data:
                        break
                    output += data
                except OSError as error:
                    if error.errno != errno.EIO:
                        raise
                    break
            return code, output
        finally:
            if slave >= 0:
                os.close(slave)
            os.close(master)

    def test_interactive_entry_preserves_uid_and_closes_on_success(self):
        code, _ = self.run_entry()
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(self.record.read_text()), {"uid": os.getuid(), "term": "vt100", "active": "1", "argv": []})

    def test_product_failure_closes_without_respawn_or_shell(self):
        code, _ = self.run_entry(extra={"ENTRY_EXIT": "42"})
        self.assertEqual(code, 42)
        self.assertTrue(self.record.exists())

    def test_remote_shell_arguments_are_never_executed(self):
        code, _ = self.run_entry(args=("-c", f"touch {self.marker}"))
        self.assertEqual(code, 1)
        self.assertFalse(self.marker.exists())
        self.assertFalse(self.record.exists())

    def test_original_command_is_never_executed(self):
        code, _ = self.run_entry(extra={"SSH_ORIGINAL_COMMAND": f"touch {self.marker}"})
        self.assertEqual(code, 1)
        self.assertFalse(self.marker.exists())
        self.assertFalse(self.record.exists())

    def test_nonterminal_and_missing_product_close_with_visible_error(self):
        code, output = self.run_entry(terminal=False)
        self.assertEqual(code, 1)
        self.assertIn(b"terminal interactiva", output)
        self.assertFalse(self.record.exists())
        self.tui.unlink()
        code, output = self.run_entry()
        self.assertEqual(code, 1)
        self.assertIn(b"no se pudo iniciar", output)

    def test_console_bypass_environment_cannot_select_shell(self):
        code, _ = self.run_entry(extra={"L400_NO_TUI": "1", "L400_SKIP_BOOTSTRAP": "1", "L400_RUN_DIR": str(self.root), "TERM": "dumb"})
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(self.record.read_text())["term"], "vt100")

    def test_client_marker_alone_still_uses_product_entry(self):
        code, _ = self.run_entry(extra={"SSH_CONNECTION": "", "SSH_CLIENT": "192.0.2.1 12345 22"})
        self.assertEqual(code, 0)
        self.assertTrue(self.record.exists())

    def test_recursive_product_entry_is_rejected(self):
        code, _ = self.run_entry(extra={"L400_TUI_ACTIVE": "1"})
        self.assertEqual(code, 1)
        self.assertFalse(self.record.exists())


if __name__ == "__main__":
    unittest.main()
