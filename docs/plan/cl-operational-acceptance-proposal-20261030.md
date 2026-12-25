# Operational acceptance proposal: retained CL, ENDJOB and real UIDs — 2026-10-30

Status: prepared, not executed. Runtime code pin `ec83d65cf977b61c12cd8223bc3eb34b85a53526`
remains the last qualified implementation. Its cumulative 300 s compile/test block
closed at 292.668 s. No new Rust/C build, runtime fixture, signal, database, credential,
UID transition or permission change was executed in this preparation. Syntax and
patch-applicability checks are not product acceptance. Normal wire stays closed.

## Findings that change the gate

1. Candidate direct ingress is set on live connection Sessions. The batch worker
   creates a new authenticated Session and does not copy that opt-in. Enabling
   it blindly is unsafe: `Control::end` requires owned process groups, while
   Running/Ending/Completed scheduler records require a real ProcessIdentity.
   A bare service-thread CL call has no such child. Never register the daemon PID
   or invent a process identity to make the state or an ENDJOB test pass.
2. The native private-channel broker currently calls the one-shot
   `execute_request`, which creates and finishes a new Resource Job per command,
   then writes the reply directly. It cannot witness the retained ingress and
   final-delivery contract merely by wrapping it in a native C caller.
3. Holding an OS child does not suspend CL executing in the service thread.
   Runtime HLD/RLS must have a defined cooperative contract or reject before a
   false hold acknowledgement. A live process or a constructor barrier is not,
   by itself, proof that cancellation occurred inside the CL engine.
4. In-process own native execution requires matching real/effective/saved
   process UID/GID and caller groups. A different-UID peer must currently reject;
   positive multiUID native acceptance needs a supported isolation architecture,
   not a weaker identity comparison.

Sources: [candidate propagation and connection](../../libl400/src/service/mod.rs),
[batch control/worker](../../libl400/src/service/batch.rs),
[scheduler state invariants](../../libl400/src/scheduler.rs),
[private broker](../../libl400/src/service/call.rs),
[native identity barrier](../../libl400/src/service/own_services.rs),
[namespace guard](../../libl400/src/service/peer_namespace.rs).

## IBM i contract boundary

IBM describes controlled ending as allowing cleanup and immediate ending as a
different termination mode. Its ENDJOB authority is the job user identity or
*JOBCTL; an acknowledgement must not be confused with observed completion.
See [ENDJOB](https://www.ibm.com/docs/en/i/7.4.0?topic=ssw_ibm_i_74%2Fcl%2Fendjob.html)
and [job command authority](https://www.ibm.com/docs/en/i/7.6.0?topic=commands-job).

Linux/400 currently accepts numeric durable JOB and OPTION only. Its control
permission is owner UID or a verified *ALL job-queue grant. That is not a complete
*JOBCTL model. DELAY, full qualified IBM job names, JOB(*), spool disposition,
commitment cleanup and interactive job control must not be inferred from the
existing Linux signals. Keep unsupported forms rejected and current scope explicit.
Primary indexed IBM material was readable; direct opens of the 7.6 ENDJOB/security
pages returned 403 and were not retried. No proxy or permission change was used.

## Minimum next functional block: B0 retained broker

A private three-file draft uses the caller's existing Resource Job in the native
broker, monitors only the owned child channel and reuses the committed delivery
pin/absolute-frame writer. The ordinary connection calls the integrated entry;
a standalone test adapter owns one outer teardown. It adds no batch opt-in,
executor schema, UID change or normal-runtime activation. One uncompiled
characterization test rejects ending or certifying success for an unregistered
process attempt. The draft is syntax-checked and applies to the code pin; it is
not typechecked or tested and is not published as implementation.

The next actual qualification should prove:

- Two inherited RPC requests retain one real Job/resource identity and one
  outer teardown; no Session clone or fresh Job per request.
- The private child's disconnect cancels its in-flight work without binding
  batch lifetime to the submitter's interactive socket.
- The same late authority/deadline checks and partial-frame no-replay rule apply.
- Resource binding still rejects a later legacy ELF/second SQL context.
- No new SQL acceptance is claimed; PostgreSQL remains outside this block.

Proposed new measured window, not a reset of the closed one: maximum 300 s,
initial 5.5 GiB, growth 512 MiB, proactive stop 480 MiB, final 5 GiB and reserve 2 GiB.
Estimated peak 320 MiB and retained delta 16 MiB, using existing stable product/test
paths. These are estimates to recheck against actual preflight, not measured PASS.
Stop on the existing limits. No new cleanup is authorized. Current space was
about 5.56 GiB during this read-only preparation.

A targeted existing ENDJOB process regression can be included within that window:
`service::batch::execution_lifecycle_tests::endjob_reaps_held_worker_and_recovers_ended_history`.
Bound it to 60 s/64 MiB and use only its owned namespace/process groups. It reuses the
core test executable but its isolated fixture compiles a small C utility once per
process; it is not a no-build test. Native authentic boot identity and only owned
child stat/status reads must be available. Stop if unavailable/denied; do not use
denied fd/maps/exe routes, copied identities or an Oracle bind workaround.
Passing this case qualifies owned-process control, not direct CL ENDJOB.

## ENDJOB direct-CL acceptance remains a product gate

After B0, design the actual supported execution owner before routing batch CL.
An integrated owned C/CL caller can use the existing physical process model only
if the retained broker, live owned executor/session binding and candidate opt-in
are connected without the one-shot legacy path. Bare in-process CL needs a separate
managed-executor/state/recovery contract; a daemon PID is not that contract.

Before a positive gate, define HLD/RLS behavior, controlled versus immediate
termination, recovery and a deterministic engine-entry witness. Do not rely on a
sleep/race, a submit acknowledgement, a constructor barrier or merely Running.
Then observe real ENDJOB intent, CL cancellation, owned-child reap, durable terminal
result and absence of accepted stale output. Unknown completion stays interrupted
for inspection; never auto-replay an uncertain job. Interactive UUIDs are not the
existing numeric scheduled-job reference.

## Real multiUID prerequisites and approval boundary

Current execution is one UID/GID. The command tool has no run-as parameter, and
no authorized second-account runner has been established. Existing synthetic
peer-mismatch tests are negative unit evidence, not a second kernel identity.
Before an executable request can be approved, resolve an existing UID B, an
existing shared group and a supported same-Cloud runner. Do not guess nobody or
create a user/group as a shortcut.

Any required credential transition/shared fixture access needs separate scoped
authorization. A possible reviewed layout is a dedicated 0750 shared socket parent,
0660 socket and 0700 daemon-owned data root, using a named existing group. No change
to existing host paths, accounts/groups, ACLs, capabilities, world-open modes or
namespace guard is covered. The current private 0700 fixture cannot prove a
native authorization denial for UID B if transport access fails first.

Create each client connection after its actual identity is established and verify
SO_PEERCRED plus NSS. Client USER fields, manually assigned Session.peer or a
socket inherited from before a UID transition do not count. Separate metadata
authentication, cross-owner controls and native CL behavior. A different UID must
currently be refused for same-process native execution; successful per-UID
separate-daemon/root isolation would not prove one-catalog multiUID support.

## Authorization and next decision

Source review, private draft code, static checks and documentation fit the current
scope. A new measured execution window is needed before B0 runs; the exhausted
window stays closed. Ordinary same-UID tests need no invented human gate once a
valid budget exists. ENDJOB integration requires product work, not new privileges.
UID transitions/shared access require resolved targets, a supported facility and
new explicit authorization. Normal runtime rollout/deploy, new PostgreSQL or
credentials and cleanup remain outside this proposal.
