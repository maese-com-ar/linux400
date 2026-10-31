# Controlled Resource retirement and namespace retention — consolidated offline review

Base qualified code: `30ad2fe32e23f28c75f9a391b88a2e09a305ba2c`. Original offline draft `7d553cad3d96fb5e2b047479e5a3c86608e4ac14` is preserved independently. This consolidated revision is uncompiled, unexecuted and unpublished. Normal wire remains closed. No existing user namespace or qualified product was modified.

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

## Prepared verification, not run

Twenty tests are written relative to30ad2fe: ordered durable stages/reopen/no replay, explicit grace/zero boundary, schema16 no-op and opt-in18/QSYS rules, stale preparation, orphan/epoch/session corruption, repeated recovery, missing primary metadata, delivery accounting, panic capture and unwind/Drop preservation, startup retention, plus two ignored actual native gates. The native positive gate now requires Resource retirement and **retained** namespace; it must not claim Session deletion. The zero-delay case requires forced-termination quarantine and no cleanup replay.

Only Rust syntax/format and patch applicability are checked offline. There is no new typecheck, Clippy, Rust/runtime test, process signal or publication result. Prior187Rust/224socket results belong only to the qualified30ad2fe baseline.

## One grouped next proposal

The single candidate can be assessed in a fresh300s accumulated window including closure: private-default core/rlib/fixture host, strict production Clippy and changed-file format; scheduler migration/registry/session/persistence, CL/resource/authority/alias/quota/delivery regressions;20 new tests with native gates explicitly selected only after authentic own-body/identity preflight;224 no-DB cooperative socket controls. Repeated tests count once. All roots are synthetic and fresh; no user scheduler is opened/upgraded. Native expiry/forced cleanup is restricted to authenticated owned fixture processes. No DB/credential, permission/security/capability, multiUID, BPF/cgroup, normal activation, merge or deploy. Publication would need the next authorization to include verified code/results on existing PR17 draft.

Keep fresh5.5GiB before each build,512MiB max growth,480MiB proactive stop, final5GiB floor and2GiB reserve. Reuse existing source/output paths and verified dependencies; no full source/bundle/ELF copies. Expected transient384MiB and net target8MiB are estimates from the prior223.19MiB measured peak, not an expanded quota or full-rebuild estimate. No new window has started. The user's direct cleanup authorization applies only to demonstrably recoverable unused outputs/caches/redundant backups, preserving last valid recovery, SDK, baseline,704 protected entries and unique evidence; no cleanup was needed here.

## Gates that stay open after such qualification

Hard-bounded/isolateable arbitrary callbacks and implicit destructors; descriptor/tree-based namespace release and cache/writer retirement; full process-tree/foreign UID enforcement; physical crash during commit/effect/publication; valid recovery/rollback of existing roots; SQL/cursor/rollback cleanup; complete IBM DELAY/QENDJOBLMT/native semantics; terminal Ended receipt and cooperative pause; standard Cargo/staticlib/release/all-targets/global format/CI and installation. Component tests cannot close these by relabelling retained data as cleanup success.
