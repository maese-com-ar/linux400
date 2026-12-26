# Batch order close

**Waimanu Linux® distribution**

The `ORDDEMO` example uses CL to run a COBOL calculation and a C module
to validate and publish the report. The fixed input comes from
[orders.cpy](orders.cpy).

Check the four source files from the repository root.

```sh
cargo run --locked -p l400 --bin l400-order-close-demo -- --source-dir examples/order_close
```

To create a new `ORDDEMO` library, append `--install` only in an authenticated
test environment with the CL, C and COBOL toolchains. Inspect any partial
installation before retrying. The optional `--database` mode adds database
files and requires a configured database service.

In the installed test session, submit the fixed sample and inspect the spool.

```text
SBMJOB CMD(CALL PGM(ORDDEMO/ORDRUN) PARM(B01 OK)) JOB(ORDCLOSE)
WRKSPLF OUTQ(ORDDEMO/ORDOUT)
```

Expect net `63.17`, tax `6.32` and gross `69.49`. Check `ORDDEMO/LASTRUN`
and the existing report before resubmitting a batch.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
