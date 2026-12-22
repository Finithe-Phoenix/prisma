"""Fetch the pinned Parrot Core and Android runtime inputs into a private directory."""
import hashlib
import json
import os
import subprocess
import sys
import urllib.request
from pathlib import Path
from tempfile import NamedTemporaryFile

from pack import MANIFEST, verified

PACKAGES = {
    "pool/main/v/virglrenderer-bin/virglrenderer-bin_1.3.0-3_aarch64.deb":
        "d181b1f318fa23fa7826b476a6a11ca7892f345643f4de1df9b66f1f55face5b",
    "pool/main/p/proot/proot_5.1.107.105_aarch64.deb":
        "da329490a50b9708d3be17357013cb3cd1c20b84c1849b51d437cb19ea2b1439",
    "pool/main/liba/libandroid-shmem/libandroid-shmem_0.7_aarch64.deb":
        "0da3a24d558b93c92bcf8d611e0826a99ff96e396b148e6cdf33b47c47c57ff6",
    "pool/main/libt/libtalloc/libtalloc_2.6.0_aarch64.deb":
        "9e1a28ccd53d96cf3f45ee51275f006f642cada4ee551dc38a1a96d4978d753d",
}


def download(out: Path, url: str, expected: str, docker: bool = False) -> Path:
    if (out / expected).is_file():
        return verified(out, expected)
    req = urllib.request.Request(url)
    if docker:
        # Fetch per blob. The registry token can expire during slow downloads.
        endpoint = "https://auth.docker.io/token?service=registry.docker.io&scope=repository:parrotsec/core:pull"
        with urllib.request.urlopen(endpoint, timeout=30) as result:
            token = json.load(result)["token"]
        req.add_unredirected_header("Authorization", "Bearer " + token)
        if "/manifests/" in url:
            req.add_header("Accept", "application/vnd.oci.image.manifest.v1+json")
    with NamedTemporaryFile(dir=out) as tmp:
        sha = hashlib.sha256()
        with urllib.request.urlopen(req, timeout=90) as body:
            while block := body.read(1048576):
                tmp.write(block)
                sha.update(block)
        if sha.hexdigest() != expected:
            raise ValueError("Unexpected package hash")
        tmp.flush()
        os.link(tmp.name, out / expected)
    return out / expected


def provision(out: Path) -> None:
    os.umask(0o077)
    out.mkdir(parents=True, exist_ok=True)
    base = "https://registry-1.docker.io/v2/parrotsec/core/"
    manifest = download(out, base + "manifests/sha256:" + MANIFEST, MANIFEST, True)
    for layer in json.loads(manifest.read_bytes())["layers"]:
        digest = layer["digest"]
        download(out, base + "blobs/" + digest, digest.removeprefix("sha256:"), True)
    for package, sha in PACKAGES.items():
        deb = download(out, "https://packages.termux.dev/apt/termux-main/" + package, sha)
        subprocess.run(["dpkg-deb", "-x", deb, out / "term"], check=True)


if __name__ == "__main__":
    provision(Path(sys.argv[1]))
