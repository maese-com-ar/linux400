# Opt-in direct CL ingress and final delivery — 2026-10-30

An explicitly configured reviewed Rust host can now process an authenticated
socket CALL with typed INT2/INT4 literals directly on its retained Resource Job.
The registered producer export entry is not called. Normal factory, residence,
full graph validation and teardown still run under the existing own-review rules.
The ordinary runtime/default Service remains closed to CLJOB2 wire PARM.

## Admission and actual execution

`Service::with_candidate_cl_ingress` is a trusted host API, not a client field,
serialized approval or normal runtime CLI option. It requires an already configured
own reviewed provider and one canonical cataloged context anchor. The anchor pins
an actual published service OBJID, full descriptor/digest and context-only export:
`CL_REQUEST`, symbol marker `own_cl_request_context_v1`, semantic version1, no
inputs/result and borrowed-resources context. Marker text alone grants nothing;
actual object/command authority, full own registration and live administrative
admission remain necessary. Reserved system symbol rules were not relaxed.

The selected target's logical reference, resolved path, OBJID and exact bytes are
retained together. Execution uses that selection instead of resolving a replacement
between admission and execution. Logical names are not reconstructed from physical
paths: the QTEMP unit integration compiles a real CLJOB2 into the actual Job's
temporary namespace, executes it and verifies its delivery pin.

The existing Job prepares and retains its real host/provider association. A wholly
CL-only graph is required; a database/parked SQL port or display loan is rejected.
The service-owned body borrows the actual manager residence and constructs the
real Context under the same graph, owner, resource identity and invocation budget.
It does not create a placeholder SQL driver, new Session, independent CL quota or
legacy/native handoff. A context-only export cannot be replaced by an ordinary RUN
export. An unwind marks the same retained context terminal.

The root invocation consumes the anchor's actual work/calls/depth limits before
the CL local invocation charges them again normally. Client aliases remain invalid;
constants use private cells and provide no copyout tables. Existing trusted
producer alias calls remain covered by regression tests.

## Completion and delivery

The real borrowed caller is checked before parsing and at execution checkpoints.
The existing generic/typed CPF policy from the preceding block is retained. An
error may deliver its fixed diagnostic envelope; it cannot accept a producer
scalar/copyout or clear the invocation's rejected state. Root/service authority
is revalidated even for diagnostics by the manager and graph acceptance boundary.

Before the connection sends the frame, a staged pin rechecks target and anchor
bytes/OBJID, object authority, the actual Job/catalog, complete provider graph and
live admission. The effective inherited deadline is retained through history and
final delivery, including constructor/selection failures that have no success pin.
Cancellation and expiry stop delivery. The socket write keeps the stricter of the
existing transport timeout and remaining CALL time, restoring the old setting on
success or error. A partial/failed frame is never replayed; the connection closes.

These are live checkpoints, not atomic permission-and-kernel-write transactions.
Revocation after the final check or effects already performed are not rolled back.
Execution history may already record completion when later delivery fails; that
is not an acknowledgement or exactly-once guarantee. Inspect uncertain effects
from a new authenticated session rather than automatically repeating CALL.

## Qualification

Nine new actual manager/Context integrations cover direct execution without
producer entry and retained Job identity, default closure/unmarked exports,
client aliases/no implicit SQL, anchor quotas, actual target/anchor/provider
revocation before delivery, expiry after the execution scope, bounded socket
backpressure with timeout restoration, and resolved QTEMP selection. A real graph
guard arms cancellation or changes actual target authority at checkpoint40 during
a loop; neither case releases accumulated CL message output. No substitute Owner,
Job, SQL driver or critical Resource type is used.

284 distinct Rust tests passed:268 selected core tests,13 additional CALL/wire
regressions and three transport tests, counting overlap once. One unchanged data-only CLI preparation helper
remains ignored: `compiler::service::resources::tests::prepare_resource_cli_sources`.
Production Clippy with `-D warnings`, touched Rust formatting and Python syntax pass.
Failed qualification attempts remain in local evidence; fixture provenance, reserved
symbol, qualified-name bookkeeping and lint errors were corrected without weakening
controls. The final runs use the exact promoted source manifest.

