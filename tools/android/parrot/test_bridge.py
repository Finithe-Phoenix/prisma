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
            patch.object(bridge, "events", return_value=StringIO("term --help\nfiles\nclose\nterm\n")),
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

    def test_shortcut_focus_preserves_open_document(self):
        with patch.object(bridge.subprocess, "run") as run, patch.object(
            bridge.subprocess, "Popen"
        ) as spawn:
            run.return_value.returncode = 0
            bridge.launch("writer", [])
            self.assertIn("^libreoffice-writer$", run.call_args.args[0])
            spawn.assert_not_called()

    def test_unknown_application_does_not_execute(self):
        with patch.object(bridge.subprocess, "run") as run, patch.object(
            bridge.subprocess, "Popen"
        ) as spawn:
            for invalid in ("web --url", "term\\nfiles", "key Return", ""):
                bridge.launch(invalid, [])
            run.assert_not_called()
            spawn.assert_not_called()

    def test_cold_activation_and_missing_executable(self):
        with patch.object(bridge.subprocess, "run") as run, patch.object(
            bridge.subprocess, "Popen"
        ) as spawn:
            run.return_value.returncode = 1
            children = []
            bridge.launch("web", children)
            spawn.assert_called_once_with(
                ["netsurf-gtk"], stdin=bridge.subprocess.DEVNULL
            )
            self.assertEqual(children, [spawn.return_value])
            spawn.side_effect = FileNotFoundError()
            with patch.object(sys, "stderr", StringIO()):
                bridge.launch("calc", children)
            self.assertEqual(children, [])


    def test_read_batch_reaps_exited_children(self):
        import os

        child = Mock()
        child.poll.return_value = 0
        children = [child]
        read, write = os.pipe()
        with os.fdopen(read, "rb") as source:
            with os.fdopen(write, "wb") as writer:
                writer.write("text español\nkey Return\nclose\n".encode())
            self.assertEqual(
                list(bridge.events(source, children)),
                ["text español\n", "key Return\n", "close\n"],
            )
        self.assertEqual(children, [])

    def test_resize_bounds(self):
        with patch.dict(bridge.os.environ, PRISMA_EDGE="2960"), patch.object(
            bridge.subprocess, "run"
        ) as run:
            for size in ("0 900", "2961 1000", "8 8;id", "-1 2", "100 40 1"):
                self.assertFalse(bridge.resize(size))
            run.assert_not_called()

    def test_rotate_without_restarting_x(self):
        with patch.dict(bridge.os.environ, PRISMA_EDGE="2960"), patch.object(
            bridge.subprocess, "run"
        ) as run:
            run.return_value.stdout = (
                "Screen 0: current 2960 x 1848, maximum 2960 x 2960\n"
                "   prisma-2960x1848 60.00*\n"
            )
            self.assertTrue(bridge.resize("2960 1848"))
            self.assertEqual(run.call_count, 1)
            self.assertTrue(bridge.resize("1848 2960"))
            args = [c.args[0] for c in run.call_args_list]
            self.assertIn(
                ["xrandr", "--output", "screen", "--mode", "prisma-1848x2960"],
                args,
            )
            self.assertEqual(args[-1], ["xrandr", "--rmmode", "prisma-2960x1848"])

    def test_keyboard_fits_clipped_active_window_only(self):
        with patch.object(bridge.subprocess, "check_output") as output, patch.object(
            bridge.subprocess, "run"
        ) as run:
            rows = "0x00200003 -1 0 0 2960 78 xfce4-panel.Xfce4-panel\n"
            rows += "0x00c00003 0 1075 264 1800 1200 geany.Geany\n"
            output.side_effect = ["12582915", rows, "12582915", rows, "2097155", rows]
            bridge.fit_window((2960, 1848))
            bridge.fit_window((2960, 1005))
            bridge.fit_window((1848, 2960))
            self.assertEqual(run.call_count, 1)
            self.assertEqual(
                run.call_args.args[0],
                ["wmctrl", "-i", "-r", "12582915", "-b", "add,maximized_vert,maximized_horz"],
            )
