"""Audit the Wine baseline and the separately built Prisma ARM64EC provider."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WINE = ROOT / "third_party/wine"
PATCH = ROOT / "third_party/wine-prisma/patches/0001-prisma-no-preload-reserve.patch"
DOCKERFILE = ROOT / "docker/Dockerfile.wine-arm64"
MANIFEST = "prisma-wine-build.json"
DLL = Path("lib/wine/aarch64-windows")


def digest(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def run(*args: str) -> str:
    return subprocess.check_output(args, cwd=ROOT, text=True, timeout=60)


def llvm(tool: str, path: Path, *args: str) -> str:
    binary = shutil.which(f"llvm-{tool}-17") or shutil.which(f"llvm-{tool}")
    if not binary:
        raise ValueError(f"Missing llvm-{tool}")
    return run(binary, *args, str(path.resolve()))


def validate_exports(report: str) -> str:
    spec = (WINE / "dlls/xtajit64/xtajit64.spec").read_text()
    expected = re.findall(r"^@ (?:stdcall|extern) (\w+)", spec, re.M)
    names = re.findall(r"^  Name: (.*)$", report, re.M)
    if (
        len(set(expected)) != 20
        or sorted(names) != sorted(expected)
        or report.count("Export {") != 20
        or re.search(r"^  RVA: 0x0+$", report, re.M)
    ):
        raise ValueError("Unexpected xtajit64 export table")
    for kind, machine in [("ARM64EC", "A641"), ("ARM64X", "A64E")]:
        if f"Machine: IMAGE_FILE_MACHINE_{kind} (0x{machine})" in report:
            return f"0x{machine} {kind}"
    raise ValueError("Expected ARM64EC or ARM64X provider")


def provider_machine(path: Path) -> str:
    return validate_exports(llvm("readobj", path, "--file-headers", "--coff-exports"))


def validate_thunk(text: str) -> None:
    blocks = text.split("<RtlUserThreadStart>:")[1:]
    if "<$iexit_thunk$cdecl$v$i8i8i8>" in text or not any(
        re.search(
            r"<\$iexit_thunk\$cdecl\$i8\$i8>.*?\bblr\s+x16\b.*?"
            r"\bblr\s+x11\b.*?\bbl\s+[^\n]*<RtlExitUserThread>",
            block,
            re.S,
        )
        for block in blocks
    ):
        raise ValueError("Missing hybrid dispatch or stale thread thunk")


def inspect_baseline(root: Path) -> dict[str, object]:
    wine = root / "opt/prisma-wine"
    loader = wine / "bin/wine"
    xta = wine / DLL / "xtajit64.dll"
    revision = run("git", "rev-parse", "HEAD:third_party/wine").strip()
    if run("git", "-C", str(WINE), "rev-parse", "HEAD").strip() != revision:
        raise ValueError("Wine submodule differs from the pinned gitlink")
    run("git", "diff", "--exit-code", "--quiet", "HEAD", "--", str(PATCH), str(DOCKERFILE), str(WINE))
    run("git", "-C", str(WINE), "apply", "--check", str(PATCH))
    for elf in (loader, wine / "bin/wineserver", wine / "lib/wine/aarch64-unix/ntdll.so"):
        if not re.search(r"Machine:\s+AArch64", llvm("readelf", elf, "--file-header")):
            raise ValueError(f"Expected AArch64 ELF at {elf}")
    exports = llvm("readobj", wine / DLL / "kernel32.dll", "--coff-exports")
    if not re.search(r"^  Name: __wine_arm64ec_BaseThreadInitThunk$", exports, re.M):
        raise ValueError("Missing kernel32 ARM64EC thread export")
    validate_thunk(
        llvm("objdump", wine / DLL / "ntdll.dll", "--disassemble-symbols=RtlUserThreadStart")
    )
    return {
        "schema": "prisma-wine-arm64/v3",
        "wine_version": (WINE / "VERSION").read_text().strip().removeprefix("Wine version "),
        "wine_commit": revision,
        "dockerfile_sha256": digest(DOCKERFILE),
        "no_preload_reserve_patch_sha256": digest(PATCH),
        "platform": "linux/arm64",
        "wine_sha256": digest(loader),
        "xtajit64_sha256": digest(xta),
        "xtajit64_machine": provider_machine(xta),
        "provider_kind": "wine-baseline-unsupported-simulation",
        "ready_for_x64_execution": False,
    }


def check_manifest(data: object, expected: dict[str, object]) -> None:
    if not isinstance(data, dict):
        raise ValueError("Missing Wine v3 manifest object")
    for field, value in expected.items():
        if type(data.get(field)) is not type(value) or data[field] != value:
            raise ValueError(f"Incompatible Wine manifest field: {field}")


def verify(root: Path) -> None:
    data = json.loads((root / MANIFEST).read_text(encoding="utf-8-sig"))
    check_manifest(data, inspect_baseline(root))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    try:
        verify(args.root)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        parser.exit(1, f"Wine audit failed: {exc}\n")
    print("Wine ARM64 v3 baseline verified. Prisma provider checked separately.")


if __name__ == "__main__":
    main()
