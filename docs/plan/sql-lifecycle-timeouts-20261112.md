# D03/D05/F05 — actual SQL close facts reach WRKJOB, 2026-11-12

Qualified Rust: **800249f073c1b62e74e3cd34050f36d6c5c9e9bd**. This continues the
published-plan Database→Job/local-close work, not the historical uncertain Toolchain
execution. **88 distinct PASS**: 36 PostgreSQL-fixture cases (8 wire/lifecycle,
including **two controlled scheduling injections**, plus28 related SQL), and52
noSQL regressions. Five new cases,83 affected regressions; no overlapping suites
or historical results counted. Default-feature lib check, strict lib/tests Clippy,
affected format and diff check pass. Independent scoped static LGTM; no P1/P2 found.

## Real producer and consumer

Actual PostgreSQL Connection caches its local close result. Only that producer
can issue the sealed CloseWitness. The public storage port returns an opaque,
non-serializable observation, not a driver, native error-derived receipt or new
capability. Its DataOrigin retains weak original identity and authenticated
UID/Job session; it neither grants authority nor keeps the root lock alive.
Session::close_database records the first observation on the actual selected
Control only when scheduler binding matches the real worker Session. Wrong
Session observations cannot occupy that slot. The reader requires the live
original authority and rejects a foreign ambient Original; root identity,
selected binding/state and authority are revalidated around the sample.

The real batch root execute_bound_request now explicitly closes SQL before
Session disposal. Native close errors retain their cause and the failed Box;
the response/error carries root context. A per-attempt local failure flag prevents
normal settlement/reap from overriding an SQL-boundary error. A claimed ending
cleanup refuses this new close path. Existing lifecycle WRKJOB consumes the real
Control observation. It remains RetainOnly; missing/historical observations remain
NOT_RECORDED. Root request→Session→Control→WRKJOB is executed in the real fixture.
Full threaded SQL dispatch/settlement is not qualified by the root-function test;
its fixture remains Starting with no child spawn and asserts exactly unchanged
state. Existing noSQL worker completion/panic and lifecycle regressions pass.

Rows separate SQL_LOCAL_CLOSE_AT_BOUNDARY, SQL_CANCEL_AT_BOUNDARY,
SQL_DRIVER_AT_BOUNDARY and SQL_JOIN_HANDLE_AT_BOUNDARY. Backend exit stays
NOT_OBSERVED and transaction outcome UNKNOWN: this consumer does not invent a
server observation. Caller delivery remains NotRecorded, external effects
NotAttested, full Session/process-group closure NOT_CERTIFIED. Observations are
live/in-memory, not durable recovery receipts and not an authorization to replay.

## Two timeout branches: executed scope and remaining transport gates

| Case | Executed cause and observations | Remaining limit |
| --- | --- | --- |
| CancelRequest timeout | An opt-in cfg(test) 3s async scheduling delay precedes polling the actual cancel future inside the unchanged2s timeout. Actual PostgreSQL Job closes through the root consumer. Measured2.025565615s; cancel TIMED_OUT_UNKNOWN, actual driver COLLECTED_CLEAN, error cached and failed Box retained. | Controlled scheduling injection; **not** a real-transport CancelRequest-send timeout. NoTls writes16bytes/flushes/shuts down without waiting for a server ACK. Holding server replies does not establish a stalled send. |
| Second collection timeout | The real relay holds real CommandComplete/ReadyForQuery from the own server; actual first2s driver wait expires. A cfg(test)3s scheduling delay inside unchanged post-abort1s collection deadline yields RETAINED_UNCOLLECTED/RETAINED. Measured3.042169657s; owned handle was already finished `(true,true)`. A later actual join observes cancellation; the cached boundary/error stays unchanged. Independent observer still sees idle backend until own relay shutdown; then disappearance is separately observed. | Controlled second-collection scheduling injection. Real held transport responses alone do not force second timeout in the cooperative current-thread driver. Retained/uncollected does **not** assert a running task. |

