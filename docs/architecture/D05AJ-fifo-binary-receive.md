# R06/F05: bounded FIFO binary receipt and CL projection

[D05AU](D05AU-keyed-bounded-receive.md), metadata68, adds a separate bounded keyed
HEX receipt and cooperative keyed wait; this FIFO projection remains unchanged.

Decision,2026-10-18, from1f5620e0b5ca66c371cd7d5703315d24f9eaf188.
Metadata60 supersedes the WAIT0-only limitation through
[D05AL](D05AL-fifo-binary-waits.md), retaining explicit OBJID at WAIT0 and the
receipt/storage/cached-buffer contract below.

The original data-queue/ABI requirement did not prescribe an encoding, empty
payload semantics or general CL binary variable layout. This increment chooses
an explicit conservative extension, preserving successful legacy text calls.
It does not claim IBM command/ABI equivalence or complete F05 acceptance.

## Command and storage contract

Metadata58 adds `RCVDTAQ DTAQ(LIB/Q) RCVFMT(*HEX) MAXLEN(n)`. This is FIFO,
nonblocking, sled only. WAIT must be omitted or literal0; KEYHEX, KEYORDER and
PEEK are rejected, including PEEK(*NO). MAXLEN defaults64512 and accepts0..64512
decoded bytes. MAXLEN without RCVFMT(*HEX), unsupported format/backend, changed
OBJID and malformed/ambiguous parameters fail before consumption. No fallback
to another backend, key selection, truncation or skip to a smaller entry.

The head is examined under the same per-path lock as sequence allocation,
insertion, legacy receive and display. An oversized/corrupt head remains queued.
For sled the selected key/value is conditionally removed, then flushed before
returning success. Sequence allocation and insertion cannot interleave between
producers; FIFO follows increasing stored sequence, with possible gaps. Order
of thread response arrival is not an ordering guarantee.

The receipt table has columns DTAQ, ID, SEQUENCE, LENGTH, DATA_HEX, MAXLEN, in
that order. LENGTH counts bytes; DATA_HEX is lower-case exact hex. The message
also contains that hex even when the request's structured flag is false. This
keeps the maximum receipt below the existing1MiB frame limit. C/COBOL callers
use the existing `l400_result_hex_field(0,0,4,...)`, whose length/status are u32;
the accessor copies bytes with no padding or NUL terminator.

Explicit FIFO `SNDDTAQ DATAHEX('')` now enqueues a zero-length entry. Keyed
DATAHEX still requires1..64512 bytes; MSG semantics are unchanged. Successful
empty receipt has CPF0000, LENGTH0 and DATA_HEX empty; an empty queue has CPF0001
and no result rows. MAXLEN0 receives only an empty head. NUL, all256 byte values
and non-UTF8 have no special meaning in this encoding. FIFO format1 and keyed
format2 remain unchanged, with no migration. Legacy RCVDTAQ without RCVFMT
retains its lossy UTF8 message. Legacy/core entries larger than64512 are not
silently truncated or redefined by this bounded interface.

## Failure and retry boundary

An acknowledged buffer-size error from a cached accessor consumes nothing
further: resize and repeat only the accessor. An oversize-head command error
occurs before removal, so an explicitly larger MAXLEN can receive that same
head if it has not meanwhile changed. Empty is also a definite no-effect result.

Mutation/flush failure is uncertain. The operation does not reinsert, retry,
reconnect or consume another entry. All handles sharing the live health state
are stopped after such an error. This flag is **not durable**.
[D05AT](D05AT-dtaq-health-lifetime.md) supersedes the former last-handle-drop
reset: it persists until explicit successful quiescent cache close or new-process
recovery. Reopen then observes actual state without resurrecting the consumed entry.
Optional BerkeleyDB keeps its legacy path and rejects the new binary mode.

A lost reply can follow a committed removal. The native runtime session is
terminal after transport failure and never silently reconnects or replays this
receive. Resubmitting RCVDTAQ in a new session is a new destructive operation,
not a retry token or application acknowledgment. Exactly-once application
delivery, durable deduplication, crash/power-loss recovery and backend-wide
transaction guarantees are not provided by this increment.

## Bounded CL projection

The C backend accepts:

```cl
PGM
DCL VAR(&HEX) TYPE(*CHAR) LEN(512)
DCL VAR(&N) TYPE(*DEC) LEN(5)
RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N)
ENDPGM
```

Both outputs are mandatory, distinct, uniquely locally declared and cannot
alias an input or a program parameter. HEXVAR requires literal CHAR LEN1..2000.
LENVAR requires integer DEC LEN4..18, without decimal places. These retain the
compiler's current character/numeric-text representation; no raw NUL string,
native CL binary/boolean layout or general typed ABI is inferred.

Omitted MAXLEN is floor(HEXVAR capacity/2), at most1000 bytes; an explicit value
must be a literal0..that bound. Dynamic limits, wait or output capacities are
rejected at compilation. The generated call forwards its limit to the server
before removal. It validates the complete cached hex, length, echoed limit and
capacity before assigning either output. Success blank-pads HEXVAR and sets
LENVAR to decoded length. Failure clears HEXVAR to blanks and LENVAR to-1,
including malformed receipts (CPF0006); MONMSG can handle the CPF normally.
No configured runtime returns CPF9898 without local fallback. There is one
receive call, including when extraction fails; a malformed reply cannot undo
a server effect. LLVM lowering is rejected rather than silently approximated.

## Evidence and remaining scope

Core units cover empty/NUL/nonUTF8, exact/over limits, corrupt/keyed rejection,
legacy interoperation, post-flush failure across open handles/reopen and
concurrent producers/consumers. Receipts are recorded under the lock to prove
ordering, rather than sorting thread completion times and calling that FIFO.
Only definitive Empty is retried in the simultaneous producer/consumer test.

`scripts/test/test_fifo_binary_receive.py` compiles and runs real C, GnuCOBOL
and CL against a private runtime. It covers cached buffer resizing without
another consume, successful empty versus empty queue, bounded CL outputs,
MONMSG, malformed replies without partial assignment, real restart,64512 NUL
bytes, legacy text and concurrent authenticated sessions. A private same-UID
Unix proxy drops a real committed receipt: the native second command cannot
reconnect/consume the next entry. Separate kernel UID0/1001/65534 peers verify
USE/CHANGE, revocation, wrong identity, head bound and restart persistence in
the existing offline container fixture. No mappings or host policy are altered.

Final counts, failed attempts and reproduction logs are in the saved environment
at `evidence/fifo-binary-receive-20261018/VALIDATION.json`. Backend breadth,
quotas, general typed CL ABI, migration, backup, fairness, operational retention,
installed Alpine/musl, ISO/reboot, ARM64 protection and full acceptance remain
open. No new tools, dependencies, uploads, provider calls or host changes.

D05AT amendment: health now persists for the backend-cache lifetime, including
last-handle drops between service requests. Recovery requires a successful
explicit quiescent cache-close boundary or a new process, rather than handle
drop alone. Failed close never clears health; see [D05AT](D05AT-dtaq-health-lifetime.md).
