# Literal Request adapter on the real CL-only Job — 2026-10-30

The core now prepares an actual service `Request` for explicit integer literal
CALL parameters and executes it through the real Resource Context, its CL-only
Job and its existing authority and call/work/depth budgets. This is an API used
by an explicitly reviewed test producer. The normal dispatcher does not call it;
normal CLJOB2 wire PARM admission remains closed.

`InteractiveCall` retains explicit INT2/INT4 width and signed values. Requests
require the current protocol and CALL command, and the sum of argument bytes and
separators is bounded at 65,536 before allocation of the joined parser input.
Missing/empty parameters, client variable references, implicit numeric/string
casts and unsupported grammar reject. Constants receive temporary cells in a
private frame minted by the actual Context; they neither resolve client names
against a producer frame nor copy changed constants back into that frame.

The adapter calls the existing authorized CL path. It does not create another
Job, SQL port or independent budget. Program and command authority/OBJID checks
remain live. A caught preparation or execution rejection marks the original
invocation rejected, preventing the producer from accepting scalar99 or copyout.
The earlier typed caller-frame API and SQL/display capability gates are retained.

## Evidence

245 relevant core tests passed (246 registered). The one unchanged ignored item
is `compiler::service::resources::tests::prepare_resource_cli_sources`, the
explicit data-only CLI fixture helper. This includes the previous235 cases and
ten new parser, transport and real Context tests. Nine additional wire regressions
bring the distinct executed PASS total to254; overlapping runs are counted once.
Production Clippy with `-D warnings`, touched Rust formatting and Python syntax
passed.

The separate owned no-database socket fixture passed152 controls in2.234s,
including cleanup, with three runtime exits0, durable Job closure and removal of
its namespace. Twenty-one actual entry observations include the prior aliases,
constant widths and quota/SQL-denial cases. New modes12/13 prepare actual Requests
and execute INT4/INT2 literals while preserving the producer cell. Modes14–18
reject client references, quoted/raw numbers, wrong protocol and wrong command;
caught errors cannot accept output. Administrative provider admission and revocation
use the actual published OBJID. The ordinary runtime's seven wire rejection vectors
remain part of the same fixture.

This is a private Rust1.99.1/default/opt0/debug0 dependency graph with root LLVM
bitcode omitted and no LTO, matching the preceding CL-only qualification. Core
test output and production Clippy metadata reuse stable paths; only one new
candidate rlib/host cohort is retained. The measured whole-block growth peak was
207,814,656 bytes (198.2MiB), execution56.596s within the unchanged512MiB/300s
limits. Initial minimum5.5GiB and final minimum5GiB remained enforced. The original
693 protected inputs, other baseline tools, SDK and previously qualified normal
and CL-only binaries remained intact.

## Remaining acceptance

Normal ingress still needs a real authenticated caller lifecycle, final
Response/CPF mapping, admission and negative interaction qualification before
opening wire PARM. This fixture uses a reviewed producer adapter; it does not
qualify those missing dispatcher pieces. There was no normal daemon replacement,
new PostgreSQL/credential run, standard Cargo/staticlib, release/optional backend
or remote CI qualification. Earlier PostgreSQL evidence retains its earlier pins.
No merge or deployment was performed.

See [typed invocation](cl-typed-invocation-20261030.md) and
[CL-only lifecycle](cl-only-carrier-20261030.md) for the underlying contracts.
