"""Pack the verified Windows payload once, without extracting host ELF files."""
import hashlib
import json
from pathlib import Path
import sys
import zipfile


def main() -> None:
    wine, fixture, provider, target = map(Path, sys.argv[1:])
    keys = json.loads((Path(__file__).parents[2] / "fixture.lock.json").read_text())
    if hashlib.sha256(fixture.read_bytes()).hexdigest() != keys["sha256"]:
        raise SystemExit("Unexpected guest")
    if hashlib.sha256(provider.read_bytes()).hexdigest() != "138a77938597b43e1c305de598a2b3ccbfe735c5c492bdd02b6a83d1c1b94e86":
        raise SystemExit("Unexpected ARM64EC provider")
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp = target.with_suffix(".tmp")
    with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as z:
        for base in ("lib/wine/aarch64-windows", "lib/wine/x86_64-windows", "share/wine"):
            for file in sorted((wine / base).rglob("*")):
                if not file.is_file():
                    continue
                name = file.relative_to(wine).as_posix()
                if name == "share/wine/wine.inf":
                    lines = file.read_bytes().splitlines(keepends=True)
                    z.writestr(name, b"".join(s for s in lines if not s.startswith(b"winebth.inf,")))
                else:
                    z.write(file, name)
        z.write(fixture, "oh-my-posh.exe")
        z.write(provider, "xtajit64.dll")
        z.write(Path(__file__).parents[2] / "COPYING", "licenses/oh-my-posh.txt")
        z.write(Path("third_party/wine/LICENSE"), "licenses/wine.txt")
    tmp.replace(target)
    print(target, target.stat().st_size)


if __name__ == "__main__":
    main()
