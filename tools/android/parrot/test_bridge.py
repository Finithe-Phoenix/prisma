import sys
import unittest
from io import StringIO
from unittest.mock import Mock, call, patch

import bridge


class BridgeTests(unittest.TestCase):
    def setUp(self):
        self.p = bridge.Pointer.__new__(bridge.Pointer)
        self.p.lib = Mock()
        self.p.x = Mock()
        self.p.handle = 41
        self.p.display = 11

    def test_drag_is_continuous(self):
        for event in ("down 0 0", "move 5 8", "up 60 80"):
            self.p.event(event)
        self.assertEqual(
            self.p.lib.mock_calls,
            [
                call.xdo_move_mouse(41, 0, 0, 0),
                call.xdo_mouse_down(41, 0, 1),
                call.xdo_move_mouse(41, 5, 8, 0),
                call.xdo_move_mouse(41, 60, 80, 0),
                call.xdo_mouse_up(41, 0, 1),
            ],
        )

    def test_literal_text_and_shortcut(self):
        self.p.event("text  mañana $() &  \n")
        self.p.lib.xdo_enter_text_window.assert_called_once_with(
            41, 0, " mañana $() &  ".encode(), 0
        )
        self.p.event("key ctrl+shift+c")
        self.p.lib.xdo_send_keysequence_window.assert_called_once_with(
            41, 0, b"ctrl+shift+c", 0
        )

    def test_invalid_events(self):
        for event in ["tap -1 2", "wheel 0", "key ;", "move 12345 0", "text " + "x" * 2049]:
            self.p.event(event)
        self.assertFalse(self.p.lib.mock_calls)

    def test_close_reaps_apps_and_display(self):
        with (
            patch.object(sys, "argv", ["bridge", "invalid"]),
            patch.object(sys, "stdin", StringIO("term --help\nfiles\nclose\nterm\n")),
            patch.object(bridge, "Pointer", return_value=self.p),
            patch.object(bridge.subprocess, "Popen") as launch,
        ):
            launch.return_value.poll.return_value = None
            bridge.main()
            launch.assert_called_once_with(
                ["thunar", "/root"], stdin=bridge.subprocess.DEVNULL
            )
            launch.return_value.terminate.assert_called_once()
            launch.return_value.wait.assert_called_once()
            self.p.lib.xdo_free.assert_called_once_with(41)
            self.p.x.XCloseDisplay.assert_called_once_with(11)
