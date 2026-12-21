/* Included by the private Unix win32u build only. */
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

static inline const char *prisma_window_dir(void)
{
    const char *pid = getenv("PRISMA_WINDOW_PID");
    return pid && atoi(pid) == getpid() ? getenv("WINEPREFIX") : NULL;
}

#ifdef PRISMA_FRAME
static BOOL prisma_present(struct window_surface *surface, const BITMAPINFO *info, const void *bits)
{
    const char *dir = prisma_window_dir();
    const BITMAPINFOHEADER *b = &info->bmiHeader;
    char tmp[512], frame[512];
    struct window_rects rects;
    unsigned int header[6], width, height, row;
    int fd;
    FILE *out;
    BOOL ok;

    if (!dir || !surface->hwnd || b->biBitCount != 32 || b->biWidth <= 0 || b->biWidth > 4096 ||
        !b->biHeight || b->biHeight < -4096 || b->biHeight > 4096) return TRUE;
    if (!get_window_rects(surface->hwnd, COORDS_SCREEN, &rects, get_thread_dpi())) return TRUE;
    width = min(b->biWidth, rects.visible.right - rects.visible.left);
    height = min(abs(b->biHeight), rects.visible.bottom - rects.visible.top);
    if (width < 16 || height < 16 || width > 4096 || height > 4096 || width*height > 4194304) return TRUE;
    if (snprintf(tmp, sizeof(tmp), "%s/frame-XXXXXX", dir) >= sizeof(tmp)) return FALSE;
    snprintf(frame, sizeof(frame), "%s/frame", dir);
    if ((fd = mkstemp(tmp)) < 0) return FALSE;
    if (!(out = fdopen(fd, "wb"))) { close(fd); unlink(tmp); return FALSE; }
    header[0] = 0x31494447; /* GDI1 */
    header[1] = HandleToUlong(surface->hwnd);
    header[2] = width;
    header[3] = height;
    header[4] = rects.client.left - rects.visible.left;
    header[5] = rects.client.top - rects.visible.top;
    ok = fwrite(header, sizeof(header), 1, out) == 1;
    for (row = 0; ok && row < height; row++)
    {
        unsigned int y = b->biHeight < 0 ? row : b->biHeight - row - 1;
        ok = fwrite((const char *)bits + 4 * y * b->biWidth, 4, width, out) == width;
    }
    if (fclose(out) || !ok || rename(tmp, frame)) { unlink(tmp); return FALSE; }
    return TRUE;
}
#endif

#ifdef PRISMA_INPUT
static void prisma_input(void)
{
    const char *dir = prisma_window_dir();
    char path[512];
    int data[4], fd;
    HWND hwnd, child;
    POINT pt;
    ssize_t len;
    if (!dir || snprintf(path, sizeof(path), "%s/input", dir) >= sizeof(path)) return;
    if ((fd = open(path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK)) < 0) return;
    len = read(fd, data, sizeof(data));
    close(fd);
    if (len != sizeof(data)) return;
    hwnd = UlongToHandle(data[0]);
    if (!is_current_thread_window(hwnd) || unlink(path)) return;
    if (data[1] == 1) { NtUserPostMessage(hwnd, WM_CLOSE, 0, 0); return; }
    if (data[1] || (unsigned int)data[2] >= 4096 || (unsigned int)data[3] >= 4096) return;
    pt.x = data[2];
    pt.y = data[3];
    child = NtUserChildWindowFromPointEx(hwnd, pt.x, pt.y, CWP_SKIPDISABLED | CWP_SKIPINVISIBLE);
    if (child && child != hwnd && is_current_thread_window(child))
    {
        map_window_points(hwnd, child, &pt, 1, get_thread_dpi());
        hwnd = child;
    }
    NtUserPostMessage(hwnd, WM_MOUSEMOVE, 0, MAKELPARAM(pt.x, pt.y));
    NtUserPostMessage(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(pt.x, pt.y));
    NtUserPostMessage(hwnd, WM_LBUTTONUP, 0, MAKELPARAM(pt.x, pt.y));
}
#endif
