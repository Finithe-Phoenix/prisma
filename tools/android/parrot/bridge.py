"""Local input bridge for the private Parrot X display."""

import ctypes as c
import os
import re
import select
import subprocess
import sys

APPS = {
    "term": ["xfce4-terminal", "--disable-server"],
    "files": ["thunar", "/root"],
    "shared": ["thunar", "/root/Compartido"],
    "editor": ["mousepad"],
    "code": ["geany"],
    "web": ["prisma-web"],
    "netsurf": ["netsurf-gtk"],
    "calc": ["libreoffice", "--calc"],
    "writer": ["libreoffice", "--writer"],
    "apps": ["xfce4-appfinder"],
}


if os.getenv("PRISMA_DESKTOP") == "plasma":
    APPS.update({
        "term": ["konsole", "--separate"],
        "files": ["dolphin", "/root"],
        "shared": ["dolphin", "/root/Compartido"],
    })


class Pointer:
    def __init__(self):
        ptr, string, window = c.c_void_p, c.c_char_p, c.c_ulong
        self.x = c.CDLL("libX11.so.6")
        self.lib = c.CDLL("libxdo.so.3")
        self.x.XOpenDisplay.argtypes = [string]
        self.x.XOpenDisplay.restype = ptr
        self.x.XFlush.argtypes = [ptr]
        self.x.XCloseDisplay.argtypes = [ptr]
        self.lib.xdo_new_with_opened_display.argtypes = [ptr, string, c.c_int]
        self.lib.xdo_new_with_opened_display.restype = ptr
        self.lib.xdo_free.argtypes = [ptr]
        self.lib.xdo_free.restype = None
        self.lib.xdo_move_mouse.argtypes = [ptr, c.c_int, c.c_int, c.c_int]
        for fn in (self.lib.xdo_mouse_down, self.lib.xdo_mouse_up):
            fn.argtypes = [ptr, window, c.c_int]
        for fn in (self.lib.xdo_enter_text_window, self.lib.xdo_send_keysequence_window):
            fn.argtypes = [ptr, window, string, c.c_uint]
        self.display = self.x.XOpenDisplay(None)
        if not self.display:
            raise RuntimeError("DISPLAY")
        self.handle = self.lib.xdo_new_with_opened_display(self.display, None, 0)
        if not self.handle:
            self.x.XCloseDisplay(self.display)
            raise RuntimeError("libxdo")

    def close(self):
        self.lib.xdo_free(self.handle)
        self.x.XCloseDisplay(self.display)

    def click(self, button):
        self.lib.xdo_mouse_down(self.handle, 0, button)
        self.lib.xdo_mouse_up(self.handle, 0, button)

    def event(self, line):
        action, _, data = line.rstrip("\n").partition(" ")
        if action in ("tap", "menu", "move", "down", "up"):
            if not re.fullmatch(r"[0-9]{1,4} [0-9]{1,4}", data):
                return
            x, y = map(int, data.split())
            self.lib.xdo_move_mouse(self.handle, x, y, 0)
            if action in ("tap", "menu"):
                self.click(3 if action == "menu" else 1)
            elif action == "down":
                self.lib.xdo_mouse_down(self.handle, 0, 1)
            elif action == "up":
                self.lib.xdo_mouse_up(self.handle, 0, 1)
        elif action == "wheel" and data in ("4", "5"):
            self.click(int(data))
        elif action == "key" and re.fullmatch(r"[A-Za-z0-9_+]{1,64}", data):
            self.lib.xdo_send_keysequence_window(self.handle, 0, data.encode(), 0)
        elif action == "text" and 0 < len(data) <= 2048:
            self.lib.xdo_enter_text_window(self.handle, 0, data.encode(), 0)
        self.x.XFlush(self.display)


WINDOW_CLASS = {
    "term": APPS["term"][0],
    "editor": "mousepad",
    "code": "geany",
    "web": "firefox-esr",
    "netsurf": "netsurf-gtk",
    "writer": "libreoffice-writer",
    "calc": "libreoffice-calc",
    "apps": "xfce4-appfinder",
}


def activate(app):
    # A shortcut brings back the document already in use. The directory
    # actions open their exact path, independent of the active Thunar tab.
    if app not in WINDOW_CLASS:
        return False
    try:
        result = subprocess.run(
            [
                "xdotool", "search", "--onlyvisible", "--class",
                f"^{WINDOW_CLASS[app]}$", "windowactivate", "%1",
            ],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=1,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired):
        return False
    return result.returncode == 0


