"""Prepare the pinned Parrot Core image for a fresh private Android directory."""
import copy
import hashlib
import json
import sys
import tarfile
from contextlib import ExitStack
from pathlib import Path, PurePosixPath

MANIFEST = "a14b62d81f001cd2ea37bef717b0ab1718ed64b5e58c72001cc5cbab6a46a6df"


def verified(folder: Path, digest: str) -> Path:
    file = folder / digest
    h = hashlib.sha256()
    with file.open("rb") as stream:
        while chunk := stream.read(1048576):
            h.update(chunk)
    if h.hexdigest() != digest:
        raise ValueError("Incorrect OCI hash")
    return file


def pack(folder: Path, output: Path) -> None:
    manifest = json.loads(verified(folder, MANIFEST).read_bytes())
    with ExitStack() as stack:
        files = {}
        for layer in manifest["layers"]:
            path = verified(folder, layer["digest"].removeprefix("sha256:"))
            src = stack.enter_context(tarfile.open(path, "r:gz"))
            for member in src:
                name = PurePosixPath(member.name)
                if name.is_absolute() or ".." in name.parts:
                    raise ValueError("Invalid OCI path")
                if name.name.startswith(".wh."):
                    if name.name == ".wh..wh..opq":
                        raise ValueError("Opaque layer not supported")
                    files.pop(name.with_name(name.name[4:]), None)
                    continue
                if name.parts[0] in ("proc", "dev", "sys") and len(name.parts) > 1:
                    continue
                if not (member.isfile() or member.isdir() or member.issym() or member.islnk()):
                    raise ValueError("Unexpected OCI entry")
                files[name] = (src, member)
        with tarfile.open(output, "w:gz", compresslevel=2, format=tarfile.GNU_FORMAT) as out:
            for name, (src, member) in files.items():
                if any(p in files and not files[p][1].isdir() for p in name.parents):
                    raise ValueError("Non-directory ancestor")
                if str(name).startswith("var/cache/apt/archives/") and member.isfile():
                    continue
                info = copy.copy(member)
                if info.islnk():
                    target = PurePosixPath(info.linkname)
                    if target not in files or not files[target][1].isfile():
                        raise ValueError("Invalid hard link")
                    src, member = files[target]
                    info.type = tarfile.REGTYPE
                    info.size = member.size
                    info.linkname = ""
                info.mode &= 0o777
                if member.isfile():
                    stream = src.extractfile(member)
                    if stream is None:
                        raise ValueError("Missing content")
                    with stream:
                        out.addfile(info, stream)
                else:
                    out.addfile(info)


if __name__ == "__main__":
    pack(Path(sys.argv[1]), Path(sys.argv[2]))
