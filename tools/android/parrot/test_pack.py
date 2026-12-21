import hashlib
import io
import json
import tarfile
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import pack


class Layers(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.layers = []

    def blob(self, data: bytes) -> str:
        name = hashlib.sha256(data).hexdigest()
        (self.base / name).write_bytes(data)
        return name

    def layer(self, records):
        stream = io.BytesIO()
        with tarfile.open(fileobj=stream, mode="w:gz") as output:
            for name, content in records:
                entry = tarfile.TarInfo(name)
                if content is None:
                    entry.type = tarfile.SYMTYPE
                    entry.linkname = "/tmp"
                    output.addfile(entry)
                else:
                    entry.size = len(content)
                    output.addfile(entry, io.BytesIO(content))
        self.layers.append({"digest": "sha256:" + self.blob(stream.getvalue())})

    def build(self):
        ref = self.blob(json.dumps({"layers": self.layers}).encode())
        with patch.object(pack, "MANIFEST", ref):
            pack.pack(self.base, self.base / "result.tgz")
        return self.base / "result.tgz"

    def test_layer_replacement_and_omitted_devices(self):
        self.layer([("hello", b"old"), ("move", b"test"), ("dev/null", b"dummy")])
        self.layer([("hello", b"updated"), (".wh.move", b"")])
        with tarfile.open(self.build()) as src:
            self.assertEqual(src.getnames(), ["hello"])
            self.assertEqual(src.extractfile("hello").read(), b"updated")

    def test_rejects_changed_input(self):
        self.layer([("hello", b"data")])
        (self.base / self.layers[0]["digest"][7:]).write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "hash"):
            self.build()

    def test_rejects_path_escape(self):
        self.layer([("../outside", b"bad")])
        with self.assertRaisesRegex(ValueError, "path"):
            self.build()

    def test_rejects_link_ancestor(self):
        self.layer([("tmp", None), ("tmp/unsafe", b"bad")])
        with self.assertRaisesRegex(ValueError, "ancestor"):
            self.build()


if __name__ == "__main__":
    unittest.main()
