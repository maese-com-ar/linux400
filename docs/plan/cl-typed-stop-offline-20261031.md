# Typed owned-stop draft — offline review, 2026-10-31

Base: `ae9980533f7a9e7fa06d5b9c15598bf2929e9790` (limited E2 interruption).
This delta is uncompiled and unqualified. The normal daemon/wire remains closed.

## Implemented draft

- The real Control issues an opaque in-memory request only after durable Ending intent. A new Control has a distinct identity; replayed text/CPF/EOF cannot produce a receipt.
- An RPC binds its actual authenticated Resource Owner. An immediate owned stop can propagate as a typed CL error at an actual Context checkpoint. The generic JobPort helper cannot publish an exit receipt.
- The actual Context records an engine exit only after the real engine returns and its local frames reach zero. The private broker can record a recognized stop without delivering a success response. Earlier uncertain RPC failures, observed daemon shutdown/deadline/peer loss and counter imbalance remain failures.
- Resource finish is still called exactly once at the existing outer boundary. Its report records acquired Resource teardown/retention, outstanding SQL state and display poison. Session and QTEMP close remain explicitly pending. No transaction, cleanup callback or scheduler settlement is added to Drop.
- Recognized stop is not idle: new RPC and process-only HLD acknowledgement remain rejected. Worker settlement is unchanged and remains Interrupted after the abort. No Ended promotion or cooperative pause is implemented.

## Static review findings / remaining implementation

1. Current IMMED signals the owned child immediately. Its private socket can close before the engine acknowledgement is collected. Such a race must stay uncertain; owned intent alone cannot authenticate EOF. This delta deliberately does not delay, replace or weaken the existing signal path. A future bounded stop/drain/cleanup handshake needs separate design and actual lifecycle proof before any Ended acceptance.
2. CNTRLD intent is recorded but does not manufacture an immediate stop acknowledgement. Application cleanup, DELAY semantics, SQL rollback/cursor handling, Session/QTEMP teardown and failure/recovery rules are still absent. Resource boundary diagnostics are not full job cleanup.
3. The typed acknowledgement is per live Control/invocation and is not persisted. Restart recovery remains conservative. Failed signal or durable-write paths must never be represented as successful termination.
4. Five new protocol/counter unit tests are written, not executed. Positive actual Context/provenance, deadline/peer/cross-Job rejection and teardown-error integration tests still need implementation/calification. Existing E2 evidence belongs to the base only.

## IBM i contract

IBM documents controlled ENDJOB as an opportunity for application cleanup with DELAY, and immediate ending as a distinct system termination/cleanup path. A Unix child death does not prove that complete contract. HLDJOB applies to a job's threads; rejecting a busy service loan is not full pause/resume.

Primary contract references already reviewed:
- https://www.ibm.com/docs/en/i/7.5.0?topic=e-end-job
- https://www.ibm.com/docs/en/i/7.5.0?topic=h-hold-job

## Next grouped qualification proposal (not executed)

Use one fresh window of at most 180 accumulated seconds including shutdown. Compile the exact draft with the existing private Rust 1.99.1/default opt0 debug0 rlib profile, strict production Clippy and changed-file format; run the five new state units plus the existing CL/resource/cancellation/service-activity regressions that create no native controls, then the no-control socket fixture. No standard Cargo/staticlib/release/CI claim follows from this profile. No ENDJOB/HLDJOB signals, database, credential, multiUID, permission change or pruning belongs to this minimal window. No publication is included.

Retain the independent base commit and immutable normal products. Avoid another full source snapshot: stage a private candidate branch/tree in the existing checkout after checking it is clean and pin its exact tree, preserving the base via independent refs. Reuse the existing mutable candidate output paths; never mutable hardlink/symlink aliases or fabricated Cargo fingerprints. Initial free disk must be at least 5.5 GiB before each build; maximum growth stays 512 MiB, proactive stop 480 MiB, final free floor 5 GiB and reserve above 2 GiB. Estimate 384 MiB transient peak (E2 measured 223 MiB; not a general rebuild bound). Aim for at most 8 MiB net retained growth. If preflight fails, do not compile or prune. Budget changes require a new decision.

After typechecking, prepare the real positive and negative Context/stop-handshake cases before proposing a separate owned-process control window. No preapproved signal test or Ended promotion is implied by this document.
