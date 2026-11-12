> Historical preparation snapshot. Its runtime/credential prerequisites were subsequently authorized and resolved. See [actual qualification](postgres-original-lifetime-20261112.md); the matrix below is the original plan, not current results.

# PostgreSQL Database→Job original lifetime: prepared, not qualified — 2026-11-12

## Status and scope

Inspected baseline665fed048fac2bcc5609eac4a1c272bd66a0be85, documentary over Rust
dfa7e132dc351ad04eef6ce10e9140b040eabaab. Its461 passed tests belong to that earlier
sled qualification, not this SQL preparation. No production SQL code is changed
here; no new SQL/test/build/connection/container/credential is executed or created.
This is the next concrete D03/D05/F05 authority/resource-close gap, not acceptance
of G05/A05, Session/global closure, Ended, retirement, controlled cleanup or wire.

Read-only preflight in this same connected Cloud found no postgres, initdb, pg_ctl
or psql in PATH, no /usr/lib/postgresql or /usr/local/pgsql installation, and no
PostgreSQL executable in the known workspace toolchain. Managed local Docker
28.4.0 responds on its explicit local socket; its image list is empty. No daemon
restart/configuration, package installation, pull, network probe or user database
connection was attempted. Missing images are a prerequisite, NOT a denied pull
or proof that the registry is unavailable. Space was31,652,610,048B at preflight.

There is a second, independent scope restriction: the current delegation excludes
new credentials. The actual Database::open_job calls random_secret and CREATE ROLE
LOGIN PASSWORD even if fixture authentication were Unix trust. Executing it would
create a new credential. Prior closed G06 approvals are not reused and a test-only
credential-free alternative would not qualify this producer. This is a current
coordination restriction, not an inferred permanent user rule or a generic need
for human approval of each Rust test/window. No operation was denied this turn.

## Observed source, not proposed implementation

| Actual route | Observed gap |
| --- | --- |
| Service::with_database → Database::from_config_file | Database connects, takes SQL advisory lock and migrates its new configured catalog without a captured genuine Original lease. |
| Session::create_with_lifetime → data::open_session → Engine::open_session → Database::open_job | Before/after Session checks exist, but Engine carries only UID/job ID and this call does not install original runtime scope. Metadata/IDs cannot reconstruct the original capability. |
| Database::admin → MutexGuard<Administration> | IO is done after the guard returns. There is no Original check after waiting, per SQL phase or through borrowed administration. |
| Job.database Arc, Job.client, JobConnection client/runtime/driver | None currently retains Original. Current Job declares database before client; merely adding a Lease to Database would not prove that it outlives the Job client. |
| JobConnection::run | Cancellation/timeouts poison failed and send cancel; driver does let _ = connection.await. Driver completion/cause is discarded; is_usable only reads failed. |
| JobConnection::cancel_and_close and Drop | cancel_query is attempted with a2s timeout, then abort()+yield_now, with no joined driver result. Drop today can send IO and wait; it is not only local metadata/FD teardown. |
| Job::Drop / Session::Drop | Session takes/drops its SQL box; Job drops client. Neither can return a close error or attest backend exit, transaction outcome, role or namespace disposal. |
| Job::transaction_state | pg_stat_activity sampling maps non-"in transaction" to None. "active", observation races or lost acknowledgement do not prove autocommit or settled rollback. |

Administrative Job consumers bypassing the job connection include catalog rows/
changes, metadata, descriptions, copy, integrity, authority, journal/receivers,
lookup, PF/LF creation and member changes. A job transport failure must not leave
those views admitted merely because the shared administration client still works.
Database-wide Original validity and per-Job transport uncertainty are different:
one failed Job must not fabricate global authority or revoke unrelated Jobs.

## Minimum functional increments after prerequisites are resolved

1. **Original binding at real producers and consumers.** Capture the actual
   Service-issued capability before config/connect/migration, and pass authentic
   Session authority at Engine admission before any role/client creation. Keep
   that original through Database Arc clones, real Job/connection and borrowed
   administration until actual owned resources are destroyed. No path/UID/job-ID/
   hash/receipt import or standalone-connection adoption. Decide/document the
   public standalone Database constructor compatibility explicitly; no silent
   fallback to standalone when runtime admission rejects. Check after lock waits
   and before SQL phases; preserve effects if a later observation rejects.
2. **Observed connection-close error, connected to a real consumer.** Preserve the
   physical driver's first outcome/cause and share per-Job uncertainty across job
   and administration routes. Add an explicit one-attempt close path that awaits
   the owned driver within a measured bound and returns cancellation/driver/
   closure failures to the real Job/JobSession owner. The current JobSession trait
   has no close-result method: its integration/receiver is required, not a
   test-only function or a successful default for unknown implementations. Keep
   owner lifetime after runtime/task/socket teardown; review struct field order.
   Drop cannot emit success or retry uncertain SQL, remove roles/namespaces, run
   repair, or act as the missing explicit receiver. Do not connect this to gated
   controlled cleanup/Ended.

