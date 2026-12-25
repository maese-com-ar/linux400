# D07Z — SEU fixed-column editing and explicit COBOL source format

Original F07/R08 requires column editing for fixed formats and compilation
options. D07Y completed bounded source-error navigation, but its SEU still ignored
Insert and shifted the suffix when typing; it had no source-format choice for
F14. A real screen/authenticated source baseline at6976a48 captured that gap.
This increment implements that specific workflow, preserving D07Y and its history.

## Editor behavior

SEU starts in INS mode. Insert toggles INS/OVR without changing the source.
In OVR, a printable ASCII character replaces the current cell; at the end of a
line it appends. Delete blanks the current cell, and Backspace moves left and
blanks that cell. Neither shifts the suffix or joins rows; Delete at line end
and Backspace at column1 do nothing. Enter retains the explicit split-line
operation. Undo restores the existing edit snapshot; save, discard confirmation,
revision checks and source authority remain the existing service contracts.

OVR requires an ASCII line without tabs or controls, and printable ASCII input.
Ambiguous Unicode/tab/control edits are refused before modifying the buffer.
INS keeps the existing UTF8 insertion, cursor and search behavior; this is not a
new encoding conversion or an assertion of IBM CCSID/display-cell equivalence.

F19 opens a Column prompt. A positive decimal selects an existing ASCII column,
including the position immediately after the line, with an upper bound65537.
Invalid/overflow/out-of-range positions and ambiguous lines leave the source and
cursor intact. Positioning never pads or saves the source; F12 cancels the prompt.
A repeating1..0 ruler follows horizontal scrolling and aligns with source cells.
The header shows mode, column and the current COBOL format. Read-only screens
permit positioning but refuse mode changes, edits, format selection and compile.
The complete editing help remains visible at80x24, including F12 and F15/F18.

## Compilation

For CBL/CBLLE/COB/COBOL members, F8 toggles *FREE(default)/*FIXED for that editor.
F14 saves through authenticated L400SRC revision/authority checks, then passes
the explicit existing SRCFMT parameter to CRTCBLPGM once. Other source types
retain their old compile command and refuse irrelevant format selection.
Changing the choice does not mark source modified, rewrite member attributes,
infer a format from content, reconnect, retry or compile automatically.

The choice is editor-local. New editors default to *FREE, and PDM retains its
existing default compiler behavior. This is not persistent member-format policy
or completion of every compiler option. No source types, metadata79 command
parameters, C ABI, policy2.6, type allowlist, dependencies or lockfile changes.

## Evidence and limits

PASS1129Rust (four new UI contract tests included),90Python,fmt/build/Clippy and
actual terminal SignOn screen. Native33checks use the real SEU screen with
TestBackend80x24/132x24 and authenticated own-UID sources. They cover exact
prefix/suffix preservation and blanking, no row joins, end-of-line, INS, prompt
bounds/cancel, Unicode/tab rejection, read-only, undo and discard confirmation.

Actual cached GnuCOBOL compiles the saved fixed-format edit and CALL executes its
updated output in the same job; free format and C remain useful. A real bad fixed
compile preserves the previous program bytes/ID/utilization and produces D07Y
diagnostics. Stale revision and a labelled synthetic own-UID authority mutation
prevent save/compile while keeping the buffer. A stopped private runtime verifies
transport-loss refusal without compiler replay or ambient fallback. D07Y native41
and service-compilation86 regressions pass. Local RC passed in42.557s; all16current
artifacts retained their hashes. Evidence is in VALIDATION.json/checkpoint proof.

Baseline Insert ignored/suffix shifted is recorded separately from final PASS;
there were no failed final gates. Baseline probe bytes are preserved alongside
all15previous current artifacts, making78older binary copies. All71priorarchives,
67checkpoints, source/history/original indices,6976a48 and bd45189 remain intact.
Reserve256MiB; only the new checkpoint is restored from fullbase+delta, not old
accepted restores or the old35s job.

F07/R08 remain partial: general line commands, sequence/date source records,
additional compile options, references/debugger, ABI/ILE/byref/SRVPGM/activation,
RPG/SQL/DSPF/PRTF and complete application acceptance remain required. F05/F06
resources, writers/coordinated backups, journaling/recovery, and F08-F13 integrated
administration/install/signed maintenance are not accepted by editor tests.

Local-only after prior GitHub401: no GitHub/API/quota/auth/fetch/push/PR/CI retry,
alternate credentials/identity/routes, merge, tag or deployment. PR17 description
PATCH remains unattempted/pending; integration is develop. No containers,
installation, host/security/access changes or Andrex use. Protected ARM64
CPYOBJ/RestrictSUIDSGID, root0/foreignUID/full BPF/LSM/ZFS/cgroups, current PG,
complete ISO authentication/C/jobs/install/persist/reboot, Oracle and optional
LLVM remain NOT_EXECUTED. Private cached glibc/libcob RPATH is not installed
rootfs qualification. No additional v2 scope.
