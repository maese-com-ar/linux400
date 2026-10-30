# Actual CL-only Resource loan without SQL — 2026-10-30

An explicitly reviewed Rust provider can now declare `Requirements { cl: true,
sql: false, display: None }` and execute a typed CL call on its actual authenticated
Job without constructing a SQL Driver, SQL Session or display. Empty capability
profiles remain invalid. Native registration, full contract/OBJID checks and
administrative admission remain required. Direct CLJOB2 wire CALL/PARM is closed;
the ordinary daemon binary and its reviewed set were not replaced or activated.

## Product behavior

The lifecycle chooses the new loan only when there is no database or parked SQL
and the entire admitted graph consists of explicit CL-only Rust registrations.
A hidden SQL import still requires the real caller SQL port and fails before entry
without it. Existing SQL graphs retain the same physical Box and parked facade.
A bound CL-only Job cannot acquire an implicit SQL facade or adopt a new database.

The private access object holds the real Owner, manager-minted resource identity
and borrowed live CL authorization. It uses no placeholder Driver or SQL state.
SQL, transactions, records, cursors and display operations reject; caught rejection
cannot accept output. Calls and local CL execution share the original invocation
work/calls/depth counters. Selected program/command authority, bytes and OBJID
checks remain live at engine checkpoints. An unwind closes the capability against
later execution; teardown never manufactures SQL or retries a callback.

Old serialized requirements omit `cl` when false and deserialize missing `cl` as
false; the exact old SQL/display encoding is tested unchanged. Rust source literals
now explicitly initialize the field. Existing native/SQL constructors use false.
New true-capability metadata requires the upgraded core; it is not offered as an
old-runtime-compatible profile. Native image, display-only and general context
changes without SQL remain outside this new Rust-only path.

Sources: [access object](../../libl400/src/service/activation/binder/imports/resources/host/cl_only.rs),
[lifecycle](../../libl400/src/service/activation/binder/imports/resources/host/lifecycle.rs),
[real Job tests](../../libl400/src/service/activation/binder/imports/resources/host/tests/shared_data/cl_only.rs).

## Qualification and actual consumer

**235 core tests PASS**,236 registered. The one unchanged ignored item is
`compiler::service::resources::tests::prepare_resource_cli_sources`, an explicit
data-only CLI-fixture preparation helper. The previous187 passed cases are all
included; totals are not added across repeated runs. Ten new cases cover empty
profile/legacy encoding, actual no-database alias/literal calls, caught syntax and
foreign frame, original SQL-required behavior, undeclared SQL, shared quotas,
program/command authority, unwind, a SQL import hidden under a CL-only root, and
empty registration. The last hypothesis was already rejected by Binder validation;
its negative regression required no additional product change.

The meaningful RED kept the old mandatory SQL borrow: five failures, three passes,
including the actual `Caller has no configured SQL job session` boundary. An
initial fixture REPLACE mistake and a Clippy style error were corrected with their
failed evidence retained. Production Clippy with `-D warnings`, rustfmt, Python
AST and diff checks PASS. Test compilation and production metadata use actual core
and dependency types; no substitute Owner, Job, SQL or manager was introduced.

The [separate fixed host](../../scripts/test/fixtures/cl_only_host.rs) and
[socket runner](../../scripts/test/test_cl_only_runtime.py) passed **120 controls
in1.7892s INCLUDING closure**. Three own processes exited0; each own Job closed
durably, sockets retired and the owned namespace was removed. No SQL database,
credential, Docker image or host-security configuration was involved.

The ordinary unchanged daemon first publishes CL source and proves all seven
wire rejection forms. A separate current-core host publishes metadata without
configuring a provider, then restarts with the actual published service OBJID;
no guessed ID or metadata-derived native approval. Wrong contract and absent or
revoked admission reject. Actual entries check INT2/INT4 shared aliases and literal
temporaries, incoming counts0/3, exact return/copyout, same Job and sequential
messages. Fresh failures cover foreign frame, width, duplicate fields, unknown
variable,128-visit ceiling, quoted/untyped numbers and undeclared SQL. Prior alias
writes remain visible in the caller frame, but caught failures cannot accept99
as output. A bound peer's direct SQL request also fails without creating a facade.

## Capacity diagnosis and legitimate output reduction

The512MiB guard measures cumulative **filesystem available-byte growth**, via
`statvfs`, not process RAM. The stopped earlier session retained210,006,016B of
products,142,790,656B of object files and35,704,832B of metadata. Its peak exceeded
the post-stop inventory by174,919,680B, consistent with another archive-sized
copy; this is an inference, not a captured peak filename. Old residue and the
stopped ledger remain unchanged and the old uncertain rlib was never reused.

ELF section inspection found61,010,104B of embedded LLVM bitcode in the old root
objects. For this non-LTO profile, explicit `-C embed-bitcode=no` retains native
code and avoids that duplicate representation; this is the documented
[rustc/Cargo option](https://doc.rust-lang.org/rustc/codegen-options/#embed-bitcode).
No test, feature, assertion, dependency, fingerprint or security check was removed.
Root optimization/debug settings, default codegen units and the dependency graph
stay the same. This is still the private Rust1.99.1/default/opt0/debug0 e2 graph,
with historical package-env0.1.0, not standard Cargo/root-default/release.

The new rlib is113,878,690B. Archive inspection verifies19 ELF members,17,430,456B
of native text and **zero `.llvmbc` sections**; the actual linked consumer executed.
The complete block's measured peak is284,934,144B (271.7MiB), with the original
512MiB hard ceiling,300s execution allowance,2GiB reserve and5GiB final floor.
A proactive480MiB stop and10ms sampling strengthen the previous guard. No
expansion or pruning was applied. The old experimental patch remains archived,
unapplied; only the separately implemented and qualified series is integrated.
All693 protected files plus current normal products, SDK and guard were rehashed.

Final free space is about5.38GiB: above the5GiB completion floor but below the
5.5GiB minimum for a new build session. No further heavy compilation is started.
Future planning must include retained outputs and archive/object staging; this
result does not authorize cleanup or lowering the next session's initial gate.

## Remaining scope

This qualifies the separate linked Rust CL-only caller, not direct interactive
wire PARM, arbitrary native providers, C/COBOL/RPG no-SQL image execution, SQL/display
or current-library changes in a bound CL-only Job. The normal daemon remains the
previous qualified binary. Standard Cargo/staticlib/package, new-core real PG,
optional native suites, CI, installed/multiUID/kernel/crash qualification remain
separate. Existing native consumers still require `.a`; this rlib result cannot
replace it. No PG approval was reused, and no merge or deploy occurred.

[Machine receipt](cl-only-carrier-20261030.json) ·
[Prior blocked diagnostic, now superseded for this explicit capability](cl-no-sql-fixture-20261030.md).
