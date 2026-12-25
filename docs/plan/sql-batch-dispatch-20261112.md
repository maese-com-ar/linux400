# D03/D05/F05 — real threaded SQL batch and transport causes, 2026-11-12

Qualified Rust: **a3f3e51b7c3af4852171740535c633351293e4bf**. **113 distinct PASS**:
44 private PostgreSQL-fixture cases (16 wire/lifecycle, including two historical
controlled-scheduling injections, plus28 SQL regressions), and69 noSQL/abstract-port
regressions. Eight new cases (seven real threaded batch, one real cancel peer) and
105 affected regressions, without overlapping names or old-SHA passes. Lib check,
strict lib/tests Clippy, affected format/diff pass. Independent scoped static LGTM
on the exact Rust SHA, no P1/P2 pending; not a global review of the unpublished lot.

## Real path and concrete corrections

The executable test path is SBMJOB→durable queue admission→Manager::tick's actual
worker thread→Session::create_with_lifetime→bind_worker→CALL CLJOB1→RUNSQL on its
actual restricted PostgreSQL connection→Resource finish→explicit SQL close→
Control→authenticated live WRKJOB→worker destruction/join→scheduler settlement.
There is no fake SQL engine, constructed close receipt, replaced worker or native
exit invented by these seven new tests. A cfg(test) barrier after actual close and
before Session Drop exposes the live observation window only: waits are bounded
8/10/12s, released by RAII, no scheduler/catalog/Control/config lock held while
waiting. It never causes either close timeout. No normal runtime/socket is started.

Two initial real failures are preserved:

1. `f94a545f194c5cd36364e0199464a9d48dee5897`: SBMJOB rejects CLJOB1 with native-ELF
   preflight before dispatch. Add an explicit closed-CL preflight, not native fallback.
2. `0bb7a8c9fdb51fefeb21d17a3fdd07b8c990d39d`: SQL produces marker1, real local close
   reaches WRKJOB, then no-Child completion becomes Failed/LaunchError. The correction
   records actual interpreter entry immediately before Plan::execute. It only excludes
   LaunchError when no real Child result exists. Control.launched remains native-only;
   a real Child outcome and uncertain SQL-close failure retain their priority.

Closed CL admission reuses real private Session/Original authority, Reader.capture
(single-link regular catalog object, library/object authority, shape/size/stamps),
OBJID, Plan decode, toolchain manifest and execute authority. It runs outside the
JOBD effective-context TLS override on an already resolved path; the actual worker
still receives the captured JOBD libraries and reselects/revalidates before effects.
Native preflight retains its previous authority/context checks. CLJOB2, nonempty
PARM, display channel, corrupt/stale artifacts and unbounded CL cursor admission are
rejected. The cursor route remains native-only; CL rejection precedes sequence/
persistence and does not silently admit an unsupported future materialization.
Preflight is not an atomic path/IO authority guarantee or a stored capability.

An interpreted job with no Child outcome conservatively settles **Interrupted**,
even if SQL/root response succeeded. A future typed process-free completion contract
is needed; do not fabricate Exit(0), Completed, Ended, delivery or global cleanup.
Live Control observations disappear after Control removal: historical rows remain
NOT_RECORDED, not adopted from a job log or previous binding. RetainOnly is unchanged.

## Actually executed threaded cases

- Real SQL effect and clean local close; distinct worker Session; live WRKJOB facts;
  after join Interrupted with no process/exit, and historical close NOT_RECORDED.
