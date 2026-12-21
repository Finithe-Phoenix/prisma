"""Local input bridge for the private Parrot X display."""

import ctypes as c
import re
import subprocess
import sys

APPS = {
    "term": ["xfce4-terminal", "--disable-server"],
    "files": ["thunar", "/root"],
    "shared": ["thunar", "/root/Compartido"],
    "editor": ["mousepad"],
    "code": ["geany"],
    "writer": ["libreoffice", "--writer"],
    "apps": ["xfce4-appfinder"],
}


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


def main():
    pointer = Pointer()
    children = []
    try:
        if len(sys.argv) > 1 and sys.argv[1] in APPS:
            children.append(subprocess.Popen(APPS[sys.argv[1]], stdin=subprocess.DEVNULL))
        for line in sys.stdin:
            if line == "close\n":
                break
            cmd = APPS.get(line.rstrip("\n"))
            if cmd:
                children = [p for p in children if p.poll() is None]
                try:
                    children.append(subprocess.Popen(cmd, stdin=subprocess.DEVNULL))
                except FileNotFoundError:
                    print("app unavailable", file=sys.stderr)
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
