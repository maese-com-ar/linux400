# Original CHGOBJD TEXT producer — 2026-11-12

Base314ba5779d58ea172cb73ddb20904078faad94ef. This increment connects one
actual producer: catalog::execute CHGOBJD, filesystem objects only, to
filesystem::change_text_as_original. Database-backed CHGOBJD, other generic
attributes producers and legacy replay helpers are unchanged and unqualified.

## Original authority and actual resources

Service::bind captures pending/audit directory descriptors exactly once in the
original lifetime owner, immediately after RetainOnly admission under its real
root lock and before socket probing/managers. An old fixture lease or a context,
pathname, UID, count, digest, OBJID or journal cannot reconstruct those anchors.
The original catalogue also owns a nonblocking text-producer mutex; clones and
sessions share that same gate, not a registry keyed by a reconstructed path.
Owner Drop only revokes admission; it does not block on callbacks or mint close.

The producer requires the actual runtime lease and authenticated context, pins
object and logical-library descriptors, and verifies the expected OBJID through
the held object FD. Library objects retain QSYS as their authorization library;
physical parent(root) does not substitute for it. Object All/library Change and
the original context/profile/UID/groups/QTEMP are rechecked. Origin/identity,
root/lock, journal directories, hardlink refusal, cancellation and permissions
are checked around phases. Observed catalogue-directory substitution revokes
the original permanently; restoring a pathname does not revive it. Descriptors
and local journal state die before the original lease. No whole-backend close.

Only TEXT, CHANGED and a missing ID may be planned. All before-values are read
from the held descriptor. Metadata writes use that descriptor, with preimage
checks and current authority before each effect and checks after it. A final
readback is an observation, not continuous integrity or an IO transaction.
The legacy 256-Unicode-character text limit is preserved, not changed to bytes.

## Own journal publication and partial evidence

The record remains the existing Operationv1, one Attributes action with original
device/inode, actor/job label, before and planned values. Pending next0 is kept
unchanged throughout effects. Any opaque pending entry blocks new attempts;
the original directory is enumerated through a fresh fd-relative open description
(no shared stream offset or /proc descriptor path). No replay/reset or adoption.

All new temporaries are exclusive, NOFOLLOW files in the original directory,
mode0600. Writes/sync and renameat2 NOREPLACE are FD-relative. Temporary and final
names must still denote the original inode and exact bounded payload, before
and after publication; intent is verified again before every object mutation.
Errors preserve even incomplete temporaries. No replacement is silently repaired.

After effects, object sync and readback, an audit next1 copy preserves the
before/plan. Identity/content of both records is checked before retiring only
this invocation's observed transient pending record. An error keeps remaining
records and returns failure. Audit publication is not delivery to the caller:
a failure after pending removal can leave only the complete audit and an error.
No completed audit or empty pending directory is an Ended/retirement witness.

Identity checks and IO/rename/unlink are not atomic against non-cooperating
actors. A target changed after validation can leave one effect on the pinned
original, without redirecting it to the replacement, followed by error and
retained intent. Cooperating normal requests also use the existing catalogue
arbitration; unrelated legacy/direct producers do not gain this new mutex.
This bounded gate does not establish general durable quarantine or recovery.

## Independent review and execution

Two static P2 issues were corrected before any test execution: preserve the
Unicode limit; observe original temporary and final record identity/bytes around
publication. Added regressions cover both intent and audit substitution before
and after rename, content changes with unchanged inodes, collisions, actor/
library authority, hardlinks, original directory loss, bounded concurrency,
cancellation/unwind, actual partial effects and re-admission refusal without
replay. Real Session CHGOBJD covers PGM, LIB/QSYS and Unicode boundary values.
All34 cases use actual Service/Session resources and new own one-UID fixtures.
Faults after actual syscalls are synthetic acknowledgement/sync-boundary models,
not hardware IO failure, powerloss, SQL or worker acceptance.

Initial d01a8d0eaf606436cfd3964bd7f329f189515bbf failed compilation before tests:
E0282 required an explicit BTreeMap<String,Option<Vec<u8>>> annotation. That
closed phase/log is preserved separately. The correction changes only typing;
independent review reconfirmed scoped LGTM on the exact final Rust SHA.

Final Rustef13ad5fe63c321ccfb4373bae9417f77cc99b21:256 distinct PASS,
34 new and222 affected regressions, no overlapping phases summed. Production
lib check, strictClippy -D warnings, changed-source format and diff check pass:
20 commands returned0. Real locked/offline/default-feature Cargo, Sled fixtures,
Rust1.99.1, jobs1/dev+testdebug0/incremental0.267 cached archives matched lock
checksums; no dependency, pin or lockfile changed. This is not workspace/
alltargets/staticlib/release/TUI/daemon/nativeBDB/remoteCI acceptance.

Separate runner times and closure/resource observations are in the compact
receipt; both phases' own children were waited and groups absent. Historical
accounts, uncertain4bb1f7e execution and its materials were not used or changed.
Source/config/Git/SDK/backup chain remain. Own generated output is removed only
after complete source and log recovery verification; local is not external.

## Remaining gates

RetainOnly continues; Ended, namespace retirement and normal wire acceptance
remain closed. RawDb/Tree, schema/member readers, generic xattr/attributes
producers, staging/move/delete and durable repair/rollback remain pending.
The current Operationv1 serializer is reused; the installed audit reader and
its transport are not qualified by merely reading JSON in these tests.

Next bounded gate: read-only typed inspection of the retained producer intent
against original authority, identity and current observations, preserving missing,
partial and uncertain states. It must not resume actions, promote next1 to
caller delivery or adopt a previous runtime's roots from records. A separate
explicit producer/consumer contract is needed before any repair or disposition.

All new commits stay local. No GitHub, PR, Space or Notion writes, merge, tag,
release or deploy. Published LF and its verified external backup are unchanged.
The locally recoverable source/evidence package is not an external backup.
