> Subsequent checkpoint: [real wire ACK loss and stalled driver](postgres-wire-faults-20261112.md) qualifies two previously missing cases. This document retains its original source/result scope.

# PostgreSQL Database→Job: Original authority and local close — 2026-11-12

## Verified checkpoint

Qualified Rust **43244441699bdc1f49c63aa353c7e7cc0b710454** on this Codex Cloud:
**526 distinct tests PASS =28 real PostgreSQL cases +498 affected regressions**.
Actual Cargo check/default-feature lib, strict production Clippy (`-- -D warnings`),
and `cargo fmt -p l400 -- --check` passed. Independent static review gave scoped
LGTM on this exact source, no P1/P2 outstanding. No all-target/release/daemon,
remote CI, native BDB, SQL-global cleanup or G05/A05 acceptance is implied.

[Compact receipt](postgres-original-lifetime-20261112.json). Full commands,
source/binary hashes, selected names, original failures and immutable phase
receipts are in the locally verified source/evidence packet named below.
Earlier461/82 PASS are not counted or transferred to this code.

## Product change and compatibility

Service::with_database captures the genuine Original before configuration,
connection and catalog phases. Authenticated Session issues opaque DataAuthority
before Engine admission; UID/job labels, paths, epochs or stored observations
cannot mint it. Database Arc, Job and JobConnection keep genuine capabilities
through their own actual resource destruction. Stable authenticated context and
root/lock identities are rechecked; foreign Original/context and closed owners
reject new phases. This is not atomicity against external filesystem/SQL actors.

Finite administration borrowers check before/after the real mutex wait and each
SQL phase, retain owned query results and never expose raw Client/Transaction.
Per-Job terminal health also closes administrative admission; one failed Job does
not globally revoke the Database or other Jobs. Known server rejection23505 stays
recoverable. A post-effect rejection remains uncertain and is not replayed.

JobConnection owns one physical job client/driver/runtime. Its internal Arc is a
handle to that same client, not reconnection or a second legacy SQL context. The
existing shared administration connection remains distinct. Explicit Job::close
and JobSession::close retain first cancellation/driver/join outcomes and await
local driver completion. A timed-out handle remains owned; no detached success.
Session::close_database propagates the native error and retains a failed Box;
serve_connection combines close and request errors before recording its result.
Drop only performs fallback local teardown, never a success receipt, role cleanup,
namespace retirement, SQL replay or explicit Job COMMIT/ROLLBACK.

Existing administrative postgres::Transaction rollback-on-drop still performs IO;
its real backend PID was observed idle, xact_start NULL and last query ROLLBACK.
This is separate from Job transaction outcome and caller delivery. Do not describe
all product Drop paths as IO-free or this as global controlled cleanup.

Compatibility boundaries: public Database::from_config_file/open_job remain
explicit standalone-only APIs outside runtime scope. They cannot be adopted by a
bound Session or used to replace rejected Original admission. Internal Engine
admission now takes authentic DataAuthority. Authority routing is fallible:
postgres::commands::manages_authority returns Result<bool>; internal JobSession/
routes_command callers must propagate Err. Only Ok(false), a confirmed absence or
non-managed type, permits legacy fallback. Never replace Err with false. Example:
`if manages_authority(&job, raw)? { /* selected provider */ }`.
Public Job::close returns Result<()> for local driver completion, not backend/TX
or delivery attestation. Offline RawConfig and unseen external Rust clients were
not qualified; do not restore raw escapes to claim compatibility.

## Real fixture and exact coverage

Official `docker.io/library/postgres:18.6-trixie`, immutable reference:
`docker.io/library/postgres@sha256:e3d24f6906d0760bf4da0dae872415391ededefad23fd471c47dc53b0ddf3c42`.
Image ID `sha256:8bca9649e52d948114ccc8164b55b7ab26b64e729893e420114bb5c87bf7c7cc`;
executed PostgreSQL18.6 Debian18.6-1.pgdg13+2, amd64. Official image library source
was verified. Upstream18.7 was released on this date but its official18.7-trixie
manifest was unavailable when checked;18.6 is the dated fixture exception, not a
claim of latest upstream or18.7 acceptance. See docs/DEPENDENCIES.md.

Owned container `l4-original-340ae0bcbc50` (7e8dbc882771…): network none, no ports,
readonly rootfs, cap-drop ALL, no-new-privileges, existing image UID999,
1.5GiB memory/2CPU/128PIDs, tmpfs-only data/config/socket/work. No user mounts,
persistent volumes, privileged mode, host services or accounts. Synthetic SCRAM
secrets stayed in private fixture files/memory, never exported to logs/source.
Rust test binary ran inside that container against its private Unix socket.