def launch(app, children):
    if app not in APPS or activate(app):
        return
    children[:] = [p for p in children if p.poll() is None]
    try:
        children.append(subprocess.Popen(APPS[app], stdin=subprocess.DEVNULL))
    except OSError:
        print("app unavailable", file=sys.stderr)


def events(stream, children):
    # Reap completed apps during idle periods, even when no more input arrives.
    pending = bytearray()
    while True:
        children[:] = [p for p in children if p.poll() is None]
        readable, _, _ = select.select([stream], [], [], 1 if children else None)
        if not readable:
            continue
        block = os.read(stream.fileno(), 8192)
        if not block:
            return
        pending.extend(block)
        while b"\n" in pending:
            end = pending.index(10) + 1
            yield pending[:end].decode("utf-8", errors="replace")
            del pending[:end]
        if len(pending) > 8192:
            return


def fit_window(bounds=None):
    try:
        window = subprocess.check_output(
            ["xdotool", "getactivewindow"], text=True, timeout=1,
            stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL,
        ).strip()
        if not window.isdecimal():
            return
        action = "toggle"
        if bounds is not None:
            width, height = bounds
            # Only grow a work window that would extend past the new work area.
            entries = subprocess.check_output(
                ["wmctrl", "-lGx"], text=True, errors="replace", timeout=1,
                stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL,
            )
            for row in entries.splitlines():
                fields = row.split(None, 7)
                if len(fields) < 7 or int(fields[0], 16) != int(window):
                    continue
                if fields[1] == "-1":
                    return
                x, y, w, h = map(int, fields[2:6])
                if x + w <= width and y + h <= height:
                    return
                action = "add"
                break
            else:
                return
        subprocess.run(
            ["wmctrl", "-i", "-r", window, "-b", action + ",maximized_vert,maximized_horz"],
            timeout=1, stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False,
        )
    except (OSError, ValueError, subprocess.SubprocessError):
        return


def resize(data, fit=False):
    edge = int(os.getenv("PRISMA_EDGE", "0"))
    if not re.fullmatch(r"[0-9]{1,4} [0-9]{1,4}", data):
        return False
    width, height = map(int, data.split())
    if not (1 <= width <= edge <= 4096 and 1 <= height <= edge):
        return False

    def randr(*args):
        return subprocess.run(
            ["xrandr", *map(str, args)], check=True, stdout=subprocess.PIPE,
            stdin=subprocess.DEVNULL, text=True, timeout=3,
        ).stdout

    mode = f"prisma-{width}x{height}"
    try:
        query = randr("--query")
        if f"current {width} x {height}," in query:
            return True
        active = re.findall(r"^ +(prisma-[0-9]+x[0-9]+) +.*[*]", query, re.M)
        if not re.search(rf"^ +{mode} +", query, re.M):
            clock = round((width + 96) * (height + 9) * 60 / 1_000_000, 3)
            randr("--newmode", mode, max(clock, 1),
                  width, width + 32, width + 64, width + 96,
                  height, height + 3, height + 6, height + 9)
            randr("--addmode", "screen", mode)
        randr("--output", "screen", "--mode", mode)
        if fit:
            fit_window((width, height))
        for previous in active:
            if previous != mode:
                randr("--delmode", "screen", previous)
                randr("--rmmode", previous)
        return True
    except (OSError, subprocess.SubprocessError):
        return False


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "--resize":
        sys.exit(0 if resize(" ".join(sys.argv[2:])) else 1)
    pointer = Pointer()
    children = []
    try:
        if len(sys.argv) > 1:
            launch(sys.argv[1], children)
        for line in events(sys.stdin, children):
            if line == "close\n":
                break
            app = line.rstrip("\n")
            if app.startswith("size "):
                resize(app[5:], fit=True)
            elif app == "fit":
                fit_window()
            elif app in APPS:
                launch(app, children)
            else:
                pointer.event(line)
    finally:
        pointer.close()
        for child in children:
            if child.poll() is None:
                child.terminate()
        for child in children:
            try:
                child.wait(timeout=1)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


if __name__ == "__main__":
    main()
