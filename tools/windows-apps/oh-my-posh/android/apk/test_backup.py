"""Exercise the backup reader using synthetic profiles only."""
import importlib.util
import io
import tarfile
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

spec = importlib.util.spec_from_file_location("restore_wine", Path(__file__).with_name("restore-wine.py"))
assert spec and spec.loader
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class RestoreTests(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.dir = Path(work.name)
        self.archive = self.dir / "profile.tar"
        self.result = self.dir / "copy"

    def create(self, extra=None):
        with tarfile.open(self.archive, "w") as tar:
            for file in ("system.reg", "user.reg", ".initialized", "drive_c/windows/system32/cmd.exe"):
                member = tarfile.TarInfo("no_backup/windows/" + file)
                member.size = 4
                tar.addfile(member, io.BytesIO(b"test"))
            link = tarfile.TarInfo("no_backup/windows/dosdevices/c:")
            link.type = tarfile.SYMTYPE
            link.linkname = "../drive_c"
            tar.addfile(link)
            if extra is not None:
                tar.addfile(extra)

    def test_restores_into_new_tree_only(self):
        self.create()
        self.assertEqual(module.restore(self.archive, self.result), 4)
        self.assertEqual((self.result / "user.reg").read_bytes(), b"test")
        self.assertFalse((self.result / "dosdevices/c:").is_symlink())
        with self.assertRaises(FileExistsError):
            module.restore(self.archive, self.result)

    def test_refuses_traversal_and_unexpected_links(self):
        link = tarfile.TarInfo("no_backup/windows/danger")
        link.type = tarfile.SYMTYPE
        link.linkname = "../../"
        for member in (link, tarfile.TarInfo("no_backup/windows/../../outside"), tarfile.TarInfo("/absolute")):
            self.create(member)
            with self.assertRaises(ValueError):
                module.restore(self.archive, self.result)
            self.assertFalse(self.result.exists())

    def test_truncated(self):
        self.create()
        with tarfile.open(self.archive) as source:
            source.getmembers()
            size = source.offset
        self.archive.write_bytes(self.archive.read_bytes()[:size + 512])
        with self.assertRaises(ValueError):
            module.restore(self.archive, self.result)
        self.assertFalse(self.result.exists())


if __name__ == "__main__":
    unittest.main()
