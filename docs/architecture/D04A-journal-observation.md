# R07/F06: committed journal observation

Decision, 2026-10-18: introduce `L400DSPJRN FILE(lib/file)
FROMSEQ(1) MAXENT(128)` as a Linux/400 extension at L2/partial. This is the
first administrative observation increment of R07, not IBM `DSPJRN` or
`*JRN`/`*JRNRCV` administration. No catalog migration is required.

Only a permanent PostgreSQL PF is accepted. Every call checks the current
object binding and current `*ALL` authority in the same read-only, repeatable
read administrative transaction as the journal query. LF, QTEMP, missing,
replaced, unauthorized and unconfigured data services fail explicitly. The
job's restricted SQL connection and journal RLS are unchanged. Uncommitted
changes, including the caller's, are excluded; journal rollback remains atomic
with record rollback. The call does not commit or end the job transaction.

The result contains at most 128 rows of metadata: sequence, object ID, current
library/file binding, member, RRN, operation, stored SQL actor role, transaction
ID and UTC observation timestamp. No record images are exposed. The stored
role is not a durable Unix identity; it must not be reinterpreted through NSS
or a guessed UID after the role has been dropped. Current library/file names
are not historical names at the event time. Deleted files are not selectable.
Metadata is bounded and validated before returning; malformed data fails the
whole call instead of silently omitting entries.

`FROMSEQ` is an inclusive positive signed-64-bit allocation sequence; `MAXENT`
is 1..128. A second result table reports the count, whether more entries were
visible and the next `FROMSEQ` for that snapshot. Sequences can have gaps after
rollback and are allocated before commit. An older allocated sequence can
commit after a later one has been returned. Repeated calls have independent
snapshots: the next value is an inspection aid, **not a commit watermark,
replication cursor or recovery checkpoint**. Clients requiring completeness
must re-inspect earlier ranges. Timestamps are observations, not commit times.

Still pending in R07/F06: journal/receiver object lifecycle and binding,
rotation, retention, historical identity provenance, consistent recovery
checkpoints, replay, transactional backup/restore and crash certification.
This increment does not close R07, G06, ISO or full-profile acceptance.
