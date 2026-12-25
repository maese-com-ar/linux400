# Controlled-stop protocol: reviewed and qualified private scope

Review base:9e79175c8865643cd20a8ad7871d41f11486b489. The consolidated production implementation ac67575db4765fa03946b9241222386d74e5db0e passed the integral private-profile qualification below, together with two test-only corrections: owned-primary diagnostics and a semantic authority-revocation sweep. The earlier422Rust/224socket component result belongs tobb1d28d6 and is not added to these counts. Normal wire, Ended and cooperative pause remain closed.

## Scope and authoritative state

The trusted caller is the real owned Control and its authenticated native worker Session. Native CALL binds an invocation-specific Signal/Owner in broker_request. Actual Resource Context adapters supply that Owner and the original Job/frame/budget. Generic JobPort/DynamicHost defaults return opaque no-op guards and cannot issue EngineExit, ClosedNoSql or an Ended capability. The candidate only accepts linked-Rust, known no-SQL Resource teardown. Native code/callback containment, SQL settlement and full namespace retirement are not included.

There are three distinct machines. Their observations are not interchangeable:

| Machine | States / fields | Authority |
|---|---|---|
| Live Gate | phase=Open or Publishing(original Instant); readers; engines; published; failed/metadata poison; one-shot admission_deadline | Excludes validation, Host effects and alias mutation from controlled admission. Never serialized; does not grant cleanup. |
| Invocation | Control identity Arc, Owner, immediate/controlled Intent slots; invalid; opaque Stop; EngineExit OnceLock; taken; RecognizedStop | Only actual engine/frame exit can provide a single owned stop receipt. Transport errors/CPF strings are not receipts. |
| Durable ledger | ordinary schema16; opt-in schema18 Ending/Requested→EngineStopped→CleanupClaimed→ResourcesClosed→ChildReaped→SessionRetained; RecoveryRequired/Interrupted | Persists intent and at-most-once effect claim. Stages are observations, not Ended or permission to replay. |

Publishing is a logical view across fields, not one atomic enum transition. A failed gate may also have published=true: this means a known durable request was confirmed while receipt/cleanup eligibility remains false. Counters are admission hints until the real frame/receipt/activity checks establish quiescence.

## Linearization and commit points

| Point | Action | Failure / acknowledgement rule |
|---|---|---|
| C0 prepare | While holding Control.state and scheduler ownership, verify process epoch, Session/context/queue/no-SQL binding, writers/delivery and serialize/validate next state. Original grace starts before preparation. | No write/latch/cancellation on ordinary rejection. No fresh budget pool. |
| C1 admission | Short Gate metadata lock: require live engine and no reader, arm preservation, expose original deadline once, reserve Publishing. | Typed BoundaryBusy is only a rejected pre-intent request. A poisoned/inconsistent epoch is not Busy and is not automatically retried. |
| C2 file commit | Write temporary payload, sync file, actual rename, sync directory; update scheduler memory only on confirmed success. | Error before or after rename poisons scheduler and gate; preservation stays armed. After-rename error is uncertain, never an assertion that old bytes remain. |
| C3 live publication | After confirmed C2, install original Grace, issue owned intent, set job flag, release-store published. | Publication has no fallible metadata lock acquisition. It confirms the request only. Unwind before publication leaves the gate failed; restart does not recreate a receipt. |
| C4 engine exit | Acquire actual boundary, recognize matching owned Stop, leave local frame; actual Context publishes EngineExit; broker takes it once and accepts matching Control identity. | Identity/authority/effect/ambient errors stay errors. IMMED invalidates older controlled provenance. No successful result delivery after accepted intent. |
| C5 handoff/reap | ServiceWork returns its loan; require current controlled provenance, gate counters quiet and Activity quiescent. Retire private endpoint intentionally; wait the same primary within original grace. | EOF is not an ack. Timeout, signal, changed epoch, lost ownership or unknown wait preserves recovery state. |
| C6 cleanup claim | Freeze Session before any failure; verify original grace/owner/reap; persist EngineStopped then one-shot CleanupClaimed. | A failed/uncertain claim cannot be reissued; no callback runs without its durable claim. |
| C7 effect/report | Revalidate grace immediately before and after actual disposal and current provenance again before returning ClosedNoSql. | A callback crossing grace or unwinding may have effects, but returns no success receipt and is never retried. This does not preempt arbitrary Rust Drop/dispose. |
| C8 retention | Revalidate exact Owner/mark/catalog, original directory identity, original grace, actual child/group observation; preserve namespace and persist observations. | No recursive delete, cache eviction or writer join. SessionRetained still becomes Interrupted; never Ended. |
| C9 recovery | Validate complete snapshot/bindings first; consuming attempts become Interrupted with RecoveryRequired and original recovered_from/claim flag. | New Gate/Signal identity has no live receipt or restartable grace. No cleanup callback or claim replay. |

