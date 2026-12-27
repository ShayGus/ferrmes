// Only the child CLI loads this shim. The real test filesystem remains writable.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

ssize_t write(int fd, const void *bytes, size_t count) {
    ssize_t (*real_write)(int, const void *, size_t) = dlsym(RTLD_NEXT, "write");
    char entry[64], path[PATH_MAX];
    snprintf(entry, sizeof(entry), "/proc/self/fd/%d", fd);
    ssize_t len = readlink(entry, path, sizeof(path) - 1);
    const char *home = getenv("HERMES_HOME");
    if (len > 0 && home) {
        path[len] = 0;
        size_t prefix = strlen(home);
        if (!strncmp(path, home, prefix) && path[prefix] == '/') {
            const char *name = path + prefix + 1;
            const char *mode = getenv("FERRMES_TEST_DISK_MODE");
            if (mode && !strcmp(mode, "probe") && !strncmp(name, ".space-probe-", 13)) {
                errno = EDQUOT;
                return -1;
            }
            if (mode && !strcmp(mode, "publish") && !strncmp(name, ".tmp", 4)) {
                errno = ENOSPC;
                return -1;
            }
        }
    }
    return real_write(fd, bytes, count);
}
