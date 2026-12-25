# Authenticated completion of literal Request CALL — 2026-10-30

A reviewed Resource producer can now obtain a service Response from the actual
literal Request adapter. Its real borrowed Session supplies the caller metadata
and execution-time budget. This remains an explicit candidate API inside a
reviewed entry; normal wire CALL/PARM admission is closed and the installed
normal runtime was not replaced.

## Behavior and authority

The caller boundary verifies cancellation, catalog state, kernel guard, native
caller credentials, live writer, CALL command authority, captured batch definitions
and catalog identity before parsing client parameters. The real Context then
verifies its existing manager-bound Job. Nothing creates a Session clone, another
Job/SQL facade, client variable storage or an independent quota.

Execution inherits the real interactive/batch CALL elapsed-time policy and any
shorter enclosing deadline. A second live caller check runs before acceptance,
while that deadline is still bound. The completion metadata must identify the
same Job/profile/UID/library context as at entry. A failed authentication boundary
returns no fabricated SessionInfo. Prepared-input failures on a still-valid caller
can carry its real SessionInfo, but mark the original shared invocation rejected;
a producer catching that failure cannot accept scalar99 or copyout.

The literal subset retains explicit INT2/INT4 width and private constant cells.
Client references, including existing producer variable names, remain invalid.
Calls/work/depth use the existing Context counters, and selected program/OBJID,
command authority and cancellation remain checked at engine checkpoints.

## CPF policy and limits

The ordinary CALL response conversion is now one shared function with unchanged
policy: success is CPF0000, a carried typed program Escape preserves its exact
code, and other implementation failures remain CPF0001. Diagnostic text cannot
forge an escape ID. No error-string matching invents CPF2204 or another message.

IBM documents an escape message as an abnormal completion reported to the caller,
which may handle it: [escape and notify messages](https://www.ibm.com/docs/en/i/7.4.0?topic=program-escape-notify-messages).
This candidate preserves the existing Linux/400 status boundary; it does not
implement IBM i's complete call-message queues, escape percolation or control
boundaries. General dynamic-template MONMSG/MSGTYPE(*ESCAPE), detailed typed CPF
mapping and cross-frame handling are not claimed by this change.

## Qualification

Eight new tests cover the real completion lifecycle (six) and shared CPF conversion
(two). The meaningful red ran the six lifecycle tests before the boundary existed:
three failed because caller metadata was absent and alias parsing preceded
cancellation; three existing negative properties already held. All six then passed.

272 distinct Rust tests passed:259 selected core cases plus13 additional CALL/wire
regressions. One unchanged data-only CLI preparation helper remains ignored:
`compiler::service::resources::tests::prepare_resource_cli_sources`. The previous
cases were repeated as regressions and overlapping runs counted once. Production
Clippy with `-D warnings`, touched Rust formatting and Python syntax passed.

The owned no-database socket fixture passed189 controls in2.538s including cleanup.
Five new completion observations prove INT2/INT4 success and rejected client
references, wrong protocol and wrong command. Every envelope identifies its exact
actual client Job and kernel UID; failures contain no tables and cannot accept
caught output. The previous normal-wire rejection vectors, admission/revocation,
alias, quota and undeclared-SQL cases remain included. All three runtime exits were0,
interactive Jobs closed durably and the fixture namespace was removed.

Cancellation, expired parent deadline and an actual disconnected Unix peer are
negative unit integrations on the real Context and cooperative cancellation code;
no new wire endpoint or scheduler ENDJOB-in-flight acceptance is claimed. Finished
Jobs and changed peer identity cannot reenter or fabricate a response. Program,
CALL and SNDPGMMSG authority exclusions remain negative integrations.

Profile remains private Rust1.99.1/default/opt0/debug0, existing dependency graph,
root embed-bitcode=no without LTO. Every build rechecked the5.5GiB initial floor.
The cumulative block, including red, took81.497s; measured peak231,882,752 bytes
(221.1MiB) stayed below the unchanged512MiB/300s guard. Stable candidate rlib/host,
core test and Clippy paths were reused. No extra binary cohort or full bundle was
created. Original693 protected inputs, baseline, SDK and original CL-only tools
were retained; no pruning, database, credential or permission change occurred.

## Remaining ingress gate

Bind the ordinary authenticated connection to the retained Job/capability and
qualify direct response delivery before opening PARM. It must preserve explicit
admission and the exact caller scope without a reviewed fixture wrapper, and
cover authority revocation and cancellation during execution/final delivery.
This candidate does not enable that dispatcher path. Standard Cargo/staticlib,
new-core PostgreSQL, release/optional-backend and remote CI qualification remain
separate. No merge or deployment was performed.

See [literal adapter](cl-wire-adapter-20261030.md) and
[actual CL-only lifecycle](cl-only-carrier-20261030.md).
