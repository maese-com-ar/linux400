# Controlled cleanup / DELAY — offline candidate, 2026-10-31

Base: `30ad2fe32e23f28c75f9a391b88a2e09a305ba2c`. Uncompiled, unexecuted and unpublished. The active checkout, qualified products, normal wire and closed118.104s window remain unchanged.

## Concrete implementation

- Scheduler schema18 adds an ending ledger in the same atomic state.json transaction as Ending intent. Schema17 remains reserved for the separately gated qualified registry; installed16 upgrades separately, and legacy/qualified records cannot inject ending state. Registry conversion rejects a nonempty installed ending ledger.
- The ledger captures exact job/Session/process identity, explicit finite delay and ordered observations. A persisted one-shot claim precedes Resource callbacks. On reopen, any active attempt becomes Interrupted/RecoveryRequired while preserving the previous observed stage and whether cleanup was claimed. No callback, PID adoption, signal or cleanup is replayed from stored data.
- A nonserializable monotonic Grace begins before the request commit. Polling cannot reset it. Zero delay grants no cleanup opportunity. Absolute timestamps are diagnostics and never resume a timeout after restart. Only an explicit duration below the existing host ceiling is supported; no IBM default, *NOLIMIT, full numeric DELAY domain or new command keyword is claimed.
- A reviewed-host candidate builder supplies that explicit delay for no-SQL CL fixtures. It is opt-in; ordinary builders and command parameters remain unchanged. Actual ENDJOB authority checks still precede the candidate request. No root, account, capability or permission is added.
- The real Context can acknowledge a controlled request with its separate opaque mode. The private broker emits an internal typed stop only for that accepted receipt. Deliberate endpoint retirement then creates a distinct live handoff; EOF alone, diagnostic text, write failure or deserialized state cannot mint it.
- CALL retains the actual owned Child during the original monotonic grace rather than immediately reaching its forced Drop path. Outer cancellation, expiry, guard/wait failures or signalled child completion become recovery; no output is accepted. A naturally exiting carrier may then proceed to explicit cleanup.
- The actual linked-Rust/no-SQL Resource owner and its exact Session mark must match. Resource close must succeed without retained work. An actual child wait, released loan, original primary identity and absent owned process group precede Session/QTEMP cleanup. A signal-zero group probe is observation only; extant groups, permission/visibility failures or reuse preserve the Session.
- Explicit Session close checks the original directory device/inode, exact existing catalog lock, filesystem health, writer shutdown and sled closure, then reports removal errors. Cleanup claims freeze execution and disable silent retry from Drop. SQL/display/native disposal or wrong-owner claims are rejected. Default legacy Drop behavior is retained outside the candidate.
- Even a clean candidate is recorded Interrupted, retaining SessionClosed as the last observation. The Ended transition rejects these ledger attempts. Full terminal receipt/admission and resumable HLD/RLS remain closed.

## Prepared tests, not executed

Six new ending tests cover explicit zero delay, host limit/nonresetting monotonic grace, durable intent and one-shot claim, reopen at all six stages, wrong Session/out-of-order unchanged bytes, and legacy ledger injection. They use actual persistence and the test process's authentic identity as state/correlation tests, not native termination or authority evidence.

Two ignored native gates are written with actual engine-body/primary identity preflight: a two-second no-SQL controlled stop reaching explicit Resource/reap/Session closure, and zero-delay escalation preserving the uncertain Session without replay. Both require a fresh approved measured window; neither has run. Existing typed Context, authority/alias/quota, broker, delivery, scheduler, lifecycle and pure socket suites remain relevant.

## Qualification proposal and boundaries

One grouped300s accumulated window, including closure: private default test executable/rlib/fixture host, strict production Clippy and changed-file format; scheduler migration/session/registry/storage and the selected CL/resource/typed-stop regressions; six durable-stage cases; no-control native preflight followed by the two explicitly selected native gates; all224 no-DB cooperative socket checks. Repeated tests count once. Fresh private namespaces only: no existing user scheduler is upgraded.

Keep the initial5.5GiB floor before each build,512MiB growth cap,480MiB proactive stop, final5GiB floor and2GiB reserve. Expected transient384MiB, net retention target8MiB, based on the prior measured223.19MiB peak. Reuse the existing source checkout and mutable output paths; no full source/bundle/ELF copies. If a floor is not met, stop builds. The current direct instruction allows only proven-recoverable unused caches/outputs/redundant backups to be cleaned when necessary, retaining the last valid recovery, code, SDK, baseline, protected inputs and unique evidence. No such cleanup was needed for this draft.

The native window must explicitly permit control/forced cleanup only of its own authenticated sealed fixture processes, including zero-delay expiry. Signal-zero checks do not prove escaped descendants or kernel containment. No multiUID, SQL, database, credential, host permission/security change, BPF/cgroup change, merge or deploy belongs to the proposal. Publication of verified code/results to the existing draft PR requires the next authorization to include it; none occurred in this offline step.

## Risks / acceptance still absent

- All new code needs typecheck, strict Clippy and actual execution. Syntax/format or a patch applying is not acceptance.
- Schema18 is not readable by the retained schema16 baseline. Qualification uses fresh synthetic roots and explicit migration copies only. Reverting source is safe before activation; reverting a real persisted namespace would require a separately reviewed migration and is not proposed.
- Grace currently bounds the child cleanup opportunity. Arbitrary Rust cleanup callbacks and writer joins are not preempted inside the daemon. Bounded callback/disposal behavior, failed teardown and physical daemon-crash/fsync boundaries need further evidence; no full IBM DELAY/QENDJOBLMT contract is claimed.
- Reopen-stage tests are orderly store reopen, not physical power loss. Existing atomic-write/poison tests are separate evidence; no claim of an integrated powerloss acceptance follows.
- Process group observation plus a reviewed non-forking fixture is not general job-tree containment. Escaped descendants, foreign UID and full kernel enforcement remain unqualified.
- SQL rollback/cursors/Session cleanup, general native application cleanup and full Ended recovery remain excluded. Unknown effects stay quarantined.

IBM primary search evidence confirms a delay may allow controlled application ending. Direct reads of the7.5 ENDJOB and7.4 ending-job pages returned403 during this review; those endpoints were not retried. Therefore defaults/ranges and full operational semantics remain gated: https://www.ibm.com/docs/en/i/7.5.0?topic=e-end-job and https://www.ibm.com/docs/en/i/7.4.0?topic=tasks-ending-job .
