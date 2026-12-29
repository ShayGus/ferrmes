// Only the child gateway loads this shim. It makes one read of the environment by Rust slow, and tells when another thread
// changes the environment during that time.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static atomic_int readers;

static void create(const char *name) {
    char *(*real_getenv)(const char *) = dlsym(RTLD_NEXT, "getenv");
    char path[4096];
    snprintf(path, sizeof(path), "%s/%s", real_getenv("HERMES_HOME"), name);
    FILE *file = fopen(path, "a");
    if (file) fclose(file);
}

char *getenv(const char *name) {
    char *(*real_getenv)(const char *) = dlsym(RTLD_NEXT, "getenv");
    if (strcmp(name, "HERMES_IGNORE_USER_CONFIG")) return real_getenv(name);
    atomic_fetch_add(&readers, 1);
    usleep(100000);
    char *value = real_getenv(name);
    atomic_fetch_sub(&readers, 1);
    create("was_read");
    return value;
}

int setenv(const char *name, const char *value, int replace) {
    int (*real_setenv)(const char *, const char *, int) = dlsym(RTLD_NEXT, "setenv");
    if (atomic_load(&readers)) create("changed_during_a_read");
    return real_setenv(name, value, replace);
}
