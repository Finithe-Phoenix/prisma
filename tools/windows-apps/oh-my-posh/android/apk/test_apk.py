"""Offline regression tests for the APK builder and collected evidence."""
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

import android_libc
import verify


class TestApk(unittest.TestCase):
    def test_unknown_loader_rejected_before_writes(self) -> None:
        with TemporaryDirectory() as work:
            directory = Path(work)
            for name in android_libc.FILES:
                (directory / name).write_bytes(b"unknown")
            with self.assertRaises(ValueError):
                android_libc.adapt(directory)
            for name in android_libc.FILES:
                self.assertEqual((directory / name).read_bytes(), b"unknown")

    def test_evidence(self) -> None:
        with TemporaryDirectory() as work:
            directory = Path(work)
            lines = ["source=apk uid=10449 action=version cycles=3"]
            for i in (1, 2, 3):
                lines.append(f"{i} control=42")
                for stage in ("init", "version", "wait"):
                    lines.append(f"{i} {stage} exit=0 ms=123")
                    stdout = b""
                    stderr = b"session guest=0 server=0\n"
                    if stage == "version":
                        stdout = b"30.6.3\n"
                        stderr = b'trace:loaddll: Loaded "xtajit64.dll" at 1: native\n' + stderr
                        lines.append(f"{i} stdout=30.6.3 LF provider=native guest=0 server=0")
                    (directory / f"{i}.{stage}.stdout").write_bytes(stdout)
                    (directory / f"{i}.{stage}.stderr").write_bytes(stderr)
                lines.append(f"{i} clean")
            lines.append("PASS")
            (directory / "report.txt").write_text("\n".join(lines))
            verify.verify(directory)
            for file, before, after in (
                ("report.txt", b"uid=10449", b"uid=2000"),
                ("report.txt", b"3 clean", b""),
                ("report.txt", b"2 wait exit=0", b"2 wait exit=1"),
                ("2.version.stdout", b"\n", b"\r\n"),
                ("1.version.stderr", b"native", b"builtin"),
                ("3.version.stderr", b"trace:", b":err:\ntrace:"),
                ("1.init.stderr", b"server=0", b"server=1"),
            ):
                with self.subTest(file=file, before=before):
                    path = directory / file
                    original = path.read_bytes()
                    path.write_bytes(original.replace(before, after))
                    with self.assertRaises(ValueError):
                        verify.verify(directory)
                    path.write_bytes(original)


if __name__ == "__main__":
    unittest.main()
