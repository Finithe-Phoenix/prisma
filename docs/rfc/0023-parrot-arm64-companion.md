---
id: 0023
title: Parrot ARM64 tablet companion
status: proposed
authors: [Codex]
created: 2026-12-21
updated: 2026-12-21
supersedes: []
superseded_by: null
---

# Parrot ARM64 tablet companion

The lab build runs an ARM64 Linux userland inside a dedicated Android app.
The Android UID, network permission, home and logs stay separate from Wine.
The app does not require Android root. PRoot changes path and identity handling
inside the guest. It provides no security boundary between guest applications.
Use only trusted programs and keep this debug build local.

## Dependencies and alternatives

- Parrot Core is the requested distribution. Use the pinned Linux ARM64
  [OCI manifest](https://docs.parrotsec.org/docs/containers/parrot-on-docker/)
  and verify both layer digests. Repackage a new private directory. The
  converter targets this manifest only and rejects unfamiliar file types.
- [Termux PRoot](https://github.com/termux/proot) supplies an Android
  loader, hard link emulation needed by dpkg and System V IPC support.
  libtalloc and libandroid-shmem are its runtime dependencies. Their package
  hashes were checked against the signed Termux aarch64 index using the
  Termux automatic builds key CC72CF8BA7DBFA0182877D045A897D96E57CF20C.
  Host preparation uses Python, dpkg-deb and the Android SDK available in WSL.
- The guest uses util-linux script for the pseudo-terminal. XFCE components,
  Xvfb, xauth, D-Bus and xdotool come from the guest repositories. A local
  XWD surface feeds a reusable direct buffer. Android OpenGL ES 3 handles
  scaling and channel order. The EGL context owns texture and shader objects.
  Closing the display stops frame requests and releases the XWD file.
- A private guest Python process uses ctypes and the installed libxdo.so.3
  and libX11.so.6 to reuse one X connection across pointer and key events.
  The bridge accepts fixed application IDs and passes text as literal data.
  This removes the cost of creating a PRoot child for every pointer sample.
- Optional packages come from Parrot through APT. Echo supplies the XFCE
  appearance, LibreOffice and Atril provide office and PDF
  workflows, and Geany and Git support local development. Install desktop
  components individually to avoid a display manager and network manager
  that would compete with Android for device services.
- A virtual machine would isolate the kernel. The current SM-X910 has no
  confirmed accelerated path for third-party apps.

## Adaptive display and application shortcuts

The Android launcher routes a finite list of app IDs to the existing
desktop task. Android controls shortcut pinning. X11 owns the individual
guest windows. The optional NetSurf GTK browser provides a lightweight
alternative for simple pages while Firefox ESR tab stability remains open.

The x11-xserver-utils package supplies xrandr. Xvfb reserves a square XWD
surface using the longer physical axis, capped at 4096 pixels. RandR
changes the visible rectangle in place, including on keyboard resize.
GLES uses the backing stride and uploads the visible rectangle.
At 2960 pixels each square allocation is about 33.4 MiB. Fixed resolutions
remain available for smaller memory budgets. wmctrl implements window
maximization through the window manager protocol. These dependencies come
from the guest package manager and require no Android system privileges.

## Operational limits

Package retrieval and profile transfer require a development machine at setup.
After provisioning, launch locally. The offline Wine APK remains independent.
Verify distribution rights, corresponding sources, notices, signatures and
replicable package sources before redistribution. Do not commit APKs, Linux
images, guest state, diagnostic transcripts or user backups.