The ledger order is logical observation order. The native child is physically reaped before explicit Resource disposal; writing ChildReaped later does not reverse that fact. A metadata write can itself outlast grace: the next effect/receipt gate rejects. No physical timing bound for synchronous filesystem IO or arbitrary destructors is claimed.

## Interleaving matrix

| Class | Required outcome / prepared coverage |
|---|---|
| Validator/effect/alias writer wins before C1 | Reader lease rejects typed Busy before preservation/intent. Native consumer checks identical scheduler bytes, false flags and unchanged live primary before any retry. |
| C1 wins before next validator | Worker sees pending publication, cannot enter effect. Original grace is visible through OnceLock even while phase metadata is locked; host deadline/ambient stop also bounds waiting. |
| Expression finished, CHGVAR write not started | New mutation_boundary acquires a lease, repeats real caller check, then holds it through Frame.write. Intent first stops before write; writer first makes admission Busy. The check consumes the same existing work budget, never refills or raises limits. |
| Current statement is pure expression/control flow | Bounded local work may finish between checkpoints; next mutation/Host effect and final success boundary still check the owned stop. No rollback of earlier alias/effect changes is promised. |
| Metadata reader holds phase during C3 | Atomic publication completes without that mutex. Sixth primitive case holds the actual metadata lock; no pause/callback is added to passive witness. |
| Metadata lock stalls before publication and grace expires | Deadline is independently readable after preservation. A short metadata lock cannot silently replace the original grace with a longer host deadline. No receipt/effect is granted. |
| Engine final reader drops / engine retires | Normal retirement occurs inside final lease; reader-release acquisition and rechecked engine count reject stale idle admission. No success is inferred from a counter alone. |
| Engine unwinds between observations and preservation | Existing outer Control.state excludes ServiceWork::Drop; that Drop must return before Session::Drop. Therefore worker cannot delete its namespace before controller releases state after latching or rejecting. This is a call-path invariant, not a new standalone atomic guarantee. |
| Unwind after C1, before C2/C3 | Preservation remains. Failed/drop markers stop entry; no live receipt reconstructed. Confirmed C2 may still be acknowledged as a request after C3 even if engine expired; failed stays sticky. |
| Rename succeeds then directory-sync path fails | Scheduler/gate become unusable; on-disk old/new outcome is not replayed. Two new exact-path TLS fault cases perform an actual private rename, then inject error and reopen Requested/Claimed into recovery. This is not powerloss simulation. |
| Deadline0 / expiry before callback | No cleanup opportunity. Accepted request remains distinct from cleanup success; no claim/effect replay. Data remains retained. |
| Callback returns after deadline / reports error / panics | Pre/post policy wrapper returns no success observation; one local invocation calls disposal at most once. Existing durable/session one-shot latches prevent replay. Blocking/double-panic abort remains outside hard guarantees. |
| Late gate failure, outstanding engine, metadata poison or IMMED | Revalidate recognizes_controlled at handoff, wait, Resource and Session permission checks. published=true cannot heal failure, non-quiescence or escalation. |
| Peer loss, outer cancellation or an already observed identity/authority failure | Generic/ambient error, no relabelled Stop. An owned stop can win before program-ACL revalidation because it stops work rather than grants execution; a prior generic failure is never healed. Post-effect uncertainty is retained; previous effects/aliases are not rolled back. |
| Delivery reserved before C1 / admission before delivery | Same Control.state serializes both. Reserved write rejects intent; accepted intent prevents new delivery. No Control lock is held through frame IO. |
| Nested invocation / second live engine / escaped guard | Gate counters plus Activity must both drain before cleanup. Guards are thread-scoped !Send/!Sync like TLS provenance. Leaked guards cause rejection/retention, never an idle receipt. Caught linked-Rust producer panic invalidates the active invocation; an unwinding ServiceWork invalidates its exact Control directly, even after TLS scope restoration. |
| Preservation armed but no confirmed ledger / caught producer panic after typed exit | No normal-teardown fallback. Quarantine is explicit; caught Rust producer panic invalidates invocation and unwinding ServiceWork invalidates its exact Control. |
| Duplicate take/claim, foreign Owner/Control, restart or schema mismatch | Once-only invocation take, private Arc identity and immutable attempt binding reject. Recovery cannot reset grace, claim or gate. Old schema16 runtime must never open retained/admitted roots. |

