"""The desktop may only select virpipe after a successful X11 probe."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class GraphicsSelection(unittest.TestCase):
    def probe(self, mode, renderer, status):
        script = Path(__file__).with_name("desktop.sh").read_text()
        start = script.index('gpu="$XDG_RUNTIME_DIR/gpu.txt"')
        end = script.index("dbus-run-session", start)
        with tempfile.TemporaryDirectory() as tmp:
            stub = Path(tmp) / "eglinfo"
            stub.write_text(
                '#!/bin/sh\n[ "$*" = "-B -p x11" ] || exit 2\n'
                'echo "OpenGL ES profile renderer: $GPU"\nexit "$RC"\n'
            )
            stub.chmod(0o700)
            env = dict(
                PATH=tmp + ":" + os.environ["PATH"],
                XDG_RUNTIME_DIR=tmp,
                GPU=renderer,
                RC=str(status),
            )
            result = subprocess.run(
                [
                    "bash", "-ec", script[start:end] + 'echo "${GALLIUM_DRIVER:-cpu}"',
                    "desktop", "", "1280", "800", "1280", "800", "plasma", mode,
                ],
                env=env, timeout=5, capture_output=True, text=True, check=True,
            )
            return result.stdout.strip(), (Path(tmp) / "virgl.ready").exists()

    def test_positive_only(self):
        self.assertEqual(self.probe("virgl", "virgl (Adreno)", 0), ("virpipe", True))

    def test_software_and_failed_probes(self):
        for args in (("software", "virgl", 0), ("virgl", "llvmpipe", 0), ("virgl", "virgl", 1)):
            with self.subTest(args=args):
                self.assertEqual(self.probe(*args), ("cpu", False))
