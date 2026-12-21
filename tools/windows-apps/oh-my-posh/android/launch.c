#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#ifdef PRISMA_APK
#include <sched.h>
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

static void use_channel(int fd, int other, pid_t parent, const sigset_t *original)
{
    if (close(other) || (fd != 3 && (dup2(fd, 3) < 0 || close(fd))) || fcntl(3, F_SETFD, 0))
        _exit(125);
    if (sigprocmask(SIG_SETMASK, original, NULL) || getppid() != parent) _exit(125);
}

/* A signal to the supervisor must stop the guest first. The server needs
 * its shutdown interval to release the service processes and registry. */
static int supervise(pid_t guest, pid_t server, const sigset_t *events)
{
    int code = -1, stopped = -1, cancelled = 0;
    while (code < 0 || stopped < 0) {
        int status;
        pid_t pid = waitpid(-1, &status, WNOHANG);
        if (pid == -1) {
            if (errno == EINTR) continue;
            return 125;
        }
        if (!pid) {
            int sig = sigwaitinfo(events, NULL);
            if (sig < 0 && errno != EINTR) return 125;
#ifdef PRISMA_APK
            if (sig == SIGALRM) {
                if (code < 0) kill(guest, SIGKILL);
                if (stopped < 0) kill(server, SIGKILL);
                continue;
            }
#endif
            if (sig > 0 && sig != SIGCHLD) {
                if (!cancelled) {
                    cancelled = sig;
#ifdef PRISMA_APK
                    alarm(8);
#endif
                }
                if (code < 0) kill(guest, SIGTERM);
            }
            continue;
        }
        int value = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
        if (pid == guest) code = value;
        if (pid == server) stopped = value;
    }
    fprintf(stderr, "session guest=%d server=%d\n", code, stopped);
    if (cancelled) return 128 + cancelled;
    return code ? code : stopped;
}

int main(int argc, char **argv)
{
    int fd[2], enable = 1;
    sigset_t events, original;
#ifdef PRISMA_APK
    if (argc < 2 || argc > 3) return 64;
    if (strcmp(argv[1], "init") && strcmp(argv[1], "version") && strcmp(argv[1], "run") &&
        strcmp(argv[1], "cmd") && strcmp(argv[1], "terminal")) return 64;
    if (argc == 3 && strcmp(argv[1], "run")) return 64;
    cpu_set_t mask;
    if (!sched_getaffinity(0, sizeof(mask), &mask)) {
        int cpu = CPU_ISSET(4, &mask) ? 4 : 0;
        while (cpu < CPU_SETSIZE && !CPU_ISSET(cpu, &mask)) ++cpu;
        if (cpu >= CPU_SETSIZE) return 69;
        CPU_ZERO(&mask);
        CPU_SET(cpu, &mask);
        if (sched_setaffinity(0, sizeof(mask), &mask)) return 69;
    }
    const char *ld = getenv("PRISMA_LD");
    const char *wine = getenv("PRISMA_WINE");
    const char *server_path = getenv("PRISMA_SERVER");
    if (!ld || !wine || !server_path) return 64;
#else
    if (argc != 2 || (strcmp(argv[1], "init") && strcmp(argv[1], "version"))) return 64;
#endif
    sigemptyset(&events);
    sigaddset(&events, SIGCHLD);
    sigaddset(&events, SIGTERM);
    sigaddset(&events, SIGINT);
    sigaddset(&events, SIGHUP);
#ifdef PRISMA_APK
    sigaddset(&events, SIGALRM);
#endif
    if (sigprocmask(SIG_BLOCK, &events, &original)) return 70;
#ifdef PRISMA_APK
    if (prctl(PR_SET_PDEATHSIG, SIGTERM, 0, 0, 0) || getppid() == 1) return 70;
#endif
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, fd)) return 70;
    if (setsockopt(fd[1], SOL_SOCKET, SO_PASSCRED, &enable, sizeof(enable))) {
        close(fd[0]);
        close(fd[1]);
        return 71;
    }
    pid_t parent = getpid();
    pid_t server = fork();
    if (!server) {
        /* A group timeout must reach the supervisor before Wine teardown. */
        if (setpgid(0, 0)) _exit(125);
        use_channel(fd[0], fd[1], parent, &original);
#ifdef PRISMA_APK
        execl(ld, ld, server_path, "-f", "-p0", (char *)NULL);
#else
        execl("bin/private-server", "private-server", "-f", "-p0", (char *)NULL);
#endif
        _exit(126);
    }
    pid_t guest = server < 0 ? -1 : fork();
    if (!guest) {
        if (setpgid(0, 0)) _exit(125);
        if (prctl(PR_SET_PDEATHSIG, SIGTERM, 0, 0, 0)) _exit(125);
        use_channel(fd[1], fd[0], parent, &original);
        if (setenv("WINESERVERSOCKET", "3", 1)) _exit(125);
#ifdef PRISMA_APK
        if (getenv("PRISMA_WINDOW")) {
            char pid[32];
            snprintf(pid, sizeof(pid), "%d", getpid());
            if (setenv("PRISMA_WINDOW_PID", pid, 1)) _exit(125);
        }
        if (!strcmp(argv[1], "init"))
            execl(ld, ld, wine, "wineboot.exe", "--init", (char *)NULL);
        else if (!strcmp(argv[1], "version"))
            execl(ld, ld, wine, "C:\\oh-my-posh.exe", "version", (char *)NULL);
        else if (!strcmp(argv[1], "terminal"))
            execl(ld, ld, wine, "cmd.exe", "/d", (char *)NULL);
        else if (!strcmp(argv[1], "cmd"))
            execl(ld, ld, wine, "cmd.exe", "/c", "ver", (char *)NULL);
        else
        {
            const char *exe = getenv("PRISMA_EXE");
            execl(ld, ld, wine, exe ? exe : "C:\\program.exe", argc == 3 ? argv[2] : NULL, (char *)NULL);
        }
#else
        if (!strcmp(argv[1], "init"))
            execl("bin/wine", "wine", "wineboot.exe", "--init", (char *)NULL);
        else
            execl("bin/wine", "wine", "C:\\oh-my-posh.exe", "version", (char *)NULL);
#endif
        _exit(127);
    }
    close(fd[0]);
    close(fd[1]);
    if (server < 0) return 72;
    if (guest < 0) {
        kill(server, SIGTERM);
        while (waitpid(server, NULL, 0) < 0 && errno == EINTR) {}
        return 73;
    }
    return supervise(guest, server, &events);
}
