# Orders in memory

**Waimanu Linux® distribution**

Run this example from its directory to page through sample orders, reject
an invalid quantity, correct it and print the resulting report.

```sh
cargo run --locked
cargo test --locked
```

The example reads [display.dds](display.dds) and [report.dds](report.dds)
and uses synthetic records. It needs no runtime service or database.
For persistent orders, see [order entry](../order_entry/).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
