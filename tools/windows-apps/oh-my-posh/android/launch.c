#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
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
            if (sig > 0 && sig != SIGCHLD) {
                if (!cancelled) cancelled = sig;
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
    if (argc != 2 || (strcmp(argv[1], "init") && strcmp(argv[1], "version"))) return 64;
    sigemptyset(&events);
    sigaddset(&events, SIGCHLD);
    sigaddset(&events, SIGTERM);
    sigaddset(&events, SIGINT);
    sigaddset(&events, SIGHUP);
    if (sigprocmask(SIG_BLOCK, &events, &original)) return 70;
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
        execl("bin/private-server", "private-server", "-f", "-p0", (char *)NULL);
        _exit(126);
    }
    pid_t guest = server < 0 ? -1 : fork();
    if (!guest) {
        if (setpgid(0, 0)) _exit(125);
        if (prctl(PR_SET_PDEATHSIG, SIGTERM, 0, 0, 0)) _exit(125);
        use_channel(fd[1], fd[0], parent, &original);
        if (setenv("WINESERVERSOCKET", "3", 1)) _exit(125);
        if (!strcmp(argv[1], "init"))
            execl("bin/wine", "wine", "wineboot.exe", "--init", (char *)NULL);
        else
            execl("bin/wine", "wine", "C:\\oh-my-posh.exe", "version", (char *)NULL);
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