- Three real SQL statements BEGIN/INSERT/COMMIT through CL; relay receives server
  CommandComplete COMMIT but cuts it before client delivery. Independent observer
  sees the committed marker1 afterward (no explicit zero sample in this threaded
  case; the earlier wire case separately samples0→1), exactly one insert/COMMIT and one worker connection (plus the
  fixture's pre-existing Job). Client/root error and local close error remain;
  failed Box retained at boundary, no replay or exactly-once claim.
- Held real tagged response followed by external fixture stop: actual driver first
  timeout→abort→collection, close error and no pending join. The worker inserts its
  **actual backend PID** before the held statement. Independent observer verifies
  that exact PID+database remains idle, then observes its disappearance only after
  own relay shutdown. Counting another fixture idle Job was a P2 oracle and is fixed.
- Owner closes after root close; live viewer loses authority. After other owners
  and Sessions are dropped, actual paused worker retains the original root lock;
  the lock releases after worker destruction/join. Weak diagnostic is not a lease.
- Foreign/closed Original rejects tick before worker association; queued job stays
  queued, no SQL marker. No metadata/path equality mints a new Original.
- Negative CL admission checks intended error branches and byte-identical scheduler
  state; no sequence/cursor accepted on PARM/display/cursor/corrupt/CLJOB2/stale input.
- Explicit JOBD CURLIB(QSYS)/INLLIBL(QSYS QGPL) executes in that captured context on
  the same Original, without confusing TLS context with submission authority.

## Timeout causality: facts versus pending gates

| Condition | Observed evidence | Acceptance limit |
| --- | --- | --- |
| CancelRequest peer remains open without a reply | Actual PG Job over own Unix relay closes locally in334.283µs; relay received one actual cancellation packet and still held the peer open at return (fixture cap5s, released during teardown). No close-delay hook. | NoTLS cancel sends16bytes, flushes and shuts down; it does not read a backend ACK. Missing reply alone did **not** trigger the2s send deadline. Local send never proves server cancellation. |
| Unix accept queue full | Supplemental owned AF_UNIX backlog1 experiment: two connects succeed, next immediately EAGAIN. All own sockets/root closed. | Kernel experiment, not PostgreSQL acceptance and not a production timeout reproduction. |
| Loopback TCP accept queue full | Supplemental own127.0.0.1 backlog1 experiment: two connects succeed, next remains pending until the0.2s experiment connect timeout. No public port or host-network setting changed. | Product load_config explicitly accepts only Unix sockets. This suggests a TCP connect cause, but **no TCP PostgreSQL variant was executed and the loader was not bypassed/relaxed**. Not reachability evidence for supported product configuration. |
| Real held PostgreSQL CommandComplete/ReadyForQuery | Actual first driver deadline expires; abort is collected locally. Exact worker backend remains separately alive until relay shutdown. | Backend response loss alone did **not** trigger the second1s collection deadline. Join/abort scheduling and server disappearance are separate. |
| Existing two scheduling-injection cases | Revalidated on final SHA: cancel2.007557798s; second collection3.034042575s, actual handle retained even though finished; later cancelled join does not rewrite cached failure. | Explicit cfg(test) scheduling delay around actual future/handle; not transport-only timeout coverage. |

Source evidence is recorded from the exact locked tokio-postgres0.7.18
cancel_query_raw/cancel_token/connection/connect_raw files with hashes. Supported
configuration is a finite Unix NoTLS path. No deterministic transport-only cause
for the two new deadlines was observed in that supported configuration. This does
not prove universal impossibility: local scheduling/non-cooperative work can affect
collection, and other transports/configurations have different connection behavior.
Those causes remain unqualified. Do not manufacture a network failure or relax
production configuration just to claim a timeout. Backend exit, transaction outcome
and caller delivery remain separate; lifecycle still reports UNKNOWN/NOT_OBSERVED,
NotRecorded and NotAttested where no dedicated observation exists.

## Exact qualification, resources and recovery

Rust1.99.1, actual locked default-feature l400 library/sled graph, jobs1,
dev/test debug0, incremental disabled. Cargo.lock unchanged. SQL runs only inside
new own official PostgreSQL18.6 fixture, network none, no ports/host mounts/privilege,
read-only rootfs/private tmpfs. Image:
`docker.io/library/postgres@sha256:e3d24f6906d0760bf4da0dae872415391ededefad23fd471c47dc53b0ddf3c42`,
imageID `sha256:8bca9649e52d948114ccc8164b55b7ab26b64e729893e420114bb5c87bf7c7cc`.
Only synthetic roles/passwords, never exported into source or shared logs.

- Build: `cargo test --offline --locked -p l400 --lib --no-run`.
- Exact built binary inside fixture: wire prefix16, then SQL prefix skipping wire28.
- NoSQL/abstract69: lifecycle36, cancellation6, data port6, four individual worker/
  list/legacy cases, seven directly affected batch-admission cases, calendar1 and
  integrated-CL abstract-port9. Those nine do not certify PostgreSQL transport.
- `cargo clippy --offline --locked -p l400 --lib --tests -- -D warnings`,
  `cargo check --offline --locked -p l400 --lib`, affected format and diff checks.

Final runner phases252.584099737s accumulated; all measured attempts500.582777239s
accumulated. Independent phases can overlap; not a continuous task window. Image
preparation, editing/recovery and supplemental kernel experiments are recorded
separately. No previous budget/account or uncertain execution was reopened.
Initial free31,639,851,008B; final phases minimum26,593,538,048B; final peak cgroup
memory5,885,165,568B (all attempts7,639,527,424B), within16GiB environment. Soft
monitor reserve8GiB disk/2GiB memory, one compiler job and bounded own-process
stop/wait are observed controls, not a hard resource-quota guarantee.

Independent scoped static review exacta3f3e51 is LGTM, no P1/P2 pending. It does not
provide full-lot/documentary/global LGTM or remote CI. No full Cargo workspace,
installed daemon, BDB, multiUID, native compiler runtime, panic=abort containment,
G05/A05 or global Session closure acceptance. No Ended, retirement, normal wire,
repair, replay or cleanup-global activation. Tests use unwind; profiles unchanged.

New local packet `Linux400-SQL-Batch-Dispatch-local-20261112.json` is decoded and
checksummed, source fetched into fresh bare Git without alternates, bundle-verified,
fsck-checked and all changed source/config blobs compared before own cleanup.
It is sameCloud recovery, **not external backup**. Original failures and corrected
oracle remain recoverable. Preserve previous packets/external LF, code/config/SDK/
Git and historical uncertain4bb1f7e. No denied read retried, no credentials/security
changes or external mutation. Only own confirmed inactive regenerable outputs are
removable after recovery; tiny helpers without exclusive-use proof stay retained.

## Candidate cut and next decisions

Known published base: **23a4b3d1532f3537db352bf169257e350097e339**. The **previous**
42-commit lot was published through that SHA. This task began with a different
42-commit **unpublished** lot through39df93a. Four Rust/source commits plus this
new documentary checkpoint make47 local commits after23a4b3d, all kept local.
Final HEAD, complete ordered commit/file inventory and packet hash are in the
new evidence local-commit-inventory/recovery/completion receipts. No remote read
or publication in this task; known base is not a fresh remote-tip attestation.

Before any publication: independent global/documentary review of that exact full
cut and applicable explicit permission are still pending; source review/113 tests
are scoped to this increment and affected regressions. Remote CI/protections are
not verified here. No push/merge/tag/release/deploy/Space action is authorized.

Next substantive development: a typed durable process-free result for successfully
executed interpreted batch jobs, separate from native Child exit and from full
Session/global cleanup; preserve Interrupted for close/error/unknown. Keep the
transport-only deadlines pending instead of layering another diagnostic assertion.