These are design requirements, not implemented types or passing tests. The first
increment can be qualified separately if the close/trait integration is too broad;
its result must not be called complete SQL closure. No fake Client/Database/Lease
or noSQL stand-in substitutes for the real SQL resource in acceptance.

## Required real fixture matrix (none executed)

| Scenario | Actual producer/effect and required oracle |
| --- | --- |
| Live original and authenticated Session | Actual Service→Database→Engine→Job, execute/read a fixture marker; one actual job connection, no legacy second runtime context. |
| Closed or foreign Original before constructor/admission | Reject before config/connect/catalog/role effects. Observe only the fixture's catalog/pg_stat_activity; UID/job ID/path equality does not admit. |
| Database clones and live Job after Session/Service destruction | Real original flock remains held while actual resources survive; new effects rejected after Owner closure; no count-only closure proof. |
| Original root/lock substitution | Reject before next SQL phase, permanent Original revocation after observed replacement; restore own fixture only. |
| Cancellation before and during SQL | No new query before admission; mid-query cancellation preserves known/unknown effects, same pending future polled without replay. No reconnect. |
| Owner closure while waiting for administration Mutex | Check after lock admission before query; no success merely from a check before waiting. |
| Revocation after a real SQL/catalog effect | Return explicit partial/uncertain outcome; retain marker/role/catalog evidence, no compensating rollback/delete/replay. |
| Driver failure or owned backend close | Preserve actual driver error/result, not just failed flag; subsequent Job AND admin/catalog routes reject. No signal/termination of another process. |
| Constructor fails after partial role creation/connect | Preserve created fixture role/rows and uncertainty; do not automatically retry/delete/adopt. Test a real fault at that boundary. |
| Active transaction + close/cancel/error | Preserve a committed baseline and observe a separate uncommitted marker via an explicit fixture-only observer. No implicit COMMIT/ROLLBACK command; backend disconnect may cause PostgreSQL's normal uncommitted rollback, which must be observed separately. |
| Lost COMMIT acknowledgement | Outcome remains uncertain even if transport closes. No retry, second connection substituting for that Job, or invented successful rollback. |
| Driver collected vs backend exited | Distinguish awaited driver task/local transport teardown from observed backend PID disappearance. Neither alone proves caller delivery, TX outcome or namespace disposal. |
| Close error/cancellation, second close and unwind | First outcome retained; no effect replay or success on second attempt; own processes joined/closed with original evidence preserved. Ordinary unwind does not prove abort containment. |

A fixture-only observer is an explicit test oracle on its own PostgreSQL; it must
not become a second production Job engine, reconnect or recovery fallback.

## Isolated qualification recipe to finalize, not executed

- Select and verify an official PostgreSQL image by immutable digest compatible
  with this repository's catalog syntax. There is currently no local image and
  no digest has been selected or downloaded. Do not use an unverified latest tag.
- Use only a new owned container, private disposable data/socket/config and one
  existing fixture UID. No host daemon/config/account/service changes, user DB,
  production data, real credentials, host-network bypass or privileged mode.
  An option to evaluate is running the real Rust test binary inside the private
  container with private Unix sockets, avoiding host RW socket mounts/chown.
  Verify image UID, binary/libc/dependency compatibility and entrypoint first;
  this option is a proposal, not a proven runnable command.
- Resolve the narrowly missing credential scope before invoking open_job: product
  code necessarily creates synthetic private LOGIN/password values. Keep those
  only in fixture memory/private files, never argv/logs/source or host accounts.
  If that remains excluded, do not run or replace the producer.
- Pin final source, lockfile, actual Cargo graph/toolchain and image digest; build
  only the actual selected library/fixture on a new target. No reused historical
  binaries/accounts. Reuse current dependencies with checksums, no stubs.
- Measure current disk/memory before selecting container/build parallelism and
  timeout. Retain a real reserve and bounded own-group/container shutdown with
  time for close receipts. Do not inherit/reopen old512MiB/360s/G06 accounts or
  invent a fresh human permission gate for ordinary local Rust tests.
- Record each real test, source/binary/image, SQL outcomes and uncertain effects
  without secrets. Stop/join/remove only this fixture's owned processes/container
  and regenerable data, keeping source and compact recovery evidence. Failure
  never justifies changing host permissions, connecting to a user DB or bypassing
  a denied action.

Missing concrete inputs are the real PG runtime/digest and clarification of the
current synthetic-credential exclusion. Normal local development remains
permitted, but cannot certify SQL here. No production patch is presented as
validated. RetainOnly/NotRecorded/NotAttested, RawConfig offline/native/abort/global
limits, no publication and uncertain historical4bb1f7e remain unchanged.
