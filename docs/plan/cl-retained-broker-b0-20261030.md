# Retained native private broker B0 — 2026-10-30

The private native CALL broker now borrows the authenticated caller's existing
Resource Job for each RPC. It no longer creates and finishes a Resource Job per
request. The ordinary service fallback passes that same loan through native
execution to the broker. The standalone test adapter owns one outer teardown.

The production broker monitors its owned private endpoint, restores the outer
peer binding, and uses the existing final authority/deadline pin and absolute
frame writer. A failed partial write is not restarted. Typed private return is
recorded once and later requests are rejected.

## Local qualification

The prepared draft `f8cf622` did not typecheck: the Resource loan was missing
from the native `run` signature/call. B0 corrects that connection and extracts
the exact production single-RPC broker for direct testing. Missing neighboring
compile-time fixtures in the isolated source copy were restored from Git.

Five new tests cover:

- A native C client makes two actual framed requests through an inherited
  duplex socket. Both use the same real authenticated Session and Resource Job,
  retain its resource identity and finish only at the outer boundary.
- A closed private peer cannot accept a response; the outer peer binding is
  restored. A disconnected submitter does not replace the private RPC monitor.
- Busy catalog rejection produces no accepted CL output on the retained Job.
- A peer disconnects after consuming only a frame prefix. The production
  writer returns an error, restores nonblocking mode and does not replay.
- Actual CL quotas remain enforced; a typed CPF return is accepted only once.
  The CL-only caller does not acquire an implicit SQL context.

The tests use actual Job, Session, reviewed provider, CL engine and socket types.
The native C client drives the production RPC broker directly. This is not an
end-to-end qualification of native image admission, launcher setup or pre-exec.
An initial test incorrectly assumed catalog contention waited; it was corrected
to assert the actual immediate rejection. Disconnect during partial delivery has
its own separate test and witness.

Results: **189 distinct Rust tests pass**, including the five new cases,
existing mid-execution cancellation/revocation, final delivery, quotas, host,
grammar and wire regressions. Strict production Clippy passes in the same
private default profile. Formatting passes for the three changed Rust files.
Recursive formatting still reports inherited differences in unchanged files;
there is no repository-wide formatting PASS claim.

The rebuilt candidate rlib and own fixture host also pass **224 socket controls**.
The ordinary daemon remains the previous qualified binary. The candidate is an
explicit test host: both ordinary and new-core default wire gates stay closed.
Three fixture runtimes exit zero, their owned socket/work directory is removed,
and no database or credentials are created. This adds no PostgreSQL acceptance.

## Budget and boundaries

The new measured execution window closed at **129.031 / 300 seconds**, including
failed attempts and fixture closure. Initial free space was 5,959,942,144 bytes;
sampled maximum growth was 234,074,112 bytes, below the 512 MiB limit. Final free
space at closure was 5,958,189,056 bytes. All 704 protected hashes match. Existing
stable output paths were reused; no pruning or host permission changes occurred.
Empty test staging directories were retained rather than pruned.

Profile: private Rust 1.99.1, default userspace, opt-level 0, debuginfo 0,
embed-bitcode disabled and existing verified dependency graph. This is **not**
standard Cargo/staticlib, release or CI qualification. The cumulative window is
closed; its unused time is not a new independent test authorization.

Normal wire remains closed. No batch opt-in, real ENDJOB, multiUID, new SQL gate,
normal-daemon replacement, merge or deployment is included. The prepared ENDJOB
characterization stays outside this B0 source change and execution selection.
The remaining executor/hold/recovery and second-UID prerequisites are recorded in
the [operational acceptance proposal](cl-operational-acceptance-proposal-20261030.md).
See also the [machine-readable B0 summary](cl-retained-broker-b0-20261030.json).