| Case | Actual evidence |
| --- | --- |
| Live producer and escaped resources | Real Service→Session→Engine→Job marker; Database Arc/Job retain original flock after owner loss, until destruction. |
| Rejected admission | Closed constructor before missing config read; standalone/foreign Engine admission; foreign TLS/context; substituted root/lock. |
| Cancellation and concurrency | Before query/admin; actual pg_sleep active observed before cancellation; real held administration mutex, owner closed before acquisition completed. |
| Partial effects | Real member insertion followed by revocation; constructor leaves an actually created role; no retry/delete/adoption by product. |
| Driver failure and close | Only identified owned backend terminated; exact57P01 native close cause preserved through Job and Session, second close still errors; unrelated new Job works. |
| Active transaction | Separate committed baseline and pending insert; explicit close and fallback Drop do not commit it; PostgreSQL disconnect rollback observed separately. |
| Local close vs backend | Local driver outcome and actual PID disappearance are separate assertions, not one inferred receipt. |
| Caller acceptance and unwind | Actual COMMIT result internally received, owner revoked before caller return: error although observer sees commit; caught result-boundary unwind poisons reuse. Unwind is not abort containment. |
| Legacy authority routing | Terminal SQL Job cannot mutate an actually writable homonymous filesystem *FILE; contents/authority unchanged. Healthy confirmed absence still reaches legacy handler. |

The COMMIT case is **not true wire acknowledgement loss**. Forced driver collection
and cancellation timeout branches were reviewed but not exercised against a real
stalled driver. Do not claim those scenarios accepted. No continuous-integrity,
external-effects, complete Session/Database quiescence, role/namespace disposal,
recovery, multiUID or panic=abort acceptance. RetainOnly, NotRecorded/NotAttested
and closed Ended/retirement/wire/controlled-cleanup gates remain.

## Evidence, resources and cleanup

Final measured phase times sum to **172.09s**; all measured Cargo/SQL attempts sum
to **978.36s**. These are accumulated command times, not a continuous wall window.
Prior accounts and uncertain4bb1f7e were never reopened or interpreted as closed.
Profile: installed Rust1.99.1, Cargo.lock unchanged, jobs1/debug0/incremental0,
default l400 library features, sled. Minimum observed free26,777,210,880B, peak
cgroup memory6,179,344,384B, max observed target625,176,576B. Sampling/watchdogs
are operational controls, not a claimed strict resource quota.

Preserved failures include red1PASS/8FAIL (one wrong TX test oracle, seven real
baseline gaps), draft compiler errors, invalid fixture parameters/tokenization,
and strict Clippy findings. A first own work tmpfs was noexec: binary exec126
started no tests; the stopped/removed fixture was replaced with explicit exec on
its own tmpfs, without a loader bypass or host security change. Both owned
containers were closed/removed; this is not evidence about old4bb1f7e.

Before final PG shutdown: zero own fixture DBs, zero product fixture roles, zero
other client backends. pg_ctl stop, Docker stop/rm-v and no-force removal of only
this downloaded image completed; no volumes remain. Observed free increase from
that cleanup4,241,711,104B. After independent Git recovery proof, removed the new
499,675,136B target (allocated files), archived original logs before deleting raw
copies and removed redundant own bundles. Actual additional free increase was
481,763,328B; file totals are not substituted for measured free space.
Three tiny helper fixture directories (101,610 logical bytes total) remain
conservatively retained because exclusive lifetime was not independently proven;
no fd/maps inspection was repeated. Source/configuration/SDK/Git/valid prior
backups and external LF packet are unchanged.

`Linux400-Postgres-Original-Lifetime-local-20261112.json` is a **same-filesystem**
source/configuration/evidence packet, not external backup. Fresh bare Git without
alternates recovered its published base and bundle, passed fsck, and compared all
changed blobs and decoded evidence checksums without executing recovered code.
Final packet identity is in `evidence/postgres-original-lifetime-20261112/final-recovery-proof.json`.
No push, PR, Space, Notion, merge, tags or deployment was performed.

Next useful SQL gate: a new private fixture proxy that drops a genuine COMMIT
backend acknowledgement before the job receives it, plus actual stalled-driver
close behavior. Preserve applied effects and first errors without reconnect,
replay or rollback claims; keep the global lifecycle gates closed. This proposal
is not implemented or tested by this checkpoint.