These classes cover the protocol's modeled ordering boundaries, not every kernel, allocator, filesystem or arbitrary-provider execution. There is no claim of formal verification.

## Consolidated corrections and static findings

- Atomic publication from9e79175 is retained: no late try_lock error can turn a known durable commit into an ambiguous request result.
- Alias writes now hold an actual mutation lease through the caller-visible cell write; a released checkpoint was insufficient.
- Original pending deadline remains observable under metadata contention; preservation precedes that exposure, including zero grace.
- Gate quiescence and failure/poison are revalidated when using a recognized stop; IMMED invalidates earlier controlled provenance. Leases cannot escape/share the invocation thread through Send/Sync. A caught linked-Rust producer panic marks the invocation unowned, and an unwinding ServiceWork invalidates its exact Control rather than a possibly restored outer TLS binding. Actual Context probe modes now include producer unwind after a typed engine exit.
- Original grace is checked before cleanup progression, before/after disposal, and before returning retention observations. No late success receipt is created.
- The suspected pre-latch unwind deletion is blocked by existing Control.state→ServiceWork Drop serialization. Keep that lock-order dependency explicit; do not move scope teardown around it without a new proof/test.
- Counter overflow does not wrap. Opaque constructors, non-clonable guards and matching release paths are part of the invariant; arbitrary unsafe provider memory corruption is outside the contract.

## Risk boundaries that remain open

1. Rust dispose/Drop may block, abort or double-panic; catch_unwind and post-deadline rejection do not preempt it. Descheduling between the cooperative pre-check and callback invocation is not an atomic clock/effect transaction; the post-check prevents certifying a late return, not a hard real-time promise that no instruction ever starts after the deadline. Qualification uses only reviewed bounded linked-Rust fixture state; general activation remains closed.
2. Filesystem sync may stall and an after-rename failure is uncertain. Real powerloss/fsync/storage guarantees are not established by injected errors or orderly reopening.
3. Retained paths are not a descriptor/tree lifetime proof. Escaped descendants, arbitrary foreign UID/capabilities and kernel containment remain unqualified; no namespace deletion is authorized by this protocol.
4. Cross-thread/opaque-token misuse, stale caches, nested invocations and late metadata poison need the targeted tests; static checks do not establish runtime acceptance.
5. Private-profile qualification is not standard Cargo/staticlib/release/all-targets/CI/installation or full IBM DELAY/QENDJOBLMT semantics. Busy rejection is not a deferred accepted job request.
6. A hard execution stop must not assume that killing the Rust test process group reaps native groups created separately. The proposed runner must record fresh-root ownership and actual primary boot/PID/start identity, allow graceful closure, and control only still-matching owned identities. Unknown/escaped groups make closure uncertain and prohibit PASS or data pruning; no process-tree containment is claimed.
7. The qualification below covers a private default userspace profile and selected consumers. It does not accept standard Cargo, staticlib/release/all-targets, remote CI, installation or the remaining risk boundaries above.

## Integral validation scope — executed after authorization

The owner authorized one600s accumulated window in this same Cloud task, with60s reserved for closure (no new build/test command after480s; stop owned fixture execution by540s). Preserve prior381.022/420 history separately and link it in the new record; do not reset it or spend its remainder as an implicit new tanda. Stop as soon as the whole block passes or a real limit is reached.

Keep fresh5.5GiB before every build, max512MiB growth, proactive480MiB and final5GiB floor. Reuse the same verified dependency graph, output paths, C oracle and fixtures. Use a new short persistent fixture root under/workspace (for example linux400-recovery/cl-stop-q600, only if absent), avoiding Unix-socket path overflow and the separate/tmp capacity; do not delete/reuse an existing evidence root. No new full ELF/bundle copies, SDK duplication, pruning, DB, credential, permission/capability/kernel or multiUID changes. Only owned fresh disposable roots/processes; no old runtime on retained roots. Publication remains conditional on complete stable PASS in PR17 draft, with no merge/deploy and normal wire/Ended closed.

Measured existing costs: test metadata13s, strict production Clippy9s, test binary22s, affected regressions14s, rlib/host/socket18s and closure2s. A coherent pass is about80s;600s budgets initial checks, the complete new fault/interleaving matrix, two coherent correction/revalidation cycles if actual failures require them, native/consumer coverage and closure. It is a ceiling, not a target or permission to add features.

