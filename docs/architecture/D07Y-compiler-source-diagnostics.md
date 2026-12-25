# D07Y — Captured compiler diagnostics and authenticated source navigation

Original F07/R08/G07 requires a useful previous program after compilation fails,
and a diagnostic that a programmer can navigate from cataloged sources. Starting
at a123837, real compiler errors contained raw locations but no structured rows;
PDM/SEU truncated the error into a status line. This increment completes that
bounded workflow for the existing C, CL and COBOL compilers.

## Compilation response

The six authenticated program/module compile commands retain their existing
parameters, CPF status, compiler text, listings and replacement rules. An
additional result table reports at most64 observations, with columns
`SOURCE FILE_ID SOURCE_SHA256 LINE COLUMN LEVEL MESSAGE`. The source reference,
source-file catalog ID and content SHA come from the captured main member or an
explicitly declared include. Main aliases source.c/source.clp/source.cob and
includes/NAME are matched exactly. Unknown paths, generated files and linker-only
locations stay general compiler text; they never become files to open.

The parser recognizes GCC/Clang-style error/warning/note locations and the CL
compiler's CPF/line/column form. GnuCOBOL's line-only observations have a null
column. Lines must exist in the captured source; positive numeric locations are
bounded, messages are at most2048UTF8bytes with controls replaced. The exact
private worker-directory prefix is removed from compiler text before returning
or recording it. This is a bounded parser of compiler observations, not a full
source map, trusted signature, new authority or complete compiler coverage.

Before exposing a navigable row, the service rechecks current CMD/NSS authority
and reads the captured main and declared includes again with current library/
source USE, comparing canonical refs, file IDs and bytes. A changed or revoked
snapshot yields no new navigation records. Existing publication checks still
apply independently. Failure preserves the previous program and catalog attrs;
diagnostic text stays independent of caller-supplied object TEXT.

No command metadata version, C ABI, policy/type allowlist, dependency pin or
lockfile changes. The existing structured response and C result-field functions
carry the new table, including on a failed compile, without repeating commands.

## PDM and SEU

SessionContext keeps only the last compilation's bounded report in memory,
shared by screens in that authenticated session. It clears before every new
compile, including transport failure, at sign-off and on a different runtime job.
It is absent from persisted session/profile state and starts empty for a new
context. Existing execute_runtime success/error semantics remain intact.

PDM F14 reports the number of source diagnostics. Opening the indicated member
in SEU then pressing F15/F18 navigates next/previous observations from that same
session; no compiler request is repeated. Only records whose canonical logical
source matches the editor are eligible. A fresh authenticated source READ and
both current/loaded content SHA must match the captured content before a jump.
Modified buffers, changed content, denied READ and disconnected sessions refuse
navigation without replacing the buffer or falling back to ambient filesystem
access. The captured FILE_ID is construction context, not a grant to a currently
readable object. A different member is named for the operator to open explicitly.

The cursor uses a reported column exactly on ASCII lines without tabs. For
Unicode/tab lines it goes to the line start and shows the raw compiler column;
the UI does not guess a uniform byte/display-column convention. Existing save,
discard confirmation, undo, F13 goto and F16 find remain available. F15/F18 help
is visible at80x24. Real TestBackend checks cover80x24 and132x24.

## Verification and remaining work

Current local PASS:1125Rust/90Python/fmt/build/Clippy/real terminal SignOn screen;
41new native checks for real C/CL/GnuCOBOL failure locations, PDM/SEU cursors,
main/include hashes, previous useful programs and attrs, successful warning TEXT,
shared job/cache/no replay, stale/modified/revoked/disconnected reads, sign-off,
C result ABI and CLI. Four real compiler pauses reject synthetic own-UID source
content/ID/authority and CMD-schema changes before exposing rows. Regression
groups: service compilation86, artifact modes36, Ccatalog34, CLcatalog39,
COBOLcatalog50 and DSPPGM41. Local RC passed in42.800s; all15artifacts retained
their hashes. Exact evidence is in local VALIDATION.json and the checkpoint proof.

An initial compile check found a diagnostic String shadowing the existing object
TEXT variable; it was renamed before native validation. The first native fixture
then assumed an empty tables key was always serialized. The product correctly
omitted it on a stale-source denial; the fixture now accepts absence/empty only.
Both initial outputs and corrections remain recorded, separate from final PASS.

This phase is local-only after the previous PR17 GET returned HTTP401. No GitHub,
quota/API/auth retry, push, PR update or CI. The previous description PATCH was
not attempted and remains pending. Integration stays develop; no merge/main,
force, tag/release or Oracle CI dispatch. Preserve70previous archives,
66checkpoints,62older binary copies, source/history and bd45189; reserve256MiB.

This does not close G07/A03 or F05-F13. General ABI/ILE/by-reference/SRVPGM/
activation, debugger, RPG/SQL/DSPF/PRTF, journaling/recovery, aggregate resources,
writer migration/coordinated backups and signed maintenance remain partial.
Protected ARM64 CPYOBJ/RestrictSUIDSGID, root0/foreignUID/full BPF/LSM/ZFS/cgroups,
current PostgreSQL, complete ISO authentication/C/jobs/install/persist/reboot,
Oracle and optional LLVM remain NOT_EXECUTED. Cached native GnuCOBOL with a
private libcob RPATH is not an installed rootfs qualification. No new v2 scope,
containers, installs, host/security/access/credential changes or Andrex activity.
