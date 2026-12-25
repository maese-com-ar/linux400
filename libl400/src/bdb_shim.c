#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <db.h>
#include <sys/stat.h>

#if DB_VERSION_MAJOR != L400_DB_MAJOR || DB_VERSION_MINOR != L400_DB_MINOR || DB_VERSION_PATCH != L400_DB_PATCH
#error "Berkeley DB header does not match the pinned release"
#endif

int l400_bdb_missing(int status) {
    return status == DB_NOTFOUND;
}

static int open_tree(const char *path, uint32_t flags, DB **out_db) {
    DB *db = NULL;
    int ret = db_create(&db, NULL, 0);
    if (ret != 0) {
        return ret;
    }

    ret = db->open(db, NULL, path, NULL, DB_BTREE, flags | DB_THREAD, 0600);
    if (ret != 0) {
        db->close(db, 0);
        return ret;
    }
    *out_db = db;
    return 0;
}

int l400_bdb_open(const char *path, int create, DB **out_db) {
    int major, minor, patch;
    db_version(&major, &minor, &patch);
    if (major != DB_VERSION_MAJOR || minor != DB_VERSION_MINOR || patch != DB_VERSION_PATCH) {
        return DB_VERSION_MISMATCH;
    }
    // Reopening an existing tree must never create a missing file. It must
    // still allow authorized updates on writable media, including FIFO pops.
    int rc = open_tree(path, create ? (DB_CREATE | DB_EXCL) : 0, out_db);
    if (!create && (rc == EACCES || rc == EROFS)) {
        return open_tree(path, DB_RDONLY, out_db);
    }
    return rc;
}

int l400_bdb_matches(DB *db, int held) {
    int actual;
    struct stat opened, pinned;
    int rc = db->fd(db, &actual);
    if (rc != 0) return rc;
    if (fstat(actual, &opened) || fstat(held, &pinned)) return errno;
    return opened.st_dev == pinned.st_dev && opened.st_ino == pinned.st_ino ? 0 : ESTALE;
}

int l400_bdb_close(DB *db) {
    return db->close(db, 0);
}

int l400_bdb_put(DB *db, const void *key, uint32_t key_len, const void *data, uint32_t data_len) {
    DBT key_dbt, data_dbt;
    memset(&key_dbt, 0, sizeof(DBT));
    memset(&data_dbt, 0, sizeof(DBT));
    key_dbt.data = (void *)key;
    key_dbt.size = key_len;
    data_dbt.data = (void *)data;
    data_dbt.size = data_len;
    int rc = db->put(db, NULL, &key_dbt, &data_dbt, 0);
    return rc == 0 ? db->sync(db, 0) : rc;
}

int l400_bdb_get(DB *db, const void *key, uint32_t key_len, void **out_data, uint32_t *out_len) {
    DBT key_dbt, data_dbt;
    memset(&key_dbt, 0, sizeof(DBT));
    memset(&data_dbt, 0, sizeof(DBT));
    key_dbt.data = (void *)key;
    key_dbt.size = key_len;
    data_dbt.flags = DB_DBT_MALLOC;

    int ret = db->get(db, NULL, &key_dbt, &data_dbt, 0);
    if (ret != 0) {
        return ret;
    }

    *out_data = data_dbt.data;
    *out_len = data_dbt.size;
    return 0;
}

int l400_bdb_del(DB *db, const void *key, uint32_t key_len) {
    DBT key_dbt;
    memset(&key_dbt, 0, sizeof(DBT));
    key_dbt.data = (void *)key;
    key_dbt.size = key_len;
    int rc = db->del(db, NULL, &key_dbt, 0);
    return rc == 0 ? db->sync(db, 0) : rc;
}

int l400_bdb_cursor_open(DB *db, DBC **out_cursor) {
    return db->cursor(db, NULL, out_cursor, 0);
}

int l400_bdb_cursor_get(DBC *cursor, void **out_key, uint32_t *out_key_len, void **out_data, uint32_t *out_data_len, int position) {
    uint32_t flags;
    switch (position) {
    case 0: flags = DB_FIRST; break;
    case 1: flags = DB_NEXT; break;
    case 2: flags = DB_LAST; break;
    default: return EINVAL;
    }
    DBT key_dbt, data_dbt;
    memset(&key_dbt, 0, sizeof(DBT));
    memset(&data_dbt, 0, sizeof(DBT));
    key_dbt.flags = DB_DBT_MALLOC;
    data_dbt.flags = DB_DBT_MALLOC;

    int ret = cursor->get(cursor, &key_dbt, &data_dbt, flags);
    if (ret != 0) {
        return ret;
    }

    *out_key = key_dbt.data;
    *out_key_len = key_dbt.size;
    *out_data = data_dbt.data;
    *out_data_len = data_dbt.size;
    return 0;
}

int l400_bdb_cursor_close(DBC *cursor) {
    return cursor->close(cursor);
}

void l400_bdb_free(void *ptr) {
    free(ptr);
}
