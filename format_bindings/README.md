# Record bindings

**Waimanu Linux® distribution**

`l400-format-bindgen` reads DDS from standard input and writes C or COBOL
bindings for a display or printer format. Select `dspf-response` for
display responses.

From the repository root, print the C header for the sample item format.

```sh
cargo run --locked --manifest-path format_bindings/Cargo.toml --bin l400-format-bindgen -- \
  --kind dspf --format ITEM --prefix ordapp_item < examples/order_entry_memory/display.dds
cargo test --locked --manifest-path format_bindings/Cargo.toml
```

Validate the completed record before passing it to a consumer.
See the [compiled format examples](../format_file/).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
