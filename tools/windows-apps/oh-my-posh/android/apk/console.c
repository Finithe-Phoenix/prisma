// Independent Windows x64 guest, packaged only in the instrumentation APK.
__declspec(dllimport) void *GetStdHandle(unsigned int);
__declspec(dllimport) char *GetCommandLineA(void);
__declspec(dllimport) int WriteFile(void *, const void *, unsigned int, unsigned int *, void *);
__declspec(dllimport) __declspec(noreturn) void ExitProcess(unsigned int);

void mainCRTStartup(void)
{
    const char *arg = GetCommandLineA();
    int fail = 0;
    while (*arg) {
        if (*arg++ == '!') fail = 1;
    }
    const char *message = fail ? "PRISMA FAIL\n" : "PRISMA X64!\n";
    unsigned int bytes = 0;
    if (!WriteFile(GetStdHandle(fail ? -12 : -11), message, 12, &bytes, 0) || bytes != 12)
        ExitProcess(9);
    ExitProcess(fail ? 7 : 0);
}
