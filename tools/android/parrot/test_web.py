"""Exercise the desktop launcher without starting an X server."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class BrowserLauncher(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)
        self.request = self.directory / "web.request"
        desktop = Path(__file__).with_name("desktop.sh").read_text()
        self.script = desktop.split("<<'WEB'\n", 1)[1].split("\nWEB\n", 1)[0]

    def invoke(self, *args):
        result = subprocess.run(
            [sys.executable, "-c", self.script, *args],
            env={**os.environ, "XDG_RUNTIME_DIR": str(self.directory)},
            capture_output=True,
            timeout=5,
            check=False,
        )
        return result.returncode

    def test_home_and_atomic_replacement(self):
        self.assertEqual(self.invoke(), 0)
        self.assertEqual(self.request.read_text(), "https://www.google.com/")
        with self.request.open() as previous:
            url = "http://example.org/?a=b&c=d"
            self.assertEqual(self.invoke(url), 0)
            self.assertEqual(previous.read(), "https://www.google.com/")
        self.assertEqual(self.request.read_text(), "https://example.org/?a=b&c=d")
        self.assertEqual(list(self.directory.iterdir()), [self.request])

    def test_reject_unsafe_input(self):
        for url in (
            "file:///etc/passwd", "javascript:alert(1)", "intent://a", "data:,1",
            "https://", "https://user@example.org", "https://example.org:80",
            "https://example.org/\n", "https://example.org/" + "x" * 4096,
        ):
            with self.subTest(url=url[:50]):
                self.assertNotEqual(self.invoke(url), 0)
                self.assertFalse(self.request.exists())

    def test_request_does_not_follow_symlink(self):
        target = self.directory / "other"
        target.write_text("preserve")
        self.request.symlink_to(target)
        self.assertEqual(self.invoke(), 0)
        self.assertEqual(target.read_text(), "preserve")
        self.assertFalse(self.request.is_symlink())
