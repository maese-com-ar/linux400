# D07AA — Bounded SEU line commands

Original F07/R08 requires line commands alongside source editing, fixed columns,
compilation and source-error navigation. D07Y/D07Z already cover the latter
bounded workflows. At b315a5a, F6 was ignored and entering D2 inserted that text
into the source. The actual old-screen baseline and its binary are preserved.

## Current buffer operations

F6 opens a modal line-command field for the current row. Commands are case
insensitive; n defaults1 and accepts positive decimal1..999. Enter applies one
complete operation; F12 cancels without changing source, cursor, dirty state or
undo. Row numbers refer to the current buffer snapshot, including empty rows.

| Command | Operation |
| --- | --- |
| I[n] | Insert n empty rows after the current row. |
| D[n] | Delete n rows starting at the current row. |
| R[n] | Repeat the current single row n times after it. |
| C[n] Aline / Bline | Copy n rows starting here after/before the existing destination row. |
| M[n] Aline / Bline | Move that range after/before the existing destination row. |

Ranges extending past EOF, malformed counts, missing/extra arguments, invalid
destinations and moves into their own source range are refused atomically.
Destinations use original row numbers; move adjusts the insertion index once
after removal. Already-positioned moves leave state unchanged. Copy into its
own range uses the captured source indices. Deleting all rows leaves one empty
logical row, representing an empty member. Complete UTF8/tab bytes are preserved;
these operations do not interpret fixed columns, case or encoding.

The model validates the entire bounded index/blank-row plan and exact resulting
UTF8 size, including newline separators, before cloning any repeated/copied text.
The result is limited to65536bytes/65537logical rows. It then replaces the buffer
once, captures the existing undo snapshot, marks it modified and positions at the
first inserted/moved row or the next surviving row. Errors/noops leave the edit
snapshot and cursor intact. Undo retains its existing since-load/save scope.

No command saves, compiles or dispatches a runtime CL command automatically.
Read-only refuses F6 before opening the field. Saving still requires the loaded
authenticated revision and current source authority; stale/denied/disconnected
saves keep the buffer and stop F14 before compilation. The existing D07Y modified
diagnostic check and D07Z INS/OVR/source format/ruler remain intact. Help at80x24
retains F6/F12/F15/F18/F8/F19. This documented subset does not implement IBM prefix
or paired block-marker grammar, cross-member clipboard operations or source
sequence/date records. It introduces no runtime metadata79 parameter, C ABI,
type/policy2.6, dependency or lockfile changes.

## Verification and continuation

PASS1135Rust (five model and one modal UI tests added),90Python,fmt/build/Clippy,
actual terminal SignOn screen and48new native checks. Actual SEU TestBackend
80x24/132x24 and a private own-UID runtime exercise all five operations, range
ordering/cursors/defaults/lowercase, UTF8/tab bytes, empty source, invalid/overlap/
oversized requests, cancellation, noops, read-only and undo. Actual native C
compiles the edited source and CALL executes its repeated statements in the same
job. A broken line edit preserves the previous useful program and D07Y report;
an explicit corrected rebuild clears it. Stale revision, labelled synthetic
own-UID authority revocation and a stopped runtime refuse save/compile without
fallback. D07Z33, D07Y41 and servicecompilation86 regressions PASS. Local RC
passed in42.799s;17artifacts retained their hashes. See VALIDATION.json/proof.

There were no failed final gates. All72previousarchives/68checkpoints and
78previous physical binary copies remain. Ten changed current binaries and the
old baseline probe were copied; six unchanged current artifacts reuse verified
older copies without modifying them. Thus89physical protected copies are kept,
without counting reused references again. Only61068624bytes were copied before
the baseline, leaving759115776bytes above the605028352gate budget/reserve.
b315a5a,6976a48,bd45189, original/reconstructed indices and history remain intact;
54historical missing commits remain missing. Reserve256MiB. Only the new delta
is restored independently from fullbase; no old accepted restore or35s job replay.

Useful authorized local work remains: expose the existing include/module/listing
compile options through a shared authenticated PDM/SEU prompt; complete source
records and reference/debugger contracts; continue ABI/byref/ILE/SRVPGM/activation,
RPG/SQL/DSPF/PRTF and the original F05/F06/F08-F13 partial services. Those are
development tasks, distinct from external acceptance. This increment does not
close R08/G07 or add v2 scope.

Protected ARM64 CPYOBJ/RestrictSUIDSGID, root0/foreignUID/full BPF/LSM/ZFS/cgroups,
current PostgreSQL, complete ISO authentication/C/jobs/install/persist/reboot,
Oracle and optional LLVM remain NOT_EXECUTED. No installed rootfs qualification.
GitHub remains suspended after prior401: no auth/API/quota/fetch/push/PR/CI retry,
alternate access, merge/tag/deployment, containers/install/host/security changes,
or Andrex activity. Previous PR17 description PATCH remains unattempted/pending;
integration is develop. Oracle CI stays manual without dispatch.
