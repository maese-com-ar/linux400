"""Offline parsing checks only: these do not execute QEMU or certify boot."""
import unittest
from pathlib import Path
from contextlib import redirect_stderr
from io import StringIO
from tempfile import TemporaryDirectory
from unittest.mock import patch
from test_ci_iso_boot import (LOGIN, ScreenBuffer, digest, guest_arguments, main, observes,
                              replay, stage_visible, visible_text)


class ProtocolTests(unittest.TestCase):
    def test_curses_incremental_field_edits_survive_each_byte_boundary(self):
        serial = ("F11=Keywords   F12=Cancel\r\x1b[5GLabel\x1b[2P"
                  "\r\nDescription\rTEXT \x1b[6b\r\nABCDE\r\x1b[3G\x1b[2X"
                  "\r\n12YZ\r\x1b[3G\x1b[2@34\r\x1b[4h_\x1b[4l")
        state = ScreenBuffer()
        for byte in serial:
            result = visible_text(byte, state)
        self.assertEqual(result.splitlines()[:4], ["F11=Labels   F12=Cancel", "TEXT", "AB  E", "_1234YZ"])
        visible_text("\x1b[999999b\x1b[999999P\x1b[999999@", state)
        self.assertTrue(all(len(line) == 240 for line in state.cells))

    def test_every_ptys_split_preserves_the_same_visible_screen(self):
        serial = ("\x1b[?1049h\x1b[1;5HMain\x1b7\x1b[2;2HPrueba\x1b8 Menu"
                  "\x1b]0;not visible\x1b\\\x1b[2;4H\x1b[Kueba\x1b[1;2H!")
        expected = visible_text(serial)
        self.assertIn("Main Menu", expected)
        self.assertNotIn("not visible", expected)
        for boundary in range(len(serial) + 1):
            state = ScreenBuffer()
            visible_text(serial[:boundary], state)
            self.assertEqual(visible_text(serial[boundary:], state), expected)
            self.assertEqual(state.pending, "")

    def test_long_lived_terminal_retains_only_the_current_cells(self):
        state = ScreenBuffer()
        for offset in range(18):
            visible_text(("\x1b[1;1H" + str(offset).zfill(2)) * 8192, state)
        self.assertEqual(state.text().strip(), "17")
        self.assertEqual(state.pending, "")
        with self.assertRaises(ValueError):
            visible_text("\x1b]" + "X" * 8192, state)

    def test_user_firmware_and_rom_paths_keep_offline_tcg_policy(self):
        firmware = Path('/workspace/tools/OVMF_CODE_4M.fd')
        variables = Path('/workspace/probe/OVMF_VARS.fd')
        args = guest_arguments(Path('/workspace/probe.iso'), firmware, variables, Path('/workspace/tools/roms'))
        self.assertEqual(args[args.index('-accel') + 1], 'tcg')
        self.assertEqual(args[args.index('-nic') + 1], 'none')
        self.assertNotIn('-enable-kvm', args)
        self.assertIn(f'if=pflash,format=raw,readonly=on,file={firmware}', args)
        self.assertIn(f'if=pflash,format=raw,file={variables}', args)
        self.assertIn('if=ide,media=cdrom,format=raw,readonly=on,file=/workspace/probe.iso', args)
        self.assertEqual(args[args.index('-L') + 1], '/workspace/tools/roms')

    def test_default_rom_lookup_is_preserved(self):
        args = guest_arguments(Path('probe.iso'), Path('firmware'), Path('variables'))
        self.assertNotIn('-L', args)

    def test_actual_sign_on_requires_full_form_not_login_log(self):
        self.assertFalse(stage_visible("login[12]: qsecofr login on 'ttyS0'", "sign-on"))
        self.assertFalse(stage_visible("Sign On Password", "sign-on"))
        serial = "\x1b[2J\x1b[5;8HSign On\x1b[9;2HPassword\x1b[23;1HEnter=Sign on"
        self.assertFalse(stage_visible(serial, "sign-on"))
        self.assertTrue(stage_visible(serial, "sign-on", brand="Linux/400"))
        current = serial.replace("Sign On", "Waimanu Linux Sign On")
        self.assertTrue(stage_visible(current, "sign-on"))
        self.assertFalse(stage_visible(current, "sign-on", brand="Linux/400"))
        self.assertFalse(observes("demo-menu", "Linux/400 Live PostgreSQL demo", {}))
        self.assertFalse(observes("menu", "Linux/400 Main Menu Selection or command", {}))

    def test_menu_cannot_be_acknowledged_by_echoed_credentials_or_sign_on(self):
        self.assertFalse(stage_visible("QSECOFR\tl400\rSign On", "menu"))
        self.assertFalse(stage_visible("Waimanu Linux Main Menu", "menu"))
        self.assertTrue(stage_visible("Waimanu Linux Main Menu\x1b[21;2HSelection or command", "menu"))
        self.assertEqual(visible_text("\x1b[?25lA\x1b[0mB\x1b(B").strip(), "AB")

    def test_incremental_updates_reuse_existing_cells_and_clear_stale_form(self):
        serial="\x1b[2J\x1b[1;1HWaimanu Linux Main Menu\x1b[21;2HSelection or command"
        # Ratatui may leave unchanged letters in place while repainting others.
        serial += "\x1b[1;1HWaim\x1b[1;9HLinux"
        self.assertTrue(stage_visible(serial,"menu"))
        serial += "\x1b[2J\x1b[1;1HSign On"
        self.assertFalse(stage_visible(serial,"menu"))
        self.assertFalse(stage_visible(serial,"sign-on"))

    def test_cursor_replacement_erasure_and_partial_escape_are_bounded(self):
        self.assertEqual(visible_text("ABCD\rX\x1b[3GY\x1b[K").strip(),"XBY")
        self.assertEqual(visible_text("A\x1b[1;").strip(),"A")
        self.assertFalse(stage_visible("\x1b[999999;999999HWaimanu Linux Main Menu", "menu"))

    def test_kvm_requires_explicit_opt_in_and_never_exposes_a_disk_or_network(self):
        iso, code, vars_file = map(Path, ("/work/media.iso", "/uefi/code", "/work/vars"))
        args = guest_arguments(iso, code, vars_file, accel="kvm")
        self.assertEqual(args[args.index("-accel") + 1], "kvm")
        self.assertEqual(args[args.index("-nic") + 1], "none")
        self.assertEqual(args.count("-drive"), 3)
        self.assertIn(f"if=ide,media=cdrom,format=raw,readonly=on,file={iso}", args)
        for invalid in ("auto", "tcg,thread=multi", ""):
            with self.assertRaises(ValueError):
                guest_arguments(iso, code, vars_file, accel=invalid)
        for index in range(3):
            paths = [iso, code, vars_file]
            paths[index] = Path("/work/name,readonly=off")
            with self.assertRaises(ValueError):
                guest_arguments(*paths)

    def test_pin_pair_and_wrong_iso_rejected_before_creating_evidence(self):
        with TemporaryDirectory() as root, patch("test_ci_iso_boot.shutil.which", return_value="qemu"), \
                patch("test_ci_iso_boot.subprocess.Popen") as launcher:
            base = Path(root)
            media = base / "demo.iso"
            for item in (media, base / "OVMF_CODE_4M.fd", base / "OVMF_VARS_4M.fd"):
                item.write_bytes(b"sample")
            target = base / "live"
            args = ["boot", "--iso", str(media), "--firmware-dir", root, "--work-dir", str(target)]
            sha, source = ["--iso-sha256", "0"*64], ["--source-commit", "a"*40]
            for invalid in (sha, source, sha + source, sha + ["--source-commit", "abc"]):
                with patch("sys.argv", args+invalid), redirect_stderr(StringIO()), self.assertRaises(SystemExit):
                    main()
                self.assertFalse(target.exists())
            launcher.assert_not_called()

    def test_detail_log_and_result_are_bound_to_the_selected_job_and_row(self):
        active = "Work with Active Jobs\n  7   DBDEMO   QSECOFR    ACTIVE   QBATCH"
        detail = ("WRKJOB Number 7\nTab: Detail\nNumber   : 7\nName   : DBDEMO\nUser : QSECOFR"
                  "\nState  : Completed\nWorker PID : 827")
        native = ("WRKJOB Number 7\nTab: Log\nCPF0000 Program completed: QGPL/BATCHPG"
                  "\nLIVE-DEMO-NATIVE uid=65534 pid=827 nnp=1 groups=0"
                  "\nLIVE-DEMO-POSTGRES-OK")
        result = ("DSPPFM\nFile: QGPL/BATCHDB MBR(PF_MEMBER) Count(1)\n"
                  "│RRN   ID  VALUE                  │\n│1      1   42                    │")
        facts = {}
        submitted = "CMD: SBMJOB CMD(CALL PGM(QGPL/BATCHPG)) JOB(DBDEMO)\nCPF0000 Job 7 submitted durably"
        self.assertFalse(observes("submitted", submitted.replace("Job 7", "Job 0"), facts))
        self.assertFalse(observes("submitted", submitted.replace("BATCHPG", "OTHER"), facts))
        self.assertFalse(observes("submitted", submitted + "\nCPF0000 Job 17 submitted durably", facts))
        self.assertEqual(facts, {})
        self.assertTrue(observes("submitted", submitted + "\nCPF0000 Job 7 submitted durably", facts))
        self.assertTrue(observes("active-job", active.replace("7", "000007"), facts))
        for other in ["07", "00007", "0000007", "000017", "7000007", "A000007", "-000007"]:
            self.assertFalse(observes("active-job", active.replace("7", other), facts))
        for label, screen, invalid in (
            ("active-job", active, [("7", "17"), ("ACTIVE", "HELD"), ("   DBDEMO", "\n DBDEMO")]),
            ("completed-job", detail, [("Number 7", "Number 17"), (": 7", ": 17"), ("827", "0"),
                                       ("827", "827\nWorker PID : 999"),
                                       ("Completed", "Running"), ("QSECOFR", "JOB"), ("DBDEMO", "DB")]),
            ("native-postgres-log", native, [("7", "8"), ("uid=65534", "uid=0"), ("nnp=1", "nnp=0"),
                                            ("pid=827", "pid=881"), ("QGPL/BATCHPG", "QGPL/OTHER"),
                                            ("groups=0", "groups=0\nLIVE-DEMO-NATIVE uid=65534 pid=1 nnp=1 groups=0"),
                                            ("groups=0", "groups=01"), ("-OK", "-ERR"), ("Log", "Wait")]),
            ("postgres-result", result, [("Count(1)", "Count(2)"), ("42", "142"), ("1   42", "2   42"),
                                         ("BATCHDB", "OTHER"), ("42 ", "0 \n Job 42 ")]),
        ):
            for old, new in invalid:
                with self.subTest(label=label, old=old):
                    self.assertFalse(observes(label, screen.replace(old, new), facts))
            self.assertTrue(observes(label, screen, facts))
        self.assertEqual(facts, dict(job_number=7, worker_pid=827, native_worker_uid=65534, native_worker_pid=827,
                                     native_supplementary_groups=0, native_no_new_privs=True))

    def test_live_replay_requires_ordered_byte_offsets_and_exact_screens(self):
        login = "\x1b[2J\x1b[1;1HWaimanu Linux Sign On Password Enter=Sign on ─"
        menu = login + "\x1b[2J\x1b[1;1HWaimanu Linux Main Menu Selection or command"
        with TemporaryDirectory() as root:
            work = Path(root)
            for label, screen in zip(LOGIN, (login, menu), strict=True):
                (work / (label + ".txt")).write_bytes(visible_text(screen).encode())
            log = work / "live.log"
            log.write_bytes(menu.encode())
            info = dict(postgres_demo=False, offsets=[len(login.encode()), len(menu.encode())],
                        checks=["observed actual guest " + label for label in LOGIN], log_sha256=digest(log))
            self.assertEqual(replay(work, info), {})
            with self.assertRaisesRegex(ValueError, 'sign-on'):
                replay(work, dict(info, source_commit='42d5eb1eb1038e1e7faa6001a343846d652bedb2'))
            for override in (dict(postgres_demo=True), dict(checks=info["checks"][::-1]), dict(log_sha256="f"*64),
                             dict(offsets=[0, len(menu.encode())]), dict(offsets=[len(login), len(menu.encode())]),
                             dict(offsets=[len(login.encode()), len(menu.encode())-1])):
                with self.assertRaises(ValueError):
                    replay(work, info | override)
            (work / "menu.txt").write_bytes(b"Menu")
            with self.assertRaises(ValueError):
                replay(work, info)


if __name__ == "__main__":
    unittest.main()
