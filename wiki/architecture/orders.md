# Order entry and close

**Waimanu Linux® distribution**

Two applications exercise related contracts with independent data.
[ORDAPP](../../examples/order_entry/) covers customer orders, inventory and
reports. [ORDDEMO](../../examples/order_close/) is a small batch close with
a known arithmetic result. The [in-memory example](../../examples/order_entry_memory/)
isolates display, selection and report rendering.

## Reproduce the source checks

```sh
cargo run --locked -p l400 --bin l400-order-entry-demo -- \
  --source-dir examples/order_entry --with-search --with-report --with-forms --with-daily
cargo run --locked -p l400 --bin l400-order-close-demo -- --source-dir examples/order_close
```

These commands inspect source kits. Installation requires an authenticated
test environment and the corresponding compilers. The [kit installer](../../libl400/src/orders/kit.rs)
creates a fresh library. If an operation fails, inspect what was published
before retrying. Never adopt or replace an existing application implicitly.

## ORDAPP transaction

1. The [terminal driver](../../libl400/src/orders.rs) uses one job for the
   cataloged `ORDDSP` forms, native price calculation and final CL call.
   It accepts up to 128 active articles and eight order lines. No database
   transaction remains open while waiting for keyboard input.
2. [Master operations](../../examples/order_entry/master.c) maintain
   customer and article state and stock receipts. The form shows a quote.
   An order of seven `TAPE` units priced at `0.10` should display `0.70`.
   Cancel before submission to check that stock and orders remain unchanged.
3. [The write path](../../examples/order_entry/put.c) locks the header and
   existing lines. It verifies the expected revision, open state, active
   customer, article prices and available stock. A stale quote requires
   review. Update stock by the difference between old and new quantities.
   Record movements by order, revision and SKU. Replace details and update
   the exact header total in one transaction.
4. [Terminal actions](../../examples/order_entry/finish.c) move an open
   order to `CANCELED` or `CLOSED`. Cancellation returns reserved quantities.
   Closing preserves the stock change already recorded. Check the recorded
   action, base revision and resulting revision before accepting a repeated
   decision. The print record associates order, revision, origin and output
   queue with a payload and receipt. An uncertain receipt requires checking
   both that record and the [spool](messaging.md).

Use [logical-file search](../../examples/order_entry/search.c) to verify
`CUSTNAME` on name/customer ID, `ARTNAME` on name/SKU and `ORDCUST` on
customer ID/order ID. Position with `SETLL` for the initial page or `SETGT`
after the last composite key. `READE` stays within the prefix. The search
uses 20 results plus one lookahead and preserves the caller's transaction.
Test duplicates, quoting, continuation and the final partial page against
an independently queried physical file.

## Batch close and recovery

`ORDDEMO/ORDRUN` drives a COBOL calculation and C validation from CL.
Its fixed sample should give net `63.17`, tax `6.32` and gross `69.49`.
Database mode reads `ORDERS` inside the unit of work and checks stock,
movements and close identity. Inspect `ORDDEMO/LASTRUN` and
`ORDDEMO/ORDOUT` before a resubmission. In a concurrent test, show that
two distinct native workers contend on the same close. Check the single
successful result and the conflicting transaction's outcome.

| Failure window | What to verify |
| --- | --- |
| Before commit | Link the native process, job and database backend. Observe an active transaction and its lock. After termination the transaction and lock disappear and the old business state remains. |
| After commit, before reply | Confirm the backend has left the transaction. Expect one durable change without requiring an application acknowledgment. Inspect before retrying. |
| Service or database loss | Reopen with a fresh process. Compare header, details, movements, stock, terminal decisions, output and job history with the independent expected state. |

The `order-entry-faults-v3` harness derives test-only programs and records
the exact intervention point. Do not count a correct final balance as
proof of a requested interruption unless the termination receipt is also
present. Preserve the failed observation when repeating a trial.

## Evidence and limits

Use matching release binaries, a disposable database and a fresh evidence
directory. Set `candidate` to the full Git commit that produced the binaries.
The [database fixture](../../scripts/test/test_runtime_database.py) checks
the production sources and hashes the runtime, compilers and library. It
reopens the database after an orderly stop and after isolated runtime and
database failures.

```sh
python3 -B scripts/test/test_runtime_database.py --bin-dir "$sdk" --call \
  --order-entry --order-entry-races --order-entry-candidate "$candidate" \
  --evidence "$new/races.json"
python3 -B scripts/test/test_runtime_database.py --bin-dir "$sdk" --call \
  --cobol --order-close --order-close-concurrency --evidence "$new/close.json"
```

The race exercise starts 22 workers in 11 pairs. It checks overlap,
transaction results, inventory, job identities and logs. It never requests
worker termination. Its receipts use `order-entry-races-v1`.

The separate failure exercise uses `--order-entry-faults` in place of
`--order-entry-races` and needs a new output path. Run it only in a
disposable fixture where immediate termination of its own native workers
is authorized. It requires the same 11 pairs and 18 further jobs interrupted
before and after commit. Only this full exercise can produce
`order-entry-faults-v3`. The two receipts cannot substitute for one another.

For historical comparison, the PostgreSQL 19 run on business sources
`e37bd871049aa72eec842c86504b49334ab2e5c4` reported 11 races with
22 jobs and 18 interrupted jobs divided evenly around commit. It checked
the same 40 outcomes across four service processes. The controller reports
were `d6e68da26a971198adf48fdabc4b8491d2610786bfbf50e650f7d03088736456`
for entry and `c92aa2540dc02f7b42b1930f51f43cdfc3eaaadf8304038a5c6a705e32a29031`
for close. See the [archive reference](Architecture.md) for the individual receipts.

The same-UID concurrency run cannot establish cross-profile authority or
installed usability. Repeat the console and failure paths on the exact
candidate using `scripts/test/test_ci_iso_install.py --order-console`
and the [installed qualification](installed-capacity.md) procedure.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
