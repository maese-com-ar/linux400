# Original lifetime on escaping LogicalFile handles 20261111

Base35e974ed09ef40becc2abed489d8893096edf4f4 is now published:19 reviewed
commits fast-forwarded from987dca22 on the existing maese-com-ar/linux400 WIP,
verified by Git and PR17 metadata, still open/draft. No body mutation, formal PR
approval, merge, tag, deploy or manual CI. Workflow filters exclude WIP push and
PRdevelop; no CI PASS is inferred. New LF code is separate, local and unqualified.

LogicalFile has two actual resources: its LF catalog object and the PF backend
that stores its sled index (or regular-file native BDB resources). Constructors
capture two issued reservations from the same original runtime scope. They hold
real descriptors and original leases after the storage enum, including the
borrowed-PF constructor path. Open requires a currently authorized PF and LF,
and rejects a foreign base path before opening its backend. Metadata does not
mint authority. No existing standalone cache entry or handle is adopted.

Bound operations scope themselves with the original capability, observe both
resource identities, original base/backend attributes and current object
permissions. Public name/base/backend fields cannot redirect the backend or
filter source. Persisted origin changes latch refusal; regular authorization
changes are checked live without granting rights from lifetime ownership.
The only initializing state is private and cannot escape a successful constructor:
seeding requires source PF Use and target-library Change, then catalog publication
must finish before a regular authorized LF is returned. Constructor errors retain
partial effects and resources rather than replaying or erasing them.

A bound alias selects the canonical, descriptor-backed LF name, so it cannot
create a different index just because the lookup has another basename. Filters
are read from the actual LF object, including when it is in a different library
from the PF. Standalone use remains outside runtime scope; a standalone handle
cannot enter an original runtime scope. This preserves the existing embedding
boundary; it does not certify raw APIs as an authenticated service.

Twenty-one tests are prepared, not executed: actual create/open, surviving handles
and shared clones after PF/Session/cache loss, original-owner revocation, cancelled
IO, public/persisted origin changes, both resource substitutions, root/lock
replacement, wrong owner/foreign source, constructor error release, standalone
admission, cross-library filters, canonical aliases, current object authorities,
unwind and default-backend thread transfer with bounded channels. Local sharing
uses Rc under native BDB and Arc otherwise; thread transfer is default-only,
matching the preexisting non-Send native pointer type. No native BDB test or
unsafe Send/Sync is introduced. Four additional direct LF regressions are selected
along with the85 previously affected cases; historical PASS is not transferred.

DTAQ is deliberately a separate next gate: health registration precedes cache
acquisition, explicit close holds the cache and the health registry, and waits
must observe revocation/cancellation without losing data or resetting poison.
It needs its own order/lifetime/error tests, not a field appended under LF scope.

RetainOnly continues. Physical identity and captured base/backend observations
are not atomic with IO, ACL/metadata changes or external namespace races. Partial
PF/index failures after eviction remain possible and are not replayed. Raw
Db/Tree, DTAQ/global owners, complete catalog-generation/durability recovery,
SQL/active native compilers/real workers/normal wire/Ended/destructive retirement
remain unqualified. No old runtime runs on a retained root, no4bb1f7e material
is adopted or rerun. Keep source/config/SDK/Git and last valid backup chain;
remove only new recoverable outputs after closure and external preservation.
