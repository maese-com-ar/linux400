# Controlled Resource retirement and namespace retention — qualification blocked

Base qualified code: `30ad2fe32e23f28c75f9a391b88a2e09a305ba2c`. Original offline draft `7d553cad3d96fb5e2b047479e5a3c86608e4ac14` is preserved independently. Candidate08924bb6 was compiled and exercised in a bounded private-profile qualification. It failed the actual controlled-cleanup gate and remains unpublished. Two local corrections bind the test Session before mark_started and simplify an equivalent Delivery Drop condition for strict Clippy. Normal wire remains closed. No existing user namespace or normal daemon was modified. Private qualification outputs were rebuilt in their stable paths.

## Resulting behavior

Ordinary scheduler namespaces remain schema16; opening them does not upgrade them. Only admission of the first controlled request creates schema18 and its ending record in one atomic write.18 keeps the installed bare/QSYS namespace, distinct from qualified/offline17. Incomplete18, injected legacy records and mismatched durable Session/context/queue/no-SQL references fail before recovery writes.

Preparation validates and serializes the complete next snapshot, including capacity and sidecars, before the live Control arms preservation. The owner retains its locks; a prepared preimage mismatch is rejected without commit. Monotonic grace starts before preparation/persistence, cannot reset on polling, and has no public constructor for replaying a recovered clock. Absolute timestamps are diagnostic only.

A Control atomic preservation latch precedes any possibly uncertain intent write; Session Drop and dispatch observe it without doing IO. Coordinator freeze precedes progress/claim writes and effects. The one-shot cleanup claim is durable before explicit Resource disposal; a separate attempt latch forbids local retries. Restart records RecoveryRequired plus the original last observation/claim state, never repeats cleanup, never infers child death from reopening and never creates an Ended receipt.

Private reply delivery now reserves admission under the same Control state as candidate end intent. A candidate request racing an already reserved write is rejected before persistence; a reserved controlled intent prevents new delivery. The write holds no Control lock. The actual primary's full PID/boot/start identity, registered exit and current durable attempt must match for cleanup; PID equality alone is insufficient.

Controlled stop provenance remains opaque and bound to actual Control/Owner/invocation. Only the accepted typed stop plus intentional endpoint handoff retains the owned Child for its original grace. Transport, guard, timeout, signal or ownership failures remain uncertain. No ordinary builder, wire PARM, default DELAY, *NOLIMIT or full IBM numeric/operational contract is enabled.

## Namespace safety correction

The old candidate checked an inode and later called remove_dir_all by pathname. Replacement between these steps could target a different directory. That call, pathname cache eviction and writer join were removed from the candidate. Its last possible positive observation is now **SessionRetained**, not SessionClosed: original Owner/mark/directory metadata is observed, but QTEMP files and remaining cache/handle obligations are deliberately preserved. This is not complete Session teardown or authority to delete later.

Startup validates the scheduler/messages/interactive owning metadata first and no longer prunes generated Session directories merely because their names look generated or the root lock is held. Missing scheduler state beside history or retained job storage fails without inventing an empty scheduler/resetting job numbers. Retained directories are neither adopted nor automatically replayed.

## Callback and writer boundary

Disposal panic is captured as uncertain and not retried; that is panic containment, not preemption. Arbitrary Rust Drop/dispose code may block, perform effects or abort on double panic. Active, joining or unobservable writer ownership rejects candidate admission/cleanup via nonblocking metadata locks. No callback/join/cache eviction runs from the Session retention phase. The Resource disposal call itself still lacks a general hard bound/isolation contract. Only the known reviewed fixture's simple state can be tested in the proposed bounded laboratory; this does not qualify arbitrary providers.

## Rollback and references

Source history is independently recoverable. Data rollback is different: the protected schema16 runtime deletes .jobs before checking the scheduler schema. **Do not start that older runtime on roots with retained namespaces or admitted schema18**, even to see whether it rejects the version. Reverting source/binaries is safe only with fresh disposable roots or after a separately reviewed data recovery/export. No existing root conversion, downgrade or rollback execution is proposed.

Every ending row must reference its original job/process and actual durable Session binding. Missing primary metadata, orphan rows, changed epochs, wrong Session and stale prepared changes reject without repair. Repeated recovery preserves the original observed stage and never resets a claimed callback. General descriptor-anchored release, escaped descendants, kernel containment, powerloss and resource-reference retirement are not proven by this design.

## Qualification result, 2026-10-31

**NOT QUALIFIED.** 416 distinct Rust cases passed across the selected regressions, plus224 CL-only socket controls. Strict production Clippy (-D warnings), changed-file formatting, private default core/rlib/fixture-host compilation, scheduler migration/recovery and the actual native preflight passed. The actual zero-delay case passed with uncertain Session retention and no cleanup replay. Socket children exited0/0/0 and their fresh fixture was removed.

The actual controlled native case failed: after durable intent the engine observed explicit cancellation, returned an error, released its loan, and the owned child was reaped. RpcUncertain was recorded; the ending row recovered from Requested rather than SessionRetained. No cleanup claim or successful terminal state is accepted. This failed gate was not repeated. The normal wire/daemon remains unchanged. Publication was conditional on PASS, so no code/results were pushed.

The initial scheduler tests failed because their common setup bound a Session after mark_started. Correcting that setup made all12 ending tests pass. Clippy then found a collapsible conditional in Delivery Drop; its equivalent simplification passed Clippy and recompiled/regressed core. Both failed logs are retained alongside the native failure. A broad service selection was rejected before execution; reviewed affected selections ran instead.

These are private Rust1.99.1/default opt0/debug0/embed-bitcode=no builds against verified existing dependencies. They do not qualify standard Cargo/staticlib/release/all-targets/CI or a replacement production daemon. Earlier baseline counts are not added to this run.

## Closure and next action

The accumulated qualification, including close verification, used 135.321s of300s. Sampled peak growth was 236015616bytes, below512MiB; no guard triggered. Fresh5.5GiB was checked before each build; final free capacity was 5913022464bytes.704 protected hash entries (702 unique paths), immutable baseline runtime and source/build pins were reverified. No cache/backup pruning, DB, credentials, permission change or multiUID operation occurred. The window is closed and remaining time is not a new authorization.

The failure localizes the missing proof to the actual Context→broker stop receipt/handoff. A cancellation arriving between the typed checkpoint and subsequent identity/budget/authority checks can conservatively produce a generic error; that is a source-level hypothesis, not a demonstrated cause of this run. The existing negative identity-cancellation case must continue to reject recognition. The next development step must preserve error/provenance diagnostics and distinguish typed engine exit, ambient failure and authority/identity failure without manufacturing an acknowledgement from an error string or EOF. A fresh actual controlled gate is still required after a concrete correction; do not repeat the failed job or weaken its expected state.

Source rollback is available through the independently retained baseline and candidate refs. Data rollback to the older schema16 runtime remains prohibited on retained/admitted roots. Any future integration uses fresh disposable roots and the same resource/identity protections.

## Gates that stay open after such qualification

Hard-bounded/isolateable arbitrary callbacks and implicit destructors; descriptor/tree-based namespace release and cache/writer retirement; full process-tree/foreign UID enforcement; physical crash during commit/effect/publication; valid recovery/rollback of existing roots; SQL/cursor/rollback cleanup; complete IBM DELAY/QENDJOBLMT/native semantics; terminal Ended receipt and cooperative pause; standard Cargo/staticlib/release/all-targets/global format/CI and installation. Component tests cannot close these by relabelling retained data as cleanup success.
