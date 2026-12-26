# C compiler

**Waimanu Linux® distribution**

`c400c` compiles C source into a native `*PGM`. Use `--module` to produce
a relocatable object for linking. Choose a new output path. Set
`L400_LIB_PATH` to the directory containing the runtime library if needed.

From the repository root, inspect the options and run the compiler tests.

```sh
cargo run --locked -p c400c -- --help
cargo test --locked -p c400c
```

For a cataloged C source member, see [CRTPGM and CALL](../docs/COMMAND_MATRIX.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
