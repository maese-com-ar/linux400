# D07AB — Shared authenticated compiler options in PDM/SEU

Original F07/R08 requires compilation options from the source environment.
At5d6ccc31, PDM/SEU F4 did not open compiler parameters. D07Y/Z/AA diagnostics,
columns and line commands already existed and remain accepted. This increment
uses the existing CommandLine metadata prompt for C/CL/COBOL program compilation.

## Collection and ownership

F4 opens options for the selected PDM member or current editable SEU member.
The same metadata79 fields expose PGM/REPLACE/TEXT, explicit includes, MODULE
binding, OUTPUT/OUTQ and COBOL SRCFMT where supported. SRCFILE/SRCMBR are visible
but protected and skipped by editing focus. Other values retain their existing
CL syntax, including quoted TEXT and space-separated member/module names.

CommandLine gains a bounded collect-only mode: Enter returns validated choices
without executing a command, opening another screen or replacing the editor.
The owning source screen performs the save/compile. F3/F12 cancels with the same
buffer, cursor, dirty/undo state or PDM selection, without source write/compile.
Fields are limited to4096UTF8bytes without controls; shared CL validation rejects
bad quoting, duplicates and unknown parameters before any save. Protected source
bindings are checked again after collection.

Before displaying options and before accepting them, the wrapper reads DSPCMD
through the same authenticated session. Current NSS/CMD identity/authority and
the compiled definition must pass service validation; the returned parameter
table must match client metadata exactly. A fresh authorized source READ must
match the loaded/selected revision. Stale source/CMD, revoked access or transport
failure keeps an error in the prompt without save/compile/reconnect/fallback.
Selection is frozen while the modal is open.

Client cross-checks include paired INCSRCFILE/INCSRCMBR,1..8 distinct declared
includes/modules, OUTPUT(*PRINT) with explicit OUTQ, and refusal of includes/
module binding for CL programs. The service retains authoritative validation
of names, types, input snapshots, ownership, authority, artifacts and publication.
On valid confirmation, SEU saves its modified buffer using the original revision
contract, then compiles once. PDM compiles its captured source once. A failed
source save prevents compilation; a later compiler/backend failure does not roll
back an already requested source save. The modal closes after that attempt so
the existing status/diagnostics/F15 navigation and previous useful PGM remain.

F4 is a one-shot operation, with no persisted/global compiler preferences. F14
retains quick default compilation and SEU's F8-selected COBOL format. The prompt
does not infer formats, create new module-command modes or dispatch queued PDM
rows. PF/LF compilation remains the existing F14 workflow. No metadata79 schema,
new command parameters, C ABI/types/policy2.6/dependencies/lock changes.

## Verified correction and evidence

The first native pass reached C/CL successfully, then found a real generic-prompt
bug: descriptive commas in COBOL MODULE metadata were interpreted as an enum,
rejecting a valid QGPL/HELP with CPF0002. A targeted failing Rust reproduction
captured that exact error. Enum validation now recognizes token alternatives
with optional parenthesized descriptions, such as *PRINT's listing note, while
leaving prose descriptive. Invalid enum values remain rejected; no metadata or
backend authorization was relaxed. Initial FAIL logs/repro/correction are kept
separately from final PASS, and gates repeated only after this product change.

Final PASS1141Rust (six new tests),90Python,fmt/build/Clippy/actual terminal screen.
Native30 checks exercise real shared PDM/SEU fields/keys at80x24/132x24, protected
sources, unsaved-buffer cancellation, invalid pairing/enum/quoting before save,
actual C includes+catalog module via both screens, CL listing and COBOL COPY/
module/format/listing, same-job CALL, held success/error listings and object TEXT.
Synthetic stale CMD at open/confirm, concurrent source revision, source authority
revocation and stopped runtime refuse confirmation without new save/compile.
An actual compiler failure retains the prior useful PGM and source diagnostics.
Final D07AA48/D07Z33/D07Y41/service86 regressions PASS; local RC41.562s PASS,
18artifacts unchanged. Exact hashes are in VALIDATION.json/checkpoint proof.

All73previousarchives/69checkpoints and89previous physical binary copies remain.
Eleven changed current artifacts and the old baseline probe were copied; six
unchanged artifacts reuse verified older copies, giving101physical protected
copies without double counting references.5d6ccc31/b315a5a4/6976a48/bd45189,
original/reconstructed source/index and history are preserved;54missing original
commits remain missing. Reserve256MiB; only the new fullbase+delta restore runs.

Useful authorized local work remains in source sequence/date records, references/
debugger contracts and ABI/byref/ILE/SRVPGM/activation/RPG/SQL/DSPF/PRTF, plus the
original F05/F06/F08-F13 partial services. Those are development tasks; R08/G07
are not completed here. Protected ARM64 CPYOBJ/RestrictSUIDSGID, root0/foreignUID/
full BPF/LSM/ZFS/cgroups, current PG, complete ISO authentication/C/jobs/install/
persist/reboot, Oracle and optional LLVM remain external NOT_EXECUTED acceptance.
No v2 additions, container/install/host/security/access/credential/Andrex changes.
GitHub remains suspended after prior401, with no retry/API/quota/fetch/push/PR/CI
or alternate access. Previous PR17 description PATCH stays unattempted/pending;
integration is develop. No merge/tag/deployment; Oracle CI remains manual.
