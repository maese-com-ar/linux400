# Order entry

**Waimanu Linux® distribution**

The `ORDAPP` example combines a display file, RPG price calculations,
CL and C programs, stock updates and batch reports.

## Check the sources

Run from the repository root. This command validates the source kit
without creating the library.

```sh
cargo run --locked -p l400 --bin l400-order-entry-demo -- \
  --source-dir examples/order_entry --with-search --with-report --with-forms --with-daily
```

## Try a sample order

1. On a disposable installation with the database and compilers configured,
   sign in as `QSECOFR`, enter `GO ORDAPP` and choose option 9. Review the
   changes. F10 creates the library and sample data. F12 cancels. If the
   library already exists, inspect it before attempting another installation.
2. Use option 1 with a test profile authorized for the application. Enter
   order `RCP01`, customer `C1` and quantity `7` for `TAPE`.
3. Press Enter and check that the unit price is `0.10` and the total is
   `0.70`. Use F12 to cancel or enter `Y` and press Enter to save.
4. If the session disconnects, check the order, stock and movements before
   retrying. After a price change, review the updated quote.

See the [operator guide](../../docs/OPERATIONS.md) for permissions, reports
and recovery. The [in-memory example](../order_entry_memory/) runs separately.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
