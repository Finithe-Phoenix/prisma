"""Check byte-exact app output independently of the Android test runner."""
import re
import sys
from pathlib import Path


def require(ok: bool, field: str) -> None:
    if not ok:
        raise ValueError(field)


def verify(folder: Path) -> None:
    lines = iter((folder / "report.txt").read_text().splitlines())
    header = re.fullmatch(r"source=apk uid=(\d+) action=version cycles=3", next(lines))
    require(header is not None and int(header[1]) >= 10000, "app identity")
    for i in (1, 2, 3):
        require(next(lines) == f"{i} control=42", "control")
        for stage in ("init", "version", "wait"):
            require(
                re.fullmatch(rf"{i} {stage} exit=0 ms=\d+", next(lines)) is not None,
                stage,
            )
            prefix = folder / f"{i}.{stage}"
            stdout = Path(f"{prefix}.stdout").read_bytes()
            stderr = Path(f"{prefix}.stderr").read_bytes()
            if stage != "wait":
                require(stderr.splitlines()[-1:] == [b"session guest=0 server=0"], stage)
            if stage == "version":
                require(stdout == b"30.6.3\n", "stdout")
                require(
                    re.search(rb'trace:loaddll:.*loaded.*xtajit64\.dll".*: native\s*$', stderr, re.I | re.M)
                    is not None,
                    "provider",
                )
                require(
                    re.search(
                        rb"prisma-(error:|trace:|progress|failure)|fatal error:|panic:|:err:|wine client error|must be installed",
                        stderr,
                        re.I,
                    ) is None,
                    "stderr",
                )
                require(
                    next(lines) == f"{i} stdout=30.6.3 LF provider=native guest=0 server=0",
                    "report",
                )
        require(next(lines) == f"{i} clean", "cleanup")
    require(list(lines) == ["PASS"], "incomplete run")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
    print("APK 3/3 OK")
