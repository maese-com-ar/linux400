# CLJOB2 PostgreSQL acceptance preparation history — 2026-10-30

**Later result:** the exact recipe was specifically authorized and completed once,
60 controls PASS in94.7071s including closure. See the
[final result](cljob2-pg-result-20261030.md). The preparation text below records
the earlier pre-execution state; it is not the current authorization status.

An explicit own linked Rust fixture now uses the public reviewed-provider API and
`Context.call_cl_with` from the qualified Cargo rlib. It is a separate executable;
the normal runtime still configures no such provider. Neither metadata, object
IDs nor fixture flags manufacture native image Approval. Existing authenticated
publication, full-contract checks, administrative admission and per-call authority
remain required. Direct CLJOB2 wire PARM remains closed.

The fixed producer supports only modes0–4 and counts0–3. It creates its typed frame
from the actual Resource Context, passes either shared references or private INT4
temporaries, and copies out only after success. Its negative modes request a foreign
frame, explicit wrong width or the unchanged128-visit engine ceiling. No arbitrary
target, source, SQL, code path or address comes from the request. The source is
[scripts/test/fixtures/cljob2_pg_host.rs](../../scripts/test/fixtures/cljob2_pg_host.rs).

## Verified without database or credentials

36 actual daemon preflight controls PASS in0.4523s. They cover exclusive metadata
construction, authenticated CLJOB2 and SRVRES3/application publication, seven wire
PARM vectors, unchanged bytes/OBJID/format/flat and structured authority, stable
caller Job, rejection without administrative admission, wrong full contract,
explicit admission and the subsequent no-configured-SQL boundary. The actual error
was `Caller has no configured SQL job session`; teardown attempted no states or
images. This does not claim that the new producer executed successfully with SQL.

Two daemon processes exit0, both own Jobs close durably, sockets retire and fixture
is removed. The final run strengthens snapshot assertions; repeated runs are the
same36-case set, not72. The standalone host links the actual Cargo-produced rlib
`0bdcbfa…`, with matching existing clap/libc/serde_json. No core/dependency rebuild,
new SDK copy or native image load. Compilation/preflight peak43,319,296B stayed
under512MiB, with2GiB reserve and about5.89GiB free afterward.

## Exact proposed live window

Recipe SHA256:
`ba239c9115093d84b8a052e5683d51035775fdcc6c29c9d44a1e6afe586eef71`.
It is PROPOSED, not approved or executed. Earlier G06 approval/run remains consumed
and is not reused. The recoverable private manifest and runner are referenced in
the checkpoint evidence; [machine summary](cljob2-pg-acceptance-20261030.json).

The recipe pins800 source inputs,693 protected files and current products/SDK/guard.
The fixture-host SHA256 is
`91c19c5cbac55ecec04cb40b465c5d1391b658cee00365b8f9a6540b0167628c`;
the unchanged normal daemon is `bdfadc4…`. An offline validator checks phase order,
product/source pins, capacity, closed no-DB preflight and six negative cases without
importing/executing the live runner or creating a password.

Proposed duration12 minutes INCLUDING cleanup: work stops at600s, preserving120s
for close/readback; source/admission preflight90s, PG probe180s. No compilation is
inside that window. Minimum initial workspace5.625GiB and private tmp1GiB; image
phase growth1.75GiB, fixture additional768MiB, total2.5GiB, reserve2GiB and stop3GiB;
final workspace must recover to at least5GiB. PostgreSQL18.6 is pinned to the existing
official image digest. Proposed container limits: network none, one CPU,512MiB,
256 PIDs and128MiB PG tmpfs, private Unix socket. Only that future approved run
creates its synthetic ephemeral SCRAM credential after preflight/image acquisition.

The sequence publishes sources and exact service/application metadata in a new
owned namespace, then proves administrative admission/no-DB rejection before PG
acquisition. After cold start with PG it re-admits the exact object/contract. A
zero-iteration native call binds the actual retained Resource facade before any
data command can select a legacy path. Two Jobs then check reference/count3 and
literal/count3, exact decimal changes, caller copyout, cursor position, transaction
isolation and explicit caller rollback/commit. Zero iterations send no UPDATE.
Fresh negative Jobs cover foreign frame, width,128-visit ceiling and revoked
admission without accepted output/data updates. Failures are not retried on the
same Job or repaired by a new SQL context.

Only the newly owned Jobs/daemons, nonce-owned container/tmpfs, new fixture/secret
files and exact newly acquired unshared idle image may be removed. No force on
image, prune, cache deletion, permission/configuration change or another PG window.
All pins/capacity are read back. Real SQL effects, new caller copyout and transaction
acceptance remain PENDING specific approval/execution. Existing177 core tests cover
authority/alias/work/calls/depth; live metadata publication keeps its original
work1e6/calls4096/depth8 defaults. Live128-visit checks are not claimed as new PG
coverage of every quota. This is not complete G06/F09, multiUID, crash, migration,
installed-system or CI acceptance.

## Cargo output diagnosis

| Consumer | Required output | Qualification |
| --- | --- | --- |
| Rust library, daemon and own Rust fixture | rlib | Existing rlib-only dev/root debug0 qualification |
| Native C/CL/COBOL links | libl400.a | Required archive; not regenerated here |
| Userspace packaging/image | archive and binaries | Standard build still required |

`libl400/Cargo.toml` retains both staticlib/rlib. The userspace builder first runs
normal `cargo build --workspace --exclude l400-ebpf --lib --bins` (line151) and
requires `libl400.a` at copy time (line227). The current archive520,714,294B remains
unchanged; current Cargo rlib113,813,694B is a separate output. A comparable cached
debug2 dual-output pair totals767,597,680B before transients, above512MiB. No full
standard build or packaging PASS is inferred from rlib-only success or archive
existence. No manifest/fingerprint edits or limit expansion were used.
