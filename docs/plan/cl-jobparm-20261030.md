# CLJOB2 typed parameters on the authenticated Resource caller — 2026-10-30

Explicit `CRTCLPGM ... L400CTX(*JOBPARM)` now publishes a CLJOB2 object with a
`L400CLJOB2` source header. Its decoder validates the entire bounded source and
requires at least one declared parameter. INT2/INT4, exact arity/width and typed
arguments use the existing dynamic engine; unsupported types, expressions and
statements remain rejected. `L400CTX(*JOB)` retains the closed CLJOB1 contract.
Failed replacement preserves bytes, OBJID, grants and the toolchain record.

A reviewed Resource producer calls `Context.call_cl_with(reference, frame, args)`
with the mutable frame obtained from its actual Context. Selection/capture keeps
the canonical library/program, bytes, OBJID, catalog and authenticated authority
loan. The same Job identity, work/calls/depth budget, database Box, Session facade
and transaction/cursor are retained. Program/CALL authority is checked at each
checkpoint; SQL and messages also retain their command checks. No second SQL
context, Session clone, quota pool, implicit transaction cleanup or native/ELF
fallback is added.

Wire `CALL ... PARM(...)` remains closed, including CLJOB2 with no supplied
arguments. Publication is not native admission. A wire request has no caller CL
frame; no variable name or address is invented as caller storage. The new API is
for an already reviewed Resource producer, not arbitrary client code. DSPPGM
identifies CLJOB2 and its Resource-only boundary, including after cold reopen.

## Local qualification

177 distinct core tests PASS, including13 new registered tests: three artifact
codec cases and ten actual authenticated Resource-consumer cases. Vectors cover
INT2/4 references and literal temporaries; shared aliases; zero/three iterations
from incoming caller values; arity/type/unknown/foreign-frame rejection; actual
work/calls/depth limits; overflow; command/program authority; changed OBJID or
revoked grants after SQL; retained database/cursor/transaction; and failed source
replacement. Error-catching producers cannot accept output after rejection;
prior authorized alias writes are preserved, with no replay or implicit rollback.
Only the physical SQL driver is synthetic in these tests.

The initial publication test failed against the existing mode validator, then
passed with the explicit format. Intermediate fixture string modes were correctly
rejected by the native scalar contract and were replaced with canonical numeric
fixture modes. Compile/test failures remain in the private evidence.

The core test and strict production Clippy qualification uses the existing private
Rust1.99.1/default/opt0/debug0 graph, with its historical package-env0.1.0. This is
not normal Cargo/root-default/release or a full RPG/TUI/all-targets test result.
After an added test-only incoming-value case, production sources remained unchanged;
Cargo's actual rustc dep-info excludes that cfg(test) file.

The new daemon links the actual Cargo-produced rlib below, matching clap/libc and
manifest package0.2.0. It passed45 no-DB controls: the previous37 plus eight CLJOB2
publication/gate/cold-reopen checks. Two processes exit0, durable Job closure and
owned fixture/socket removal verified. These do not execute parameterized Resource
programs against real PostgreSQL or accept an installed system.

## Legitimate rlib-only Cargo selection

The documented stable [Cargo override](https://doc.rust-lang.org/cargo/commands/cargo-rustc.html#compilation-options)
was exercised without changing manifests, lockfiles or fingerprints:

```sh
cargo rustc --manifest-path cl_compiler/Cargo.toml -p l400 --lib   --crate-type rlib --profile dev --locked --offline   -- -C debuginfo=0 -C strip=debuginfo -D warnings
```

PASS15.097s; sampled peak174,764,032B (166.7MiB), rlib113,813,694B. The root rlib
alias and dependency artifact are the same inode; no staticlib was emitted. Root
codegen has the explicit debug0/strip override; dependencies retain ordinary
dev/debug2. Existing native archive and protected products are preserved.
`staticlib` stays in the manifest because C frontends and userspace packaging
require it. This Rust-consumer selection does not qualify the standard dual-output
build, full Cargo tests, release, C archive or packaging.

Cargo reported jobserver-FD warnings from the scoped subprocess wrapper, including
cached dependency diagnostics; this is not a zero-warning global Cargo result.
A future wrapper uses standard exec handoff, with the same admission checks, to
retain Cargo's inherited descriptors. An owned-pipe regression shows the previous
handoff failing and exec succeeding; no other-process descriptors were inspected.
No pointless rebuild or cached-warning deletion was performed.

The [machine receipt](cl-jobparm-20261030.json) records hashes and measured budgets.
In the no-PG build/qualification phase, peak259,391,488B remained below512MiB, execution164.856s below
300s, final free space about5.93GiB;2GiB reserve and existing guards unchanged.
693 protected files, baseline and SDK verified. No manual pruning or new full
bundle. Code/evidence are retained independently; PR17 remains draft.

## Live database boundary and next work

The approved [G06 run](g06-final-20261030.md) passed40 checks in70.233s including
cleanup on source45e88dd/runtime91cd7f. It predates CLJOB2 and this Cargo graph;
no new PG window was opened. Wire parameters, other parameter types, nested CALL,
dynamic SQL/message operands and general status/CPF handling remain gated.
Full G06/F09, Cargo quality/packaging, remote CI and installed acceptance remain
separate. No merge, deploy, credentials change or quota expansion.
