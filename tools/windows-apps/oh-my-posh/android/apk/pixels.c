// Standalone PE32+ drawing pad. Uses only Win32 window messages and GDI.
typedef void *Handle;
typedef unsigned int UInt;
typedef long long Result;
typedef struct { int left, top, right, bottom; } Rect;
typedef Result (*Proc)(Handle, UInt, Result, Result);
typedef struct {
    UInt style;
    Proc proc;
    int clsExtra, winExtra;
    Handle instance, icon, cursor, background;
    const char *menu, *name;
} Class;
#define API __declspec(dllimport)
API Handle CreateFileA(const char *, UInt, UInt, void *, UInt, UInt, Handle);
API int ReadFile(Handle, void *, UInt, UInt *, void *);
API int WriteFile(Handle, const void *, UInt, UInt *, void *);
API int CloseHandle(Handle);
API int MoveFileExA(const char *, const char *, UInt);
API int DeleteFileA(const char *);
API Handle GetModuleHandleA(const char *);
API __declspec(noreturn) void ExitProcess(UInt);
API unsigned short RegisterClassA(const Class *);
API Handle CreateWindowExA(UInt, const char *, const char *, UInt, int, int, int, int,
                           Handle, Handle, Handle, void *);
API Result DefWindowProcA(Handle, UInt, Result, Result);
API int GetMessageA(void *, Handle, UInt, UInt);
API Result DispatchMessageA(const void *);
API void PostQuitMessage(int);
API int InvalidateRect(Handle, const Rect *, int);
API Handle BeginPaint(Handle, void *);
API int EndPaint(Handle, const void *);
API int FillRect(Handle, const Rect *, Handle);
API Handle CreateSolidBrush(UInt);
API int DeleteObject(Handle);

static const UInt colors[] = {0x21150f,0xa47148,0xf3bf74,0xfbf7eb,0x99e739,0x67c2ff,0x7363fa,0xcf79a8};
static unsigned char board[12][20];
static int ink = 6;
static Handle brushes[8];

static const char file[] = "C:\\Prisma\\Pixels.dat";
static const char temp[] = "C:\\Prisma\\Pixels.tmp";

static void restore(void)
{
    unsigned char cells[sizeof(board)];
    UInt n = 0;
    Handle h = CreateFileA(file, 0x80000000, 1, 0, 3, 0, 0);
    if (h == (Handle)-1) return;
    int ok = ReadFile(h, cells, sizeof(cells), &n, 0);
    CloseHandle(h);
    if (!ok || n != sizeof(cells)) return;
    for (UInt i=0; i<n; i++) if (cells[i] >= 8) return;
    for (UInt i=0; i<n; i++) ((unsigned char *)board)[i] = cells[i];
}

static int save(void)
{
    UInt n = 0;
    Handle h = CreateFileA(temp, 0x40000000, 0, 0, 2, 0, 0);
    if (h == (Handle)-1) return 0;
    int ok = WriteFile(h, board, sizeof(board), &n, 0);
    if (CloseHandle(h) && ok && n == sizeof(board) && MoveFileExA(temp, file, 9)) return 1;
    DeleteFileA(temp);
    return 0;
}

static void box(Handle dc, int x, int y, int w, int h, int color)
{
    Rect r = {x, y, x+w, y+h};
    FillRect(dc, &r, brushes[color]);
}

static Result window(Handle hwnd, UInt msg, Result wp, Result lp)
{
    if (msg == 15) {
        Result paint[16];
        Handle dc = BeginPaint(hwnd, paint);
        box(dc,0,0,640,384,0);
        for (int j=0; j<12; j++)
            for (int i=0; i<20; i++)
                box(dc, 20+i*29, 18+j*29, 28, 28, board[j][i]);
        for (int i=0; i<8; i++) {
            if (ink == i) box(dc,605,17+44*i,34,34,3);
            box(dc,609,21+44*i,26,26,i);
        }
        EndPaint(hwnd, paint);
        return 0;
    }
    if (msg == 0x202) {
        int x = lp & 65535, y = (lp >> 16) & 65535;
        if (x>=605 && y>=17 && y<369) ink = (y-17)/44;
        if (x>=20 && y>=18 && x<600 && y<366) {
            board[(y-18)/29][(x-20)/29] = ink;
            if (!save()) { PostQuitMessage(24); return 0; }
        }
        InvalidateRect(hwnd, 0, 0);
        return 0;
    }
    if (msg == 2) { PostQuitMessage(0); return 0; }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

static Class cls;
void mainCRTStartup(void)
{
    Result message[8];
    int ret;
    cls.name = "PrismaPixels";
    cls.instance = GetModuleHandleA(0);
    cls.proc = window;
    if (!RegisterClassA(&cls)) ExitProcess(21);
    for (int i=0; i<8; i++) brushes[i] = CreateSolidBrush(colors[i]);
    for (int y=0; y<12; y++)
        for (int x=0; x<20; x++) {
            int a = x>6 ? x-6 : 6-x;
            int b = x>14 ? x-14 : 14-x;
            int c = (x-15)*(x-15)+(y-2)*(y-2) <= 2 ? 5 : 2;
            if (y>=3+a) c = y<5 ? 3 : 1;
            if (y>=5+b) c = y<7 ? 3 : 7;
            if (y>=9) c = (x+y)%6 ? 4 : 1;
            board[y][x] = c;
        }
    restore();
    if (!CreateWindowExA(0,cls.name,"Prisma Pixels",0x90000000u,32,32,640,384,
                         0,0,cls.instance,0)) ExitProcess(22);
    while ((ret = GetMessageA(message,0,0,0)) > 0) DispatchMessageA(message);
    for (int i=0; i<8; i++) DeleteObject(brushes[i]);
    ExitProcess(ret ? 23 : (UInt)message[2]);
}
