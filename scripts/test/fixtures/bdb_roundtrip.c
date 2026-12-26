/* Standalone synthetic Btree only. The qualification helper supplies every path. */
#ifdef MODERN
#include "bdb_shim.c"
#else
#include <db.h>
#if DB_VERSION_MAJOR != 5 || DB_VERSION_MINOR != 3 || DB_VERSION_PATCH != 28
#error "Expected the historical Berkeley DB 5.3.28 fixture"
#endif
#endif
#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    DB *db = NULL;
    int major, minor, patch;
    assert(argc == 3);
    puts(db_version(&major, &minor, &patch));
    assert(major == DB_VERSION_MAJOR && minor == DB_VERSION_MINOR && patch == DB_VERSION_PATCH);
#ifdef MODERN
    assert(!strcmp(argv[1], "edit"));
    assert(!l400_bdb_open(argv[2], 0, &db));
#else
    int create = !strcmp(argv[1], "write");
    assert(create || !strcmp(argv[1], "check"));
    assert(!db_create(&db, NULL, 0));
    assert(!db->open(db, NULL, argv[2], NULL, DB_BTREE,
                     create ? DB_CREATE | DB_EXCL : DB_RDONLY, 0600));
#endif
    for (unsigned char i = 0; i < 100; i++) {
        unsigned char key[] = {0, i};
        unsigned char value[] = {0, i, 127, 255};
#ifdef MODERN
        void *data = NULL;
        uint32_t len = 0;
        assert(!l400_bdb_get(db, key, sizeof(key), &data, &len));
        assert(len == sizeof(value) && !memcmp(data, value, len));
        l400_bdb_free(data);
        value[2] ^= i;
        assert(!l400_bdb_put(db, key, sizeof(key), value, sizeof(value)));
#else
        DBT k = {0}, v = {0};
        k.data = key;
        k.size = sizeof(key);
        if (create) {
            v.data = value;
            v.size = sizeof(value);
            assert(!db->put(db, NULL, &k, &v, DB_NOOVERWRITE));
        } else {
            assert(!db->get(db, NULL, &k, &v, 0));
            value[2] ^= i;
            assert(v.size == sizeof(value) && !memcmp(v.data, value, v.size));
        }
#endif
    }
    assert(!db->close(db, 0));
    return 0;
}
