"""Stop a local Wine export if BuildKit reports uncached execution."""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any


def check_progress(event: dict[str, Any], cached: set[str]) -> None:
    for vertex in event.get("vertexes", []):
        name = vertex["name"]
        if not re.match(r"^\[(source|build|artifact)\s+\d+/\d+\]", name):
            continue
        if vertex.get("cached"):
            if " RUN " in name:
                cached.add(name)
        elif vertex.get("started") and " RUN " in name:
            raise ValueError(f"Uncached BuildKit operation: {name[:75]}")


def main() -> None:
    cached: set[str] = set()
    with subprocess.Popen(sys.argv[1:], stderr=subprocess.PIPE) as process:
        try:
            if process.stderr is None:
                raise ValueError("BuildKit progress unavailable")
            for line in process.stderr:
                if not line.lstrip().startswith(b"{"):
                    sys.stderr.buffer.write(line)
                    continue
                event = json.loads(line)
                for vertex in event.get("vertexes", []):
                    if vertex.get("completed"):
                        state = "cached" if vertex.get("cached") else "done"
                        print(state, vertex["name"][:90], file=sys.stderr)
                check_progress(event, cached)
            recipe = Path("docker/Dockerfile.wine-arm64").read_text()
            required = len(re.findall(r"^RUN ", recipe, re.M))
            if process.wait() != 0 or len(cached) != required:
                raise ValueError(f"Cannot verify cache reuse ({len(cached)} cached RUNs)")
        except BaseException:
            if process.poll() is None:
                process.kill()
            raise


if __name__ == "__main__":
    main()
