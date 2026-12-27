# SQL sessions

**Waimanu Linux® distribution**

`Session` runs precompiled SQL plans with typed host variables through a
caller-supplied driver. The caller controls transactions. A completed
statement does not imply a commit. An uncertain outcome blocks further
dispatch until the state is resolved.

Run from this directory.

```sh
cargo test --locked
cargo test --locked --features postgres-libpq --test libpq_probe
```

The second command checks the optional client library and requires
`libpq` 17 or newer. The separate [live test](tests/postgres_live.rs)
is ignored by default. It requires an existing, authorized test database
specified by `L400_SQL_AUTHORIZED_TEST_DSN`.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
