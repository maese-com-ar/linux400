# R06/F05: cooperative binary FIFO wait

Decision,2026-10-18, fromeb81695151b89221b901b0be5b19e343d8867245.
Complete the original R06/F05 persistent DTAQ wait/cancellation circuit for the
explicit binary FIFO receipt. Reuse the existing finite WAIT0..30 seconds and
service cancellation. This extends D05AJ; it does not define new scheduling,
retention, fairness, identity-migration or application acknowledgment policies.

Metadata60 permits `RCVDTAQ DTAQ(LIB/Q) RCVFMT(*HEX) WAIT(n) MAXLEN(m)` through
the authenticated shared service. WAIT defaults0; valid integers0..30. Negative,
unbounded and larger waits fail before receipt. Direct local adapter use still
rejects nonzero WAIT. Sled FIFO only, unchanged MAXLEN0..64512, no KEYHEX,
KEYORDER or PEEK. Explicit OBJID keeps its reviewed WAIT0-only contract.

The service captures the resolved path and stable identity under a catalog
read lock. Each nonblocking attempt revalidates library USE, object CHANGE,
type/layout/identity, kernel guard and pending filesystem recovery. Only typed
`DtaqError::Empty` is pending. Timeout, oversize/corrupt head, authority/identity
change, storage/flush error and cancellation never become an empty retry.
There is no string matching of backend diagnostics or compensation/reinsertion.

The queue and catalog guards are released between empty attempts; polling is
at most every10ms until the finite deadline. Administrative grants/revocations
can therefore obtain their catalog write lock during the wait. Catalog busy
at an attempt returns CPF3202 before executing it, without automatic busy retry.
Permissions and identity are checked again if the next attempt runs. A missing,
renamed or replaced target cannot redirect the waiter to another object. The
captured session identity/library context is not replaced with a new session.

An empty WAIT0 returns CPF0001; nonzero empty deadline also returns CPF0001 with
no rows. Empty payload remains a successful length0 receipt. A waiting receiver
can consume only the current head within MAXLEN; an oversized head returns an
immediate error without skipping it or reserving a future delivery. Only a
successful conditional removal followed by flush produces the existing six
receipt columns; the C/COBOL ABI and binary format do not change.

This is a queue-wait deadline, not a hard execution/I/O deadline. Preparation,
filesystem I/O or an already-started attempt may take longer. No real-time
latency or fairness guarantee is inferred from fixture timings.

The existing worker's cooperative cancellation observes daemon/job stop,
outer CALL deadline and full initiating-peer disconnect. A cancellation
observed before mutation is CPF9898, including inside the bounded core receive.
Write half-close remains allowed so the client can receive its final reply.
The cataloged CL CALL probe uses the inherited channel and caller job, rather
than silently opening a second session. No new worker, persisted wait registry
or restart adoption is introduced; a stopped waiter is not replayed.

Disconnect after the last cancellation check/removal is still a lost-ACK race:
the effect can be committed even if the client never receives it. The native
session remains terminal on transport failure. Another RCVDTAQ is a new
destructive operation, not a deduplicated retry. Cache-lifetime poison (D05AT)
and uncertain flush handling add no durable recovery marker or
exactly-once application guarantee is added.

CL C HEXVAR/LENVAR accepts literal WAIT0..30 while retaining its declared
capacity, MAXLEN sent before the effect, complete receipt validation and
blanks/-1 failure outputs. Timeout and cancellation participate in normal
MONMSG processing. Dynamic/unbounded waits and LLVM lowering remain rejected.
Legacy text and keyed waits retain their previous contracts; this increment
does not certify their catalog-lock release/revocation timing or wait registry.

Evidence uses synthetic private roots and cached tools. Unit tests check typed
empty versus error, current authority/identity, core cancellation CPF and literal
CL limits. Native C/COBOL/CL cover delayed binary/empty delivery, cached resizing,
timeout without orphan consumption, concurrent consumers, explicit OBJID,
oversized head, identity change, full disconnect with actual QTEMP cleanup,
half-close, service stop/restart and inherited CL CALL. Real peers0/1001/65534
revoke a live wait, read the untouched future entry and consume after restoring
CHANGE. The full binary FIFO regression retains lost-ACK/no-replay and malformed
receipt coverage. No mappings, credentials, host security or infrastructure change.

Final counts, attempts and reproduction:
`evidence/fifo-binary-waits-20261018/VALIDATION.json` in the saved environment.
ISO/Alpine/musl, protected ARM64, application recovery, operational cgroups and
F05–F13 acceptance remain open. Same-namespace peers do not replace the blocked
positive PostgreSQL cross-namespace matrix. No new tools, uploads or GitHub calls.

[D05AT](D05AT-dtaq-health-lifetime.md) extends poison across temporary-handle
drops between polls/requests until explicit successful quiescent cache close or
fresh-process recovery. This changes no WAIT/receipt/authority contract.
