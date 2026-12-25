# Controlled Resource retirement and namespace retention — limited boundary qualified

Base qualified code: `30ad2fe32e23f28c75f9a391b88a2e09a305ba2c`. Original offline draft `7d553cad3d96fb5e2b047479e5a3c86608e4ac14` is preserved independently. Candidate08924bb6 was compiled and exercised in a bounded private-profile qualification. It failed the actual controlled-cleanup gate and remains unpublished. Two local corrections bind the test Session before mark_started and simplify an equivalent Delivery Drop condition for strict Clippy. Normal wire remains closed. No existing user namespace or normal daemon was modified. Private qualification outputs were rebuilt in their stable paths.

## Current boundary qualification

The subsequent [boundary correction and qualification](cl-controlled-boundary-draft-20261031.md) passed the validation/effect component tests in the private no-SQL profile, but stable acceptance remains blocked by the publication-contention finding documented there. It passed422 selected Rust tests and224 socket controls, including deterministic interleavings and actual positive/zero native gates. Normal wire, full cleanup/Ended and cooperative pause remain closed. The historical failed qualification below is preserved as history; it is superseded only for the limited boundary gate described in that report.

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

## Qualification result and continued diagnosis, 2026-10-31

**NOT QUALIFIED.** 421 distinct selected Rust cases passed, plus224 CL-only socket controls (rechecked after passive test diagnostics; do not add the repeated224). Strict production Clippy, changed-file format and private default core/rlib/host builds passed. The native preflight and actual zero-delay preservation gate passed. Socket children exited0/0/0 and fresh fixtures were removed.

The initial actual controlled native gate and first diagnostic both failed: cancellation was observed, the engine returned an error, loan count returned to zero, the owned child was reaped, and the row recovered from Requested instead of SessionRetained. The first diagnostic showed Context typed=false/local_frames=0 and broker invalid=false/ambient=false/receipt=false. Thus the broker did not lose an available receipt. A second diagnostic on the same production logic produced typed=true/receipt=true and passed Resource close/reap/retained-session assertions, still Interrupted. This timing-dependent success is **not a correction or a reason to publish**. All failed logs remain; every diagnostic used a fresh owned fixture, never replaying the prior uncertain job.

The engine checks owned typed cancellation before identity/authority validation. Cancellation arriving inside that later validation can return a generic failure without an opaque Stop. The deterministic real-Context negative test reproduces that no-receipt boundary. The original generic error subtype was not captured, so attribution to one specific validator remains unproven. No generic error or EOF was relabelled as acknowledgement.

Actual Context regressions now cover both immediate and controlled modes: owned provenance with live peer is accepted once, absent intent or peer loss is rejected, and cancellation during identity validation remains unacknowledged. Temporary printing was removed; bounded passive test-only EngineExitClass/BrokerStopState events preserve the distinction without waits, callbacks, error-text parsing or authority. Product cancellation/cleanup semantics remain unchanged. The earlier fixture-ordering and equivalent Clippy corrections are retained.

The next functional correction needs a real finite-grace admission/checkpoint protocol that linearizes controlled-stop delivery with completed validation/effect boundaries while leaving ambient, authority and identity failures uncertain. It must not block the passive witness, hold locks across IO, reset grace or invent a receipt. This protocol correction is **not implemented or qualified**. Repeating the race until it happens to pass cannot close the gate.

## Closure

The original accumulated window, including resumed diagnosis and final close, used 241.810/300s; 58.190s remains on that original accounting, not a fresh window. Peak sampled growth 237576192bytes stayed below512MiB; no guard fired. Fresh5.5GiB was checked before every build; closure free capacity 5912023040bytes.704 protected hash entries (702 unique paths), immutable baseline and final source pins were reverified. No pruning, DB, credentials, permission changes or multiUID. All owned fixture processes closed; unique evidence and recovery refs retained.

Normal wire/daemon remains unchanged. Publication was conditional on complete PASS and was not attempted. These private Rust1.99.1/default opt0/debug0/embed-bitcode=no builds do not qualify standard Cargo/staticlib/release/all-targets/CI or Ended/cooperative pause. Older schema16 runtime remains prohibited on retained/admitted roots; source recovery uses preserved independent refs.

## Gates that stay open after such qualification

Hard-bounded/isolateable arbitrary callbacks and implicit destructors; descriptor/tree-based namespace release and cache/writer retirement; full process-tree/foreign UID enforcement; physical crash during commit/effect/publication; valid recovery/rollback of existing roots; SQL/cursor/rollback cleanup; complete IBM DELAY/QENDJOBLMT/native semantics; terminal Ended receipt and cooperative pause; standard Cargo/staticlib/release/all-targets/global format/CI and installation. Component tests cannot close these by relabelling retained data as cleanup success.