The owned no-database socket fixture passed224 controls in3.203s including cleanup.
It publishes the real package/service and context anchor using public metadata
commands and the actual returned OBJID, then requires own review and admission.
Direct INT2/INT4 calls return messages and the exact authenticated Job without a
producer callback. Client aliases, width mismatch, bounded infinite control and
revoked provider reject without accepted tables. Existing native producer cases
remain26 observations, not additional hidden entries for direct requests.

All seven default wire-negative vectors also run against the newly compiled core
without the opt-in, preserving target identity/grants and Job. Three runtime exits
were0; interactive Jobs closed durably and the fixture namespace was removed.
No database, credential or host permission was created or changed.

The private profile remains Rust1.99.1/default/opt0/debug0, existing dependency graph,
root embed-bitcode=no without LTO. Every build checked the5.5GiB initial floor.
Cumulative compile/test execution, including failed attempts, was292.668s of300;
sampled peak239,722,496 bytes (228.6MiB) stayed below512MiB. Stable candidate library,
host, test executable and Clippy output paths were reused. A small focused writer-test executable was retained; no redundant product cohort,
full bundle or pruning was introduced. Baseline, SDK and original693 protected
inputs remain intact; final free space was approximately5.56GiB before publishing.

## Absolute deadline under partial progress

Final review found that one socket timeout per syscall could renew the time
allowance when `write_all` made partial progress. The follow-up uses one encoded
frame and an advancing offset, checking the original absolute deadline and
cancellation before every attempt and after partial progress. Remaining CALL time
is recalculated each time and compared with the old stricter transport timeout.
No prefix or frame is restarted. Errors restore the old setting and close the
connection under the existing no-replay contract.

The focused RED used the exact production writer with real service types and real
Unix sockets: two failures, one pass. A slow reader failed the absolute-frame
reason, and cancellation at a partial-write boundary was reported as WouldBlock.
All three passed after correction, then passed inside the full core. The actual
core/host and224 socket controls were rebuilt/rechecked, and the final distinct
Rust total is284. Nine already-passed direct tests were skipped only in the second
host suite; overlapping focal and core test results are not added together.

The original CLOSED receipt remains immutable. Follow-up execution retained the
same original disk baseline, sampled minimum and cumulative300-second ceiling;
its budget did not restart at zero. This fix has no normal-runtime activation.

## Final Unix socket write, 2026-12-25 UTC

A native caller read both 217-byte replies and exited successfully. The
broker then observed a hangup and returned an interruption for the second
reply. Delaying the return to the sender after the last successful send
by 30 ms reproduced the failure with the actual C launcher. The same
ordering passed after the change.

The CL writer checks for cancellation before writing, after partial progress
and after the complete frame has been queued. Until the last byte, a
disconnect always interrupts the operation. At local completion a peer
can already have read the response and exited. For this last check alone,
a hangup is accepted only when the Linux Unix socket has no queued output
and a second check still shows a hangup without an error. A reset,
unread data at shutdown, an invalid descriptor or a failed observation
interrupts delivery. The service and job stop flags, the absolute CALL
deadline and the old socket timeout still apply.

The regression tests use socket pairs and read the final frame, discard
the body after reading the prefix or shut down with queued data. They
also exercise job and service cancellation after the read. The transport
result describes the local write. It cannot confirm a database commit,
authorize cleanup or prove the recipient acted on the data.

The checks use [poll](https://man7.org/linux/man-pages/man2/poll.2.html)
and [TIOCOUTQ](https://man7.org/linux/man-pages/man2/FIONREAD.2const.html)
on [Linux Unix sockets](https://github.com/torvalds/linux/blob/master/net/unix/af_unix.c).

## Remaining acceptance

The normal runtime binary/configuration has not been replaced or enabled. A
production context-anchor/admission rollout and its operational qualification
remain separate. The in-execution cancellation/revocation proof uses the real
manager's guarded unit integration; live scheduler ENDJOB and multiUID socket
acceptance remain unqualified. General dynamic CPF/message percolation, atomic
revocation/write, new-core PostgreSQL, standard Cargo/staticlib, release/optional
backends and remote CI are not PASS claims. No merge or deployment occurred.

See [authenticated completion](cl-wire-lifecycle-20261030.md),
[literal adapter](cl-wire-adapter-20261030.md) and [CL-only loan](cl-only-carrier-20261030.md).