No production deadlines shortened, no mock Client/driver or fake CloseWitness.
Real COMMIT ACK-cut regression still observes serverACK1/clientACK0, marker0→1,
client error and a single COMMIT/insert/connection: observer-confirmed effect with
client uncertainty, no replay or exactly-once claim. Real first collection timeout
and native cancelled JoinError are independently revalidated. Pure PostgreSQL
transport causes for the two new timeout branches remain **pending**; no claim of
full real-timeout acceptance, backend exit from join, or transaction rollback.

## Qualification and original failures

Commands/profile are recorded per phase under
`evidence/sql-lifecycle-timeouts-20261112`. Rust1.99.1, locked offline default
l400 library/sled feature graph, jobs1, dev/test debug0, incremental disabled;
actual PostgreSQL18.6 runs only in the own fixture. No native/BDB, abort-panic
containment, daemon, full Cargo workspace, remote CI, G05/A05 or global cleanup.
Tests use normal unwind; dev/release abort strategies are unchanged.

- Build: `cargo test --offline --locked -p l400 --lib --no-run`.
- SQL: exact built library binary, ignored private-fixture wire/lifecycle prefix,
  then parent SQL prefix skipping wire/lifecycle; test-threads1. Binary hash in receipts.
- Local: lifecycle36, cancellation6, data port6, four individual worker/list/legacy
  cases; seven nonoverlapping selections,52 total.
- Checks: `cargo clippy --offline --locked -p l400 --lib --tests -- -D warnings`,
  `cargo check --offline --locked -p l400 --lib`, `cargo fmt -p l400 -- --check`.

Final phases175.766684099s accumulated; all recorded attempts658.686451555s
accumulated, including overlapping independent phases, **not** a continuous window.
No closed/historical budget was reset/reused. Sampled final minimum free26,576,760,832B,
peak cgroup memory4,383,916,032B. Soft monitor reserves8GiB disk/2GiB memory,
watchdog30min and own-process stop/wait; these are observed safeguards, not a hard
quota. All recorded host groups were waited and absent; Docker execs completed.

Original failures preserved in recoverable evidence: three test-helper error-type
compile conversions; fixture-oracle expected Running though no child spawned and
state was Starting; foreign Service fixture used a non-private tempdir and failed
before Service bind. Product private-root guard was retained; correction uses the
existing private_directory constructor on a fresh fixture child. No assertions
were weakened to accept different outcomes. Old and final logs remain distinct.

## Fixture, cleanup and recovery

Official image `docker.io/library/postgres@sha256:e3d24f6906d0760bf4da0dae872415391ededefad23fd471c47dc53b0ddf3c42`,
imageID `sha256:8bca9649e52d948114ccc8164b55b7ab26b64e729893e420114bb5c87bf7c7cc`,
PostgreSQL18.6 Debian18.6-1.pgdg13+2. Pinned baseline, not a latest-version claim.
Own fixture network none, no ports/host mounts/privilege, read-only image filesystem,
private tmpfs only. Synthetic secrets/configs were never exported or committed.
Before teardown database/role/other-client counts were0/0/0. Own PostgreSQL stopped;
container/tmpfs/image removed without force/prune; no volumes remain. Observed disk
increase4,241,838,080B. No pre-existing resource was deleted.

A new sameCloud source/evidence JSON packet is read back by decoding checksums,
fresh bare Git with no alternates, bundle verification and full fsck, comparing
all changed source/configuration blobs. It is **not an external backup**. Previous
packets and external LF backup remain unchanged. Target and raw logs are removable
only after this proof; compact receipts plus compressed originals remain in the
packet. Old tiny helper directories remain where exclusive inactivity is not
proved. Historical4bb1f7e/session34867 stays uncertain/untouched.

One reviewer-only read was denied: Path.is_dir metadata on
`/root/.cargo/registry/src`, EACCES, no content read or retry. Review continued from
already supplied authorized workspace dependency sources. No operation was routed
around the protected path. No push/Space/merge/tags/deploy or external mutation.

## Next substantive gate

Keep real-transport-only causes for the two timeouts pending. Qualify the threaded
batch SQL worker/settlement error path in a separate own fixture before treating
root-function coverage as end-to-end dispatch. Then complete remaining real Session
references/closure and independent backend/transaction evidence; neither diagnostic
counts nor these boundary facts may authorize Ended, retirement or global cleanup.
