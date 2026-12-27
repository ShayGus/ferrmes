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
            if (mode && ((!strcmp(mode, "publish") && !strncmp(name, ".tmp", 4)) ||
                (!strcmp(mode, "gateway-pid") && !strcmp(name, "gateway.pid")))) {
                errno = ENOSPC;
                return -1;
            }
        }
    }
    return real_write(fd, bytes, count);
}

static int sqlite_journal_full(int fd) {
    const char *home = getenv("HERMES_HOME");
    const char *mode = getenv("FERRMES_TEST_DISK_MODE");
    if (!home || !mode || strcmp(mode, "sqlite-journal")) return 0;
    char entry[64], path[PATH_MAX];
    snprintf(entry, sizeof(entry), "/proc/self/fd/%d", fd);
    ssize_t len = readlink(entry, path, sizeof(path) - 1);
    if (len < 0) return 0;
    path[len] = 0;
    size_t prefix = strlen(home);
    return !strncmp(path, home, prefix) &&
        (!strcmp(path + prefix, "/state.db-journal") || !strcmp(path + prefix, "/state.db-wal"));
}

ssize_t pwrite(int fd, const void *bytes, size_t count, off_t offset) {
    ssize_t (*real_pwrite)(int, const void *, size_t, off_t) = dlsym(RTLD_NEXT, "pwrite");
    if (sqlite_journal_full(fd)) { errno = ENOSPC; return -1; }
    return real_pwrite(fd, bytes, count, offset);
}

ssize_t pwrite64(int fd, const void *bytes, size_t count, off64_t offset) {
    ssize_t (*real_pwrite64)(int, const void *, size_t, off64_t) = dlsym(RTLD_NEXT, "pwrite64");
    if (sqlite_journal_full(fd)) { errno = ENOSPC; return -1; }
    return real_pwrite64(fd, bytes, count, offset);
}
