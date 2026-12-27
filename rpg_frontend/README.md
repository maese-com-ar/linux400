# RPG frontend

**Waimanu Linux® distribution**

This crate checks free-form RPG source, builds typed record and SQL plans,
and generates native code for the supported language subset.

Run from this directory to check the sample source, exercise its record
bindings and run the tests.

```sh
cargo run --locked --bin rpg-check < examples/line_amount.rpgle
cargo run --locked --example rpg_records
cargo test --locked
```

Use `rpg-rust` to emit Rust source and `rpg-sql-plan` to inspect embedded SQL.
See the [native example](native_example/) for compilation and the
[SQL session](../sql_session/) for execution.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
