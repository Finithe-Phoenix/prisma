"""Restore a Prisma ADB archive into a NEW offline directory and verify each file."""
import hashlib
import os
import sys
import tarfile
from pathlib import Path, PurePosixPath
from tempfile import TemporaryDirectory


def digest(file: Path) -> bytes:
    h = hashlib.sha256()
    with file.open("rb") as stream:
        while chunk := stream.read(262144):
            h.update(chunk)
    return h.digest()


def restore(archive: Path, destination: Path) -> int:
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    links = {
        "dosdevices/c:": "../drive_c",
        "dosdevices/z:": "/data/user/0/dev.prismaemu.app.wine/no_backup/wine",
    }
    count = 0
    with TemporaryDirectory(dir=destination.parent) as scratch:
        root = Path(scratch) / "windows"
        root.mkdir(mode=0o700)
        with tarfile.open(archive, "r:") as src:
            for member in src:
                rel = PurePosixPath(member.name).relative_to("no_backup/windows")
                if ".." in rel.parts or rel.is_absolute():
                    raise ValueError("Unexpected path")
                out = root / rel
                if member.isdir():
                    out.mkdir(exist_ok=True, parents=True)
                elif member.issym() and links.get(str(rel)) == member.linkname:
                    continue
                elif member.isfile():
                    out.parent.mkdir(exist_ok=True, parents=True)
                    stream = src.extractfile(member)
                    if stream is None:
                        raise ValueError("Unreadable file")
                    h = hashlib.sha256()
                    with stream, out.open("xb") as target:
                        while chunk := stream.read(262144):
                            target.write(chunk)
                            h.update(chunk)
                    if out.stat().st_size != member.size or digest(out) != h.digest():
                        raise ValueError("Restore verification failed")
                    os.chmod(out, member.mode & 0o700)
                    count += 1
                else:
                    raise ValueError(f"Unsupported tar member type {member.type!r}")
            src.fileobj.seek(src.offset)
            if src.fileobj.read(1024) != bytes(1024):
                raise ValueError("Missing end of archive")
        for name in ("system.reg", "user.reg", ".initialized", "drive_c/windows/system32/cmd.exe"):
            if not (root / name).is_file():
                raise ValueError("Incomplete Wine profile")
        # Never materialize guest links on the host. WineRunner re-creates both.
        root.rename(destination)
    return count


if __name__ == "__main__":
    print("Verified files:", restore(Path(sys.argv[1]), Path(sys.argv[2])))
