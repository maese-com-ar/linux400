# COBOL caller for native RPG

**Waimanu Linux® distribution**

This fixture calls compiled RPG through a generated C interface. It checks
the input and output records against the interpreter and the display and
printer formats. It runs without an installed job or spool service.

Run from the repository root with Rust, a C11 compiler, GnuCOBOL and
the locked dependencies available offline.

```sh
export CARGO_TARGET_DIR="$(mktemp -d)"
bash rpg_frontend/native_example/tests/cobol/check.sh
```

Use a new absolute build directory for each run. Set `L400_COBOL_COMPILER`,
`L400_COBOL_INCLUDE` and `L400_COBOL_LIBDIR` for a custom toolchain.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
