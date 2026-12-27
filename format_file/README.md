# Compiled display and printer files

**Waimanu Linux® distribution**

This crate stores DSPF and PRTF definitions in reproducible manifests.
The preview loads the sample manifests, resolves format references and
shows how an incomplete in-memory catalog is rejected.

Run from this directory.

```sh
cargo run --locked --example catalog_preview
cargo test --locked
```

See the [COBOL record example](tests/cobol/) and
[record binding generator](../format_bindings/).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
