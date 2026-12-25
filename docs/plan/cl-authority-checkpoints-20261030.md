# Live CL authority checkpoints and Cargo dependency qualification — 2026-10-30

The authenticated Resource Host now rechecks its retained selected program and
CALL authority at every dynamic engine checkpoint, including pure expressions
and assignments. SQL/message command checks remain around their effects. The
same actual Resource identity, invocation budget and Session facade are used.
No program is reselected and no separate budget or SQL context is created.

Two added tests cover rejection before an alias write, preservation of an earlier
write when authority is later revoked, actual alias sharing and rejection of a
foreign frame before admission. A callback carries the existing authority loan;
the library helper without selection continues to require a trusted Host.

## Verified local result

- 164 distinct core tests PASS: 151 plan/grammar/dynamic/budget/Resource/import/
  integrated cases, eight actual authenticated Host cases and five channel cases.
  The dynamic module has29 tests, including the two new bridge tests.
- Production Clippy directly against the qualified dependency graph with
  `-D warnings`, touched-module format and diff checks PASS.
- New legitimate rlib and runtime linked from this source. The final daemon
  passed37 no-database checks, with two processes exit0, durable own Job closure
  and fixture removal. This repeats the37-case set on the new binary, not74 cases.
- Private Rust1.99.1 default/opt0/debug0 qualification; not global Cargo, root
  default, release, all-targets or installed-system acceptance.

The [machine receipt](cl-authority-checkpoints-20261030.json) records hashes,
measured capacity and scope. Current runtime SHA256 is
`91cd7f092b65324382674215d4bc1ea5f90c46c850efc6e91fe590d535857a79`.
The previous qualified baseline, installed SDK and693 protected files remain
unchanged. No manual deletion, new full bundle, PG execution or credential was
created in this block. Existing512MiB growth guard and2GiB reserve remain intact.

## Cargo progress and remaining boundary

Normal locked/offline Cargo compiled the exact previously missing RPG consumer
`1c66191c1ce979a2`, then its SQL consumer `02527340d866b669`, forwarding the original
selected compiler arguments unchanged. The cumulative measured peak was62.0MiB;
the normal core compiler was stopped before execution by the stage selector.
The normal build also executed the default build script and emitted its RPG
module and PRTF C adapter. Optional native fixtures stayed disabled.

This is not a complete RPG test-suite or Cargo runtime PASS. The next normal
core selection `d302b611790bf9f7` emits both staticlib and rlib with debug2. A
comparable cached pair totals767,597,680B (732.0MiB), before transients, exceeding
the512MiB qualification budget. No attempt was forced and no manifest/fingerprint
was rewritten to suppress outputs.

A separate bounded Cargo check was also attempted. It stopped before compiling
host build dependency `format_file40f152b5925bdce6`, which needs a linked library;
the selector permitted only unprotected metadata outputs. Exit101, not a Cargo
check PASS. Its sampled growth was126,976B. The next safe check needs a scoped
budget/review for those actual host dependencies; the broad full build remains
separate.

## Parameters and next acceptance

PARM remains closed in wire CALL and CLJOB1 source publication. The authenticated
`Context.call_cl` still takes zero arguments and owns a new local frame. The
separately tested INT2/4 dynamic library is not an admitted parameterized service
program. Closing that gap requires an explicit parameter-bearing artifact
contract, selection/capture validation and an authenticated consumer that borrows
the actual caller frame. No wire variable name may be invented as caller storage.
Alias authority, wrong Job, type/width, shared work/calls/depth and failure cases
must pass together before enabling that route.

The existing IBM [PGM contract](https://www.ibm.com/docs/en/i/7.5.0?topic=p-program)
search excerpt confirms writable storage is required for a changed parameter.
Direct PGM and passing-parameters page retrieval returned403 in this block and
was not retried. No additional IBM semantic support is inferred from that failure.

A new G06 recipe is pinned to the final daemon above. Its offline validator checks
795 source files,693 protected files and current products/SDK/guard, actual runner
phase order and six negative cases; three existing phase/readiness tests pass.
The proposed window is12 minutes including cleanup, with source publication and
durable source-job closure before PG acquisition, then two-job PG/PF/SQL/CLJOB1
wire CALL vectors (cursor, transaction, exact data and SQLSTATE). It excludes
parameterized Resource execution and broader G06/F09 acceptance. The private
recoverable recipe is proposed only; a new explicit approval is still required.
No live result or CI PASS is claimed. PR17 remains draft; no merge or deploy.
