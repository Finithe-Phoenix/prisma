"""Adapt two pinned Ubuntu GNU libc files for an Android app process."""
import hashlib
import sys
from pathlib import Path

# Ubuntu libc6-arm64-cross 2.39-0ubuntu8cross1. File offsets are only valid
# for these exact inputs. Android apps have no robust-list registration.
# Disable optional rseq registration and use libc's legacy clone path.
FILES = {
    "libpw_ld.so": (
        "142f02374792bf5f62293efc3500d472dbbe280dc658cc60480eff73ad46f33c",
        [(0x10670, 99, 0x1068C), (0x106BC, 293, 0x106C0)],
    ),
    "libpw_libc_so_6.so": (
        "101106b8ae66601234e0b61f6ba21bcf0fed952ed8ceaa22fb2ada993c25ec3c",
        [(0x854B8, 99, 0x854C4), (0xBD148, 99, 0xBD150),
         (0x85744, 293, 0x85750), (0xEB660, 435, 0xEB664)],
    ),
}


def adapt(directory: Path) -> None:
    output = {}
    for name, (digest, sites) in FILES.items():
        path = directory / name
        data = bytearray(path.read_bytes())
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"Unexpected glibc input: {name}")
        for load, number, site in sites:
            expected = (0xD2800008 | number << 5).to_bytes(4, "little")
            if data[load:load+4] != expected or data[site:site+4] != b"\x01\x00\x00\xd4":
                raise ValueError(f"Unexpected instruction: {name} {site:x}")
            # Report -ENOSYS locally. Never issue the unavailable operation.
            data[site:site+4] = (0x928004A0).to_bytes(4, "little")
        output[path] = data
    for path, data in output.items():
        path.write_bytes(data)


if __name__ == "__main__":
    adapt(Path(sys.argv[1]))
