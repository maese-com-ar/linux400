#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/socket.h>
#include <unistd.h>

/* Actual launcher fixture. No child spawning, identity changes or job controls. */
static int transfer(int fd, int writing, void *buffer, size_t size) {
    unsigned char *p = buffer;
    while (size) {
        ssize_t n = writing ? write(fd, p, size) : read(fd, p, size);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return 0;
        p += n;
        size -= (size_t)n;
    }
    return 1;
}
static int wait_gate(int argc, char **argv) {
    if (argc != 4) return 0;
    FILE *ready = fopen(argv[3], "wx");
    if (!ready) return 16;
    if (fputs("native witness\n", ready) == EOF || fclose(ready)) return 17;
    const struct timespec delay = {0, 1000000};
    while (access(argv[2], F_OK)) {
        if (errno != ENOENT) return 18;
        nanosleep(&delay, NULL);
    }
    return 0;
}
int main(int argc, char **argv) {
    alarm(8);
    const char *raw_fd = getenv("L400_RUNTIME_FD");
    if (!raw_fd || argc < 2) return 10;
    char *end = NULL;
    errno = 0;
    long parsed = strtol(raw_fd, &end, 10);
    if (errno || end == raw_fd || *end || parsed < 3 || parsed > INT_MAX) return 11;
    int fd = (int)parsed;
    /* The parent allocates the channel before setting the child's NOFILE
       limit. Check the inherited connected Unix stream, not an assumed slot. */
    struct sockaddr_storage peer;
    socklen_t peer_size = sizeof peer;
    int type = 0;
    socklen_t type_size = sizeof type;
    if (getpeername(fd, (struct sockaddr *)&peer, &peer_size) ||
        peer.ss_family != AF_UNIX ||
        getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &type_size) ||
        type != SOCK_STREAM) return 11;
    const char *direct = "{\"version\":1,\"command\":\"CALL\",\"arguments\":[\"PGM(APP/CLJOB)\",\"PARM((3 (*INT 4)) (4 (*INT 4)))\"],\"structured\":true}";
    const char *metadata = "{\"version\":1,\"command\":\"CHGCURLIB\",\"arguments\":[\"CURLIB(QGPL)\"],\"structured\":true}";
    const char *resource = "{\"version\":1,\"command\":\"CALL\",\"arguments\":[\"PGM(APP/RUN)\",\"PARM(0)\"],\"structured\":true}";
    const char *request = !strcmp(argv[1], "direct") ? direct :
        (!strcmp(argv[1], "resource") ? resource : metadata);
    if (!strcmp(argv[1], "disconnect")) {
        int status = wait_gate(argc, argv);
        if (status) return status;
        char pending[64000];
        memset(pending, ' ', sizeof pending);
        memcpy(pending, metadata, strlen(metadata));
        unsigned char header[4] = {0, 0, 250, 0};
        if (!transfer(fd, 1, header, 4) || !transfer(fd, 1, pending, sizeof pending)) return 19;
        shutdown(fd, SHUT_RDWR);
        close(fd);
        _exit(0);
    }
    for (int i = 0; i < 2; i++) {
        size_t n = strlen(request);
        unsigned char header[4] = {(n >> 24) & 255, (n >> 16) & 255, (n >> 8) & 255, n & 255};
        if (!transfer(fd, 1, header, 4) || !transfer(fd, 1, (void *)request, n) || !transfer(fd, 0, header, 4)) return 12;
        n = ((size_t)header[0] << 24) | ((size_t)header[1] << 16) | ((size_t)header[2] << 8) | header[3];
        char reply[65537];
        if (n > 65536 || !transfer(fd, 0, reply, n)) return 13;
        reply[n] = 0;
        if (puts(reply) == EOF || fflush(stdout)) return 15;
        if (!strstr(reply, "\"code\":\"CPF0000\"")) return 14;
    }
    return wait_gate(argc, argv);
}
