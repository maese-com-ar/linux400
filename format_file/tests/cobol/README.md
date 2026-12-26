# COBOL record fixture

**Waimanu Linux® distribution**

This example generates copybooks from compiled formats, processes records
with COBOL packed decimals and checks the results against the display and
printer models. It runs locally without the runtime service.

Run from the repository root with Rust, a C compiler, GnuCOBOL and the
locked dependencies available offline.

```sh
export CARGO_TARGET_DIR="$(mktemp -d)"
bash format_file/tests/cobol/check.sh
```

Use a new absolute build directory for each run. Set `L400_COBOL_COMPILER`,
`L400_COBOL_INCLUDE` and `L400_COBOL_LIBDIR` for a custom toolchain.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