1. Fresh identity/capacity/source/protected704/baseline/graph preflight and exact immutable candidate pin. Before native launch, establish a dedicated fresh TMPDIR/ownership journal and capture actual scheduler primary identities for lawful group closure; a missing/uncertain identity stops that substep. Review test registry; no ignored DB/BPF/foreign-UID suite is admitted by a broad filter.
2. Final syntax/format, corrected --test metadata and strict production Clippy. Build one private default test binary; record exact source manifest and preserve all failures.
3. Run Gate/state/provenance/deadline/fault/alias policy cases, plus actual Context modes and negative authority/identity/peer cases. Run both !Send compile-fail examples against the real new rlib, also verify the public type paths in a positive compile case; require Send-related diagnostics, not unresolved imports.
4. Scheduler migration/registry/binding/recovery/persistence, dynamic compiler/frame/alias/quota, service activity/delivery, Resource Host/lifecycle and startup/preservation regressions. Fault injection stays exact-path/thread-local in new private roots. Every changed production revision requires its affected regressions again, not only the last failing test.
5. Fresh actual native body/identity preflight, positive controlled and zero/expiry cases. Keep original accepted-request assertions and typed-Busy no-effect checks; no retry of accepted/generic/uncertain outcomes. Exercise failed/late cleanup policy through the real wrapper and verify durable stages never replay claims on reopen. Unsupported callback preemption remains a declared limit, not a skipped PASS.
6. Rebuild private rlib/host on stable paths,224 cooperative no-DB socket controls, final source/product/immutable baseline/protected hashes, fixture children reaped/removal and actual capacity/elapsed accounting. No extra source edit after those pins without revalidation.
7. Only after complete PASS: coherent local commit, independent recovery ref/evidence, remote/PR/branch/workflow review, fast-forward publication to existing PR17 draft and remote SHA/status readback. CI remains separate; no automatic dispatch, metadata changes, merge or deploy.


## Qualification result — 2026-10-31

PASS for the declared private controlled-stop scope:438 distinct Rust tests (including three explicitly selected native cases),224 cooperative socket controls, positive public type resolution and four real-rlib compile-fail Send/Sync examples. Strict production Clippy and formatting of affected Rust sources passed. Rust1.99.1, default feature, opt0/debug0/embed-bitcode=no, existing verified dependencies; direct rustc rlib/test/fixture outputs. This is not standard Cargo/staticlib/release/all-targets or remote CI.

The first dynamic-compiler selection failed one test because it revoked authority after an assumed fixed number of checks. The mutation lease correctly adds a validation. Its replacement sweeps revocation thresholds and requires immediate rejection, preservation of a completed first alias write when a later validation fails, and a fully successful case. The original failed log is retained. All affected selections passed on the final source manifest; no production check was removed. A harness-only format-list type error occurred before launching rustfmt and was corrected; it is not a passed format run.

Deterministic tests cover validator/effect-first and admission-first ordering, publication under the metadata mutex, original deadline visibility/zero grace, failure/poison/escalation and invocation provenance, alias quotas/authority, grace around cleanup, and actual rename followed by injected persistence failure without replay. Context tests exercise actual owned stops and caught/unwinding producers. Scheduler migration/recovery, delivery/activity, Host/lifecycle, wire, budget and startup/preservation regressions passed. Physical powerloss and arbitrary callback preemption remain outside this result.

The native controlled case observed actual engine entry, accepted intent, owned typed exit, loan release and primary reaping, retaining the namespace at SessionRetained/Interrupted. Zero delay retained uncertain recovery without repeating cleanup. The preflight and both native cases passed once on the same final source; both race orders were established by deterministic tests, not by repeated timing attempts. Fresh boot/PID/start identities were captured, and all three primary identities were absent at closure. Socket fixture processes exited0/0/0 and its root was removed. Private regression roots were retained as evidence; no pruning was needed.

The new window consumed114.663/600 accumulated execution seconds, including final verification, with225.477MiB sampled peak growth against512MiB. Each build started with at least5.5GiB; final closure measured5,905,518,592 free bytes. The previous381.022/420s accounting stayed byte-identical.704 protected hash entries (702 unique paths),24 dependency artifacts and generated inputs were reverified. Immutable normal daemon hash remained bdfadc4acaa1776695cf381ce525b6be570c5bc080293e83e18eff2f3f6c8872. No DB, credential, permission or multiUID action, normal-wire activation, merge or deployment occurred.

The next acceptance work is controlled final resource/namespace retirement sufficient for Ended, under the same retained identity and at-most-once obligations. General callback containment, SQL settlement, descriptor/tree lifetime and cooperative HLDJOB pause are still open. No existing retained root may be opened by the older schema16 runtime.
