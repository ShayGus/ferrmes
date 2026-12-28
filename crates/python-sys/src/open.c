#include <sqlite3.h>

/* The SQLite of rusqlite checks foreign keys from the start. The one that Python brings does not, and a plugin of
 * Hermes can count on that. A program can still turn the check on with PRAGMA foreign_keys. */
int ferrmes_sqlite3_open_v2(const char *name, sqlite3 **connection, int flags, const char *file_system) {
    int result = sqlite3_open_v2(name, connection, flags, file_system);
    if (result == SQLITE_OK) {
        result = sqlite3_db_config(*connection, SQLITE_DBCONFIG_ENABLE_FKEY, 0, (int *)0);
    }
    return result;
}
