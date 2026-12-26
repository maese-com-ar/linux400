# Display file terminal adapter

**Waimanu Linux® distribution**

The adapter maps terminal keys to DSPF events and renders the resulting
screen into a buffer. The preview uses sample order data and runs without
an interactive terminal or a runtime connection.

Run from this directory in a complete checkout.

```sh
cargo test --locked
cargo run --locked --example buffer_preview
```

See the [in-memory order example](../examples/order_entry_memory/).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
