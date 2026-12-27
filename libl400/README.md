# Runtime

**Waimanu Linux® distribution**

The `l400` crate provides the authenticated runtime, object catalog,
authorities, jobs, record access, data queues and spool services. It builds
a Rust library and a static library for native callers.

Run from the repository root.

```sh
cargo build --locked -p l400 --lib
cargo test --locked -p l400
```

Direct file and queue APIs use local storage. The configured database
service shares SQL and record operations within the caller's transaction.
Use the authenticated service when testing job and authority behavior.

See the [command matrix](../docs/COMMAND_MATRIX.md),
[operator guide](../docs/OPERATIONS.md) and [recovery procedures](../docs/BACKUP_RESTORE.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
