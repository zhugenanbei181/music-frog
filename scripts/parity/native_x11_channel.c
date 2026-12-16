/*
 * Give the product an already-connected X11 socket. The runner installs a
 * kernel seccomp filter before exec, so no new connect/accept is possible, even
 * for code that bypasses this dynamic-library hook.
 */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <limits.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

static atomic_uint next_channel;

int connect(int fd, const struct sockaddr *address, socklen_t length) {
    const char *cursor = getenv("MUSICFROG_CAPTURE_X11_FDS");
    const char *port_text = getenv("MUSICFROG_CAPTURE_X11_PORT");
    if (!cursor || !port_text || !address ||
        length < sizeof(struct sockaddr_in) || address->sa_family != AF_INET) {
        errno = EPERM;
        return -1;
    }
    const long port = strtol(port_text, NULL, 10);
    const struct sockaddr_in *target = (const struct sockaddr_in *)address;
    if (port <= 0 || port > 65535 || ntohs(target->sin_port) != port ||
        target->sin_addr.s_addr != htonl(INADDR_LOOPBACK)) {
        errno = EPERM;
        return -1;
    }

    const unsigned nth = atomic_fetch_add(&next_channel, 1);
    for (unsigned i = 0; i <= nth; ++i) {
        char *end = NULL;
        const long channel = strtol(cursor, &end, 10);
        if (end == cursor || channel < 3 || channel > INT_MAX) {
            break;
        }
        if (i == nth) {
            struct sockaddr_in peer;
            socklen_t size = sizeof(peer);
            if (getpeername((int)channel, (struct sockaddr *)&peer, &size) != 0 ||
                size != sizeof(peer) || peer.sin_family != AF_INET ||
                peer.sin_addr.s_addr != target->sin_addr.s_addr ||
                peer.sin_port != target->sin_port) {
                break;
            }
            if (dup2((int)channel, fd) != -1) {
                close((int)channel);
                return 0;
            }
            break;
        }
        if (*end != ',') {
            break;
        }
        cursor = end + 1;
    }
    errno = EPERM;
    return -1;
}
