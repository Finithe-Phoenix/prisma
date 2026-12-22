"""Test the Linux-only path, including existing profile data and shortcut IDs."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import browser


HERE = Path(__file__).resolve().parent


class BrowserLauncher(unittest.TestCase):
    def test_guest_only(self):
        for args in ([], ["http://example.org"], ["https://example.org/?k=1&v=2"]):
            with self.subTest(args=args), patch("browser.subprocess.run") as run:
                run.return_value.returncode = 0
                self.assertEqual(browser.main(args), 0)
                run.assert_called_once_with(
                    ["/usr/bin/firefox-esr", *(args or ["about:blank"])],
                    stdin=subprocess.DEVNULL, check=False,
                )

    def test_failure_in_guest(self):
        for error in (FileNotFoundError(), PermissionError(), -11, 1):
            with self.subTest(error=error), patch("browser.subprocess.run") as run:
                if isinstance(error, int):
                    run.return_value.returncode = error
                else:
                    run.side_effect = [error, None]
                self.assertEqual(browser.main([]), 1)
                self.assertEqual(run.call_count, 2)
                self.assertEqual(run.call_args.args[0][0], "/usr/bin/xmessage")

    def test_reject_unsafe_input(self):
        for url in (
            "file:///etc/passwd", "javascript:alert(1)", "intent://a", "data:,1",
            "https://", "https://user@example.org", "https://example.org:80",
            "https://example.org/\n", "https://example.org/" + "x" * 4096,
            "--profile", "https://[", "http://host:bad",
        ):
            self.assertFalse(browser.valid(url))
        with patch("browser.failure", return_value=1):
            self.assertEqual(browser.main(["https://a", "--profile"]), 1)

    def test_upgrade_preserves_associations(self):
        desktop = (HERE / "desktop.sh").read_text()
        script = desktop[
            desktop.index("# Keep existing desktop IDs"):desktop.index("# Debian's")
        ].replace("##BROWSER##", (HERE / "browser.py").read_text())
        for profile in ("plasma", "xfce"):
            with tempfile.TemporaryDirectory() as tmp:
                path = Path(tmp)
                env = dict(os.environ, XDG_RUNTIME_DIR=tmp, XDG_CONFIG_HOME=tmp,
                           PRISMA_DESKTOP=profile)
                old = path / "bin/prisma-web"
                old.parent.mkdir()
                old.write_text("web.request")
                for i in range(3):
                    subprocess.run(["bash", "-eu", "-c", script], env=env, check=True)
                    self.assertEqual(old.read_text().strip(), (HERE / "browser.py").read_text().strip())
                    self.assertTrue(os.access(old, os.X_OK))
                    helper = path / "xfce4/helpers.rc"
                    mime = path / "mimeapps.list"
                    if i < 2:
                        self.assertEqual(helper.read_text(), "WebBrowser=prisma-web\n")
                        self.assertIn("https=prisma-web.desktop", mime.read_text())
                    else:
                        self.assertEqual(helper.read_text(), "WebBrowser=custom\n")
                        self.assertEqual(mime.read_text(), "custom")
                    if i == 1:
                        helper.write_text("WebBrowser=custom\n")
                        mime.write_text("custom")
                self.assertFalse((path / "web.request").exists())

    def test_no_android_navigation_or_machine(self):
        for p in [*HERE.glob("*.java"), HERE / "AndroidManifest.xml",
                  HERE / "desktop.sh", HERE / "bridge.py", HERE / "build.sh"]:
            with self.subTest(file=p.name):
                self.assertNotRegex(
                    p.read_text(),
                    r"WebActivity|WebLink|WebView|web\.request|org\.mozilla\.firefox"
                    r"|qemu-system|boot-iso|android\.intent\.action\.BROWSE",
                )
        launch = (HERE / "Launch.java").read_text()
        self.assertIn('WEB("web","Firefox ESR"', launch)
        self.assertIn("new Intent(host,DesktopActivity.class)", launch)
        self.assertIn('action("Firefox ESR",()->{send("web");', (HERE / "DesktopActivity.java").read_text())
