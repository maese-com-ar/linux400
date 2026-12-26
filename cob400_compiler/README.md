# COBOL compiler

**Waimanu Linux® distribution**

`cob400c` uses GnuCOBOL and the C toolchain to build programs and modules.
Free format is the default. Use `--source-format fixed` for fixed format,
`--include` for copybook directories and `--link` for additional program
inputs. The output path must be new.

Run from the repository root.

```sh
cargo run --locked -p cob400c -- --help
cargo test --locked -p cob400c
```

See the [order close example](../examples/order_close/) and
[CRTCBLPGM](../docs/COMMAND_MATRIX.md). The [record fixtures](tests/record_programs/)
use explicit configurations for file and SQL access through the caller's session.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
