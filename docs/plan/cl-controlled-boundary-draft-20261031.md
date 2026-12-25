# Controlled-stop boundary — tested component, publication contention still open

A controlled request racing an in-flight CL validator used to interrupt it with a generic error, losing the typed engine-stop proof. The trusted candidate now arbitrates admission with the actual Resource Context. A busy validation/effect rejects before intent; an admitted request excludes new validation/effects until its durable intent and cancellation flag are published. Normal wire/daemon activation remains closed. This qualifies a private no-SQL component, not general IBM ENDJOB, complete cleanup, Ended or cooperative pause.

## Current consolidated static review

The [complete static model and integral proposal](../architecture/cl-controlled-stop-review-20261031.md) supersede the earlier per-case qualification plan. The consolidated candidate also covers caller alias mutation, deadline visibility under metadata contention, current receipt/quiescence/escalation checks, pre/post-disposal grace and exact-path after-rename recovery tests. It has not run metadata/Clippy/build/doctest/Rust/native/socket validation. Existing counts below remain historical component results. The proposal is one600s window, not authorization to execute it or a reset of prior accounting.

## Resulting contract

The actual Control Signal and retained Context share a live Gate, never serialized. Initial validation, engine checks and complete precheck/effect/postcheck hold reader leases. No Gate mutex or new Control/catalog lock remains held while executing a Host effect. Only a live actual engine can admit a request. Final engine retirement occurs under its final boundary; admission rechecks live-engine/failure state after observing the last reader release.

Validation/effect first returns typed BoundaryBusy before preservation, durable intent or cancellation. Intent first excludes entry while publication is pending, bounded by the existing finite host deadline and the original monotonic grace captured before snapshot preparation. There is no new timeout, grace reset or wait in the passive witness. Preservation is armed under admission metadata before Publishing is visible, including DELAY0. Generic identity/authority/effect/ambient errors are never converted to a typed stop.

A successful body performs one final owned-stop check before its return observation and local-frame retirement. Engine unwind or unknown final exit remains sticky failure. A committed intent and cleanup acknowledgement are separate: publication confirms the known durable request even if the engine expired meanwhile, while failed remains set and every receipt/cleanup gate still rejects. A failed persistence operation is not confirmed or retried.

The native consumer retries only the actual typed pre-intent Busy. Every rejection must leave scheduler bytes, preservation/cancellation/ending flags and the authentic live primary unchanged. Generic/uncertain/accepted outcomes are never retried. Accepted requests retain the original strict checks: actual engine body and typed stop, loan release, one-shot Resource close, original child reap, retained namespace and Interrupted. No Busy or Requested recovery is counted as positive cleanup acceptance.

## Validation, 2026-10-31

PASS422 distinct selected Rust tests, including five deterministic Gate tests, actual Context provenance in immediate/controlled modes, scheduler migration/recovery, CL/resource/authority/alias/quota/delivery and preservation/unwind regressions. Modes within a test and repeated runs are not added to that count. The deterministic cases cover validation/effect first, intent first, nested readers, typed Busy and unchanged preservation, no entry before publication, one-shot admission, uncertain publication/unwind, zero grace/final retirement and known durable publication after an expired engine without a cleanup receipt.

Actual native own-process preflight, positive controlled request and separate zero-delay gate passed after the final correction. The positive case checked457 pre-intent Busy rejections before accepting one request; the zero case checked28. These are verified rejection observations, not additional tests. Positive cleanup reached SessionRetained then Interrupted. Zero retained the uncertain namespace with no cleanup claim/replay. No Ended receipt was produced.

Corrected test metadata, private default core/rlib/fixture-host builds, strict production Clippy (-D warnings) and changed-file format passed. The final native gates and Context tests ran against the corrected test binary. The broader regressions ran before the final one-branch publication/expired-engine correction; the new five-case unit suite and actual positive/zero native gates specifically requalified that correction.224 no-DB socket controls passed with exits0/0/0 and fixture removal. Ordinary socket phase uses the updated fixture Service, not a replacement of the immutable normal daemon.

Profile: Rust1.99.1/default opt0/debug0/embed-bitcode=no with existing verified dependencies. This is not standard Cargo/staticlib/release/all-targets/CI or installation acceptance. Prior421Rust/224socket evidence belongs to the earlier checkpoint and is not added here.

## Failures retained and closure

The first extension zero-delay case failed its original request-confirmation assertion: the intent was durable but the expired engine poisoned the live gate before publication confirmation. The correction confirms that known commit without clearing failure or minting a receipt. Five deterministic tests, actual Context cases, fresh native preflight/positive/zero, Clippy and rebuilt consumer passed afterward. The original assertion and failed log remain; no uncertain job was replayed. Earlier generic-error/intermittent typed-stop failures also remain archived.

Original accumulated consumption261.388s was retained; an explicit120s extension raised the total ceiling300→420s without resetting history. Final consumption378.941s, of which117.553s belongs to the extension. Peak growth241061888bytes stayed below512MiB; fresh5.5GiB was required before each build. Closure free capacity5908746240bytes.704 protected hash entries (702 unique paths), immutable baseline and final build/source pins passed verification. All own fixture processes closed and disposable socket data was removed. No DB, credentials, multiUID, permissions/security changes or pruning.

## Blocking publication review finding

Before push, static adversarial review found one remaining interleaving: Admission::published still takes phase.try_lock after a successful durable commit. A worker holding the short metadata lock can cause a request error despite that known commit. The current five deterministic tests do not cover publication under metadata contention. The test results above are valid component results, but do not establish stable overall acceptance; nothing is published until this interleaving is corrected and qualified. A subsequent offline draft now replaces that final lock acquisition with a one-shot release/acquire publication bit and adds a sixth deterministic case holding the worker metadata lock while publication completes. The failed bit is never cleared. This corrected draft is not typechecked, compiled or executed; all tests above belong to its parent tested-component checkpoint. No native/production activation or publication follows from the draft.

## Remaining gates

General busy-request scheduling and full IBM controlled-ending semantics remain unqualified. Busy is a rejected request, not a deferred accepted intent. Arbitrary in-process callback preemption/isolation, descriptor/tree-based namespace release, cache/writer retirement, existing-root recovery/rollback, powerloss, SQL cleanup, full process-tree/multiUID/kernel enforcement, terminal Ended and cooperative pause remain open. Normal wire stays closed. Source rollback uses preserved refs; the older schema16 runtime must never open retained/admitted schema18 roots. No merge or deploy.
