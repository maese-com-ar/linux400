"""Offline parsing checks only: these do not execute QEMU or certify boot."""
import unittest
from test_ci_iso_boot import stage_visible, visible_text


class ProtocolTests(unittest.TestCase):
    def test_actual_sign_on_requires_full_form_not_login_log(self):
        self.assertFalse(stage_visible("login[12]: qsecofr login on 'ttyS0'", "sign-on"))
        self.assertFalse(stage_visible("Sign On Password", "sign-on"))
        serial = "\x1b[2J\x1b[5;8HSign On\x1b[9;2HPassword\x1b[23;1HEnter=Sign on"
        self.assertTrue(stage_visible(serial, "sign-on"))

    def test_menu_cannot_be_acknowledged_by_echoed_credentials_or_sign_on(self):
        self.assertFalse(stage_visible("QSECOFR\tl400\rSign On", "menu"))
        self.assertFalse(stage_visible("Linux/400 Main Menu", "menu"))
        self.assertTrue(stage_visible("Linux/400 Main Menu\x1b[21;2HSelection or command", "menu"))
        self.assertEqual(visible_text("\x1b[?25lA\x1b[0mB\x1b(B").strip(), "AB")

    def test_incremental_updates_reuse_existing_cells_and_clear_stale_form(self):
        serial="\x1b[2J\x1b[1;1HLinux/400 Main Menu\x1b[21;2HSelection or command"
        # Ratatui may leave unchanged letters in place while repainting others.
        serial += "\x1b[1;1HLinu\x1b[1;6H/400"
        self.assertTrue(stage_visible(serial,"menu"))
        serial += "\x1b[2J\x1b[1;1HSign On"
        self.assertFalse(stage_visible(serial,"menu"))
        self.assertFalse(stage_visible(serial,"sign-on"))

    def test_cursor_replacement_erasure_and_partial_escape_are_bounded(self):
        self.assertEqual(visible_text("ABCD\rX\x1b[3GY\x1b[K").strip(),"XBY")
        self.assertEqual(visible_text("A\x1b[1;").strip(),"A")
        self.assertFalse(stage_visible("\x1b[999999;999999HLinux/400 Main Menu", "menu"))


if __name__ == "__main__":
    unittest.main()
