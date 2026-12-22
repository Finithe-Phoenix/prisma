#!/usr/bin/python3
"""Launch only the guest browser. Keep old panel and MIME identifiers valid."""
import subprocess
import sys
from urllib.parse import urlsplit


def valid(url):
    try:
        parsed = urlsplit(url)
        return (
            url.startswith(("https://", "http://"))
            and bool(parsed.hostname)
            and parsed.username is None
            and parsed.port in (None, 443 if parsed.scheme == "https" else 80)
            and len(url.encode()) <= 4096
            and not any(ord(c) < 33 or c == chr(92) for c in url)
        )
    except ValueError:
        return False


def failure(reason):
    message = "Firefox ESR en Parrot\n" + reason
    print(message, file=sys.stderr)
    try:
        subprocess.run(
            ["/usr/bin/xmessage", "-center", "-title", "Prisma - Firefox ESR",
             "-buttons", "Cerrar:0", message],
            stdin=subprocess.DEVNULL, check=False,
        )
    except OSError:
        pass
    return 1


def main(args):
    if args and (len(args) != 1 or not valid(args[0])):
        return failure("Enlace no admitido. Usa una URL HTTP o HTTPS.")
    try:
        result = subprocess.run(
            ["/usr/bin/firefox-esr", *(args or ["about:blank"])],
            stdin=subprocess.DEVNULL, check=False,
        )
    except FileNotFoundError:
        return failure("Falta firefox-esr. Instala las aplicaciones de Parrot.")
    except OSError as exc:
        return failure(f"No se pudo abrir el navegador. Error {exc.errno}.")
    if result.returncode:
        code = result.returncode
        cause = f"signal {-code}" if code < 0 else f"exit {code}"
        return failure(f"Fallo del proceso Linux ({cause}).")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
