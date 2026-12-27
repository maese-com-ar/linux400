# Messages, queues, areas and spool

**Waimanu Linux® distribution**

These facilities use the authenticated [job](jobs.md) and [catalog](runtime.md).
They persist different facts. A reply records an operator decision. A queue
receive can remove bytes. An output claim can precede delivery. Recover each
according to its recorded state before repeating a command.

## Operator messages

[The message store](../../libl400/src/messaging.rs) serializes decisions.
[The service](../../libl400/src/service/messages.rs) binds profile, UID and
job to the peer. It rechecks library access, queue ID and current authority
at each decision. A granular sender can have object operation and add rights
without read or reply rights. A read requires object operation and read.
An operator reply requires use and add. Removal requires separate authority.

| Operation | Durable meaning |
| --- | --- |
| `SNDPGMMSG` | Supply `TOMSGQ`, a request `KEY` and `*INQ`, `*INFO` or `*DIAG`. Reusing a key with conflicting content or kind fails. Only inquiries accept replies. |
| `DSPMSG` | Inspect visible entries by queue and optional message number. Filter on type, attendance and minimum severity 0–99. Narrow the selection if a response exceeds the frame limit. |
| `SNDRPY` | Bind a unique reply to the original inquiry. Preserve the decision and reply key. |
| `L400WAITMSG` | Return the sender's own result with `WAIT(0..30)`. Pending, timeout and answered are distinct. Other operators cannot obtain this channel through queue read rights. |
| `RCVMSG` | Default `RMV(*NO)` reads without acknowledging. Explicit consumption requires `RMV(*YES)`, a numeric `MSGKEY`, a request `KEY` and neutral filters. Confirming attendance is separate from physical removal. |

Waiting releases locks between polls. A reply, revocation or catalog change
can proceed. Recheck cancellation, identity, service policy and the caller's
remaining deadline. A timeout cannot delete the pending inquiry or resume a
lost application process.

[Message files](../../libl400/src/service/message_file.rs) support bounded
definitions and explicit UTF-8 variables. Validate the file, message ID,
variable count and expanded byte length before dispatch. A resolved escape
can propagate as a CPF result across a call to a matching `MONMSG` handler.
An escape is distinct from a durable inquiry. A queue referenced by active
or retained state cannot be assumed empty when its evidence is missing.

The store limits live records to 4,096, individual queues to 64 and state
to 16 MiB. Retired decisions have their own 4,096-entry bound.
[Reviewed retention](../../libl400/src/messaging/retention.rs) protects the
newest `KEEP(0..64)` attended messages first. An optional `BEFORE` cutoff
uses the first durable acknowledgment time in Unix milliseconds, strictly
before the cutoff. Unknown times stay protected. Removal preserves the
identity and deduplication decision without retaining the body and reply.
There is no automatic key expiry or eviction.

## Data queues and data areas

A [data queue](../../libl400/src/dtaq.rs) carries binary payloads. FIFO
preserves arrival order. A keyed queue takes a fixed 1–256-byte binary key
and supports `EQ`, `NE`, `LT`, `LE`, `GT` and `GE`. Choose the lowest
qualifying byte key, then FIFO among equals. No locale collation applies.

| Limit | Contract |
| --- | --- |
| `CRTDTAQ MAXLEN` | Optional immutable 1–64,512 bytes per entry. |
| `MAXENTRIES` | Optional 1–4,096 live entries. |
| `MAXBYTES` | Optional 1–8,388,608 live payload bytes with explicit entry count. Check both under the queue lock. |
| `RCVDTAQ RCVFMT(*HEX) MAXLEN` | Receive bound 0–64,512 bytes. Check the selected entry before peek or removal. An oversized head stays in place. A zero-length payload differs from an empty queue. |

Peek requires `*USE` and consumption `*CHANGE`. In a bounded wait the service
pins path and queue ID, releases the catalog lock between polls and checks
authority and cancellation again. Only an empty result permits another poll.
An explicit `OBJID` requires a zero wait. Preserve the original receipt when
sizing or extracting binary results in a language binding. A lost reply
after removal is uncertain. A persistence failure must remain visible across
reopens in the same runtime. Inspect the queue before attempting recovery.

[Data areas](../../libl400/src/service/data_area.rs) are typed catalog objects.
`*CHAR` has a length of 1–2,000 and supports bounded slices.
`*LGL` uses the complete one-position value. `*DEC` requires explicit
`LEN(precision scale)` with precision 1–63 and scale 0 through precision.
Read and write the whole decimal. Normalize sign and zero without floating
point or implicit rounding. For example `+0001.2` becomes `1.20` at scale 2.
Use `DSPDTAARA` to inspect and `RTVDTAARA` for program retrieval.

## Spool, output ownership and recovery

[Spool admission](../../libl400/src/service/spool.rs) checks current queue
identity and authority. `L400SPOOL` accepts inline text.
[Report output](D07AL-prtf-layout.md) reaches the same store through a
validated renderer. Admission requires queue `*CHANGE`. Own reads require
`*USE` and own changes `*CHANGE`. Controlling others' files and holding a
queue require administrative authority.

- `WRKSPLF` lists authorized output. `DSPSPLF` reads by durable number.
  Individual holds and queue holds are independent. `CHGSPLFA` changes
  either status or destination. Only ready or held files can move.
  Preserve producer, original admission queue, number, digest, request
  key and individual hold. The new queue's defaults apply to new files.
- [Writers](../../libl400/src/service/spool/writers.rs) claim eligible output
  before calling the synthetic destination. Associate a returned receipt
  with its exact claim. Retain interrupted work for reconciliation. A
  retained item without a receipt remains readable and cannot be dispatched
  again. Authorization to change queue ownership cannot rewrite a historical
  writer's identity. Physical printer delivery remains outside this driver.
- A retention deadline permits explicit deletion after expiry. It never
  schedules deletion. Use a reviewed file number and confirmation. Inspect
  unresolved claims before export, backup, rename or restore.

The component tools `l400-{spool,message,dtaq,dtaara}-backup` operate on
quiescent state. Preserve allocators, identities, definitions and referenced
objects as a coherent set. Validate queue and library dependencies before
publication. A component capture does not include external delivery effects
or a database checkpoint. For coordinated recovery use [the system
procedure](../BACKUP_RESTORE.md).

## Checks

Run `cargo test -p l400 --locked messaging` and
`cargo test -p l400 --locked dtaq`. In `scripts/test/`, check
`test_authenticated_messages.py`, `test_message_selection.py`,
`test_message_ack_time_retention.py`, `test_message_file_escape.py`,
`test_binary_data_queue_abi.py`, `test_dtaq_byte_capacity.py`,
`test_decimal_data_areas.py`, `test_authenticated_spool.py` and the respective
component and library restore suites. The installed messages and writer
probes tie these behaviors to a candidate disk.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
