# Pure typed-text fixture: compiled body, unsupported Resource carrier — 2026-10-30

**Later result:** an explicit CL-only capability and real no-SQL loan are now
[qualified separately](cl-only-carrier-20261030.md). The empty capability profile
below remains rejected. This document records the e8598f4 diagnostic, not the
current lifecycle implementation.

The intended pure-message fixture is implemented and linked against the actual
qualified private core graph, including `Context.call_cl_invocation`. Its35,559,616B
binary embeds the exact source file, verified byte-for-byte. It has no database
configuration selector. **The Resource entry has not executed successfully.**

## Concrete contract blocker

Constructing its registry with `Requirements { sql: false, display: None }` fails
at the existing public validation gate: `At least one explicit resource capability
required`. This happens before metadata publication, admission or entry execution.
The existing lifecycle also unconditionally retains a parked SQL facade and calls
`borrow_resource_sql`; merely relaxing metadata validation would still fail without
a physical caller SQL job. No dummy Driver, SQL Session, display or native approval
was supplied to disguise this dependency. This is an implementation/contract gap,
not a permission denial or pending human approval for pure tests.

The [fixture source](../../scripts/test/fixtures/cljob2_text_host.rs) compiles real
frame/INT2/INT4 alias/literal/caught-rejection paths, bounded numeric modes and
pure targets. Compilation is not successful caller execution. The source preserves
the existing empty-capability rejection and cannot publish that registry today.

## Verified supported behavior and rejection

The [boundary runner](../../scripts/test/test_cljob2_no_sql_boundary.py) passed
36 controls in0.2588s including closure. Actual authenticated closed CLJOB1 messages
execute without SQL and retain the same Job and program identity. Pure CLJOB2
source publishes its explicit format without DB. Seven wire vectors reject at
the existing validation boundary, preserving bytes, OBJID, format, grants and Job;
the closed pure CALL remains usable afterward. The fixture construction fails
without adding an object to its private namespace.

The initial runner incorrectly expected invalid `DSPMODE(*YES)` to reach the
Resource-frame gate. It actually rejects earlier at the display-mode validator.
That expectation was corrected, retaining both failure and final evidence; no
runtime gate was changed. Repeated runs are not summed as separate coverage.
The final own Job closed durably, runtime exited0, its socket retired and owned
fixture was removed. No database, credential, Docker, host-security or normal
daemon change occurred. Wire PARM stays closed.

## Build stop and preserved work

Initial candidate rlib/host compilation succeeded in the private Rust1.99.1,
default/opt0/debug0 e2 graph with historical package-env0.1.0. It is not normal
Cargo, release, standard staticlib/package or CI qualification. Core production
sources match the previous21613e6/187-test qualification; those187 tests were not
rerun or added to the36 boundary controls.

A later schema sketch introduced an explicit CL-only capability, preserving the
empty-profile rejection and old omitted-false encoding. Its rebuild was stopped
by the existing512MiB cumulative-growth guard. Sampled peak563,421,184B (537.3MiB)
exceeded the threshold by26,550,272B between samples; execution was terminated.
Do not describe that attempt as staying below512MiB or completing qualification.
Total build execution31.643s; no retry, new budget session or threshold reduction.

The unqualified schema sketch (including incidental formatting changes) is
preserved as a private patch; all its tracked source changes were restored.
The interrupted candidate rlib is unqualified and must not be linked. Its retained
archive/object staging explains why reusing an output path alone did not prevent
temporary duplication. A read-only inventory records21 regular files,388,501,504B
allocated, in the private candidate output directory. No outputs were deleted.
Only historical rustc zombies were visible, with no active named compiler; file
use by other UIDs was not inspected or claimed. Final free space about5.53GiB.
All693 protected files and pinned current products/SDK/guard were rehashed intact.

## Minimum next implementation

A real CL-only carrier needs explicit catalog capability, exact provider admission
and a resource loan bound to the authenticated Owner/Job identity. It must have no
SQL Driver/Session, reject SQL/display operations, retain authority/cancellation
and the same invocation quota, and refuse mixed SQL graphs or implicit upgrades.
Existing SQL/display profiles and empty-profile rejection must remain unchanged.
Lifecycle/teardown tests must precede a new positive pure-host qualification.
The design and unqualified schema sketch are recoverable privately; no activation
or further PG approval is implied. Capacity planning must include retained rlib,
object staging and temporary archive before another build; no cleanup is approved.

[Machine result](cl-no-sql-fixture-20261030.json) ·
[Previously qualified typed API](cl-typed-invocation-20261030.md).
