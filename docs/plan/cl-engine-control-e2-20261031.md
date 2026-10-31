# E2: observed CL interruption and busy-hold rejection — 2026-10-31

Real same-UID owned fixtures now qualify **safe Interrupted ordering** and
**rejection of a hold while service work is active**. This does not qualify a
successful Ended acknowledgement, full cooperative pause or full IBM cleanup.

## Actual control evidence

The controller submits a genuine scheduled C caller through native admission and
the sealed launcher. Its private RPC invokes the reviewed CL-only producer on
the retained authenticated Job. The native primary comes from the actual durable
scheduler record, is different from the daemon PID and is checked against its
current kernel identity before control; Control rechecks identity before signals.
The fixture uses authentic native procfs boot identity without a private fallback.

The final immediate-ENDJOB trace observed these ordered events:

| Sequence | Observation |
| --- | --- |
| 2 | Authorized CL body statement, not a constructor |
| 4 | Durable immediate-ending intent |
| 5 | Controller cancellation-flag store returned |
| 6 | Explicit cancellation observed inside a real engine checkpoint |
| 7 | Engine returned an error |
| 8 | Actual service loan count reached zero |
| 9 | RPC remained uncertain |
| 10 | Actual owned primary was waited/reaped |
| 11 | Scheduler committed Interrupted |

There was no successful engine return or successful local reply after intent.
The fixture's shutdown flag remained false throughout acceptance; teardown was
not substituted for ENDJOB. It did not replay, recover or requeue the attempt.

The separate real HLDJOB case was rejected with one active service loan, without
a process-only Held acknowledgement. The finite CL program subsequently finished
naturally and the job became Completed. Rejection prevents a false promise of
suspension; it is not a resumable pause of the daemon's CL work.

## Passive witness and reproducibility

The test-only observer binds the actual claimed scheduler number and pins the
private catalog path/device/inode. A body marker is emitted after real scope and
authority checkpointing. Actual cancellation observations, engine return, loan
release, local frame write, child wait and durable state have separate events.
No Session, ProcessIdentity, cancellation token or compiler fingerprint is faked.

Writers use 2,048 preallocated atomic slots and one nonblocking CLOEXEC eventfd.
They do not block or call a test callback while the engine holds a catalog guard.
Loss, overflow or a publication hole cannot become accepted evidence. The
controller waits outside runtime locks. A finished-before-control race is
inconclusive, never a substitute witness or an automatic replay.

Events are post-operation observations. The engine may observe a flag before the
controller records its store returning; the verifier does not invent an order
between those concurrent observations. It requires durable intent before the
engine's explicit observation and verifies the flag-store event independently.
Instrumentation can change timing and does not establish production latency.

All three native integration fixtures remain ignored by default and require an
explicit finite fixture invocation. Four recorder/verifier units and the three
explicit fixtures are the seven new tests. A Clippy-only error-handler refactor
was qualified again in fresh namespaces after the earlier successful fixtures
closed. No failed/uncertain operation or prior job was replayed; budgets and
identity restrictions remained unchanged.

## Local results and resources

**204 distinct Rust tests pass**, including the seven new cases and the relevant
L1/host/budget/grammar/delivery/cancellation regressions. Production Clippy with
`-D warnings` and changed-file formatting pass in the private Rust 1.99.1 default
profile: opt-level 0, debuginfo 0, existing verified graph and stable output paths.
This is not standard Cargo/staticlib/release, all-targets or CI qualification.
Inherited recursive formatting differences remain outside this change.

The rebuilt rlib and explicit own host pass **224 socket controls**. The ordinary
daemon remains its prior qualified binary. All three socket fixture runtimes
exit zero and their work directory/socket is removed. Native control fixtures
close their workers, eventfds and own catalog roots. Two small unit-utility files
(16,935 bytes) are retained locally; no cache/evidence pruning occurred.

The cumulative window closed at **114.542 / 180 seconds**, including failed
Clippy and fixture closure. Initial free space: 5,927,014,400 bytes. Sampled peak
growth: 233,816,064 bytes, below 512 MiB. Free space at closure: 5,925,629,952 bytes.
The 5.5 GiB initial build floor, final floor and reserve were preserved. All 704
protected hashes match. There were no host permission changes, new credentials,
DB, multiUID transition, SDK rebuild, normal-daemon replacement or wire activation.

## Remaining product boundary

The runtime still needs a typed cancellation acknowledgement tied to the actual
owned job's durable intent, plus recovery/settlement tests, before certifying
Ended. A trace event, cancellation bit, SIGKILL status or error string cannot
grant that acknowledgement. Conservative Interrupted remains inspectable and is
not replayed automatically.

Full HLD/RLS needs resumable frame/continuation state and a safe point outside
catalog/global locks, preserving aliases, Job budget, authority and pins on
resume. Stopping the daemon is not an implementation. Controlled/DELAY cleanup,
commitment processing and full JOBCTL semantics also remain unqualified. See
[IBM HLDJOB](https://www.ibm.com/docs/en/i/7.5.0?topic=h-hold-job) and
[IBM ENDJOB](https://www.ibm.com/docs/en/i/7.5.0?topic=e-end-job).

Normal wire and bare batch direct CL stay closed. New PostgreSQL, multiUID,
global Cargo, CI, merge and deployment are not included. The execution window
is closed; unused time is not a new independent authorization. See the
[machine-readable evidence](cl-engine-control-e2-20261031.json).
