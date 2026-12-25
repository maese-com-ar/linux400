# D07AC — Direct captured source references in PDM/SEU

Original F07/R08 includes source references. At f5676ee5, PDM/SEU F7 did not
provide a reference view. Source members remain plain UTF8 with type/text xattrs;
there is no persistent per-line date/sequence format. This increment implements
direct captured program inputs. Dates/sequence need a separate explicit storage,
compatibility, migration and journal contract; member mtime is not a line date.

F7 opens an in-place viewer for the selected PDM member or saved SEU member.
Modified SEU buffers are refused without save or compile. F12/F3 returns to the
same editor/selection. The viewer uses the existing authenticated session and
existing L400SRC READ, DSPOBJD, WRKOBJ, DSPCMD and DSPPGM commands. There are no
new commands, object types, metadata version, C ABI, dependency or policy changes.

The source revision is pinned to the loaded/selected member. Before and after
querying, fresh authorized reads must match that revision and the SRC file ID.
DSPCMD checks DSPPGM access/definition on both sides. WRKOBJ lists currently
visible *PGM objects for an explicit library/pattern. Each DSPPGM independently
requires current ALL authority and validates object identity, ELF, checksum and
constructor schema. A returned program ID and byte count must match its listed
observation. Captured input rows are checked for schema/count/order/hash before
matching the exact canonical LIB/FILE(MEMBER). No manifest paths are opened.

MATCH means captured source FILE_ID and SHA256 match the observed current source;
CHANGED means the same file ID but different content; PRIOR_FILE means a different
source FILE_ID. Enter shows captured/current source hashes, captured file ID and
observed program identity/hash/toolchain. A match is a historical build-input
comparison, not a signature, current runtime dependency or symbol resolution.
Module-source dependencies and transitive references are not followed.

Default scope is the source library's visible programs. F8 accepts an explicit
LIB/NAME or LIB/PREFIX* to choose another library or narrow the query. More than
32 visible programs or an observed catalog SIZE total above128MiB refuses the
scan without silent truncation. SIZE is catalog metadata: this admission budget
is not a hard aggregate I/O bound or an atomic catalog snapshot. Each backend
DSPPGM separately bounds the actual program to128MiB. Concurrent metadata/file
changes can invalidate inspection and are reported as unavailable.

Programs denied inspection or with corrupt records count as unavailable, making
coverage PARTIAL. Legacy records without input snapshots count separately and
also make coverage PARTIAL; no references are invented from their opaque source
field. Programs hidden by WRKOBJ are outside the explicitly visible scope. A
source, command, catalog or transport failure clears all report rows. Refresh
revalidates the same source revision; after a source change, close/reload and
reopen explicitly. There is no global/cross-profile cache or automatic rebuild.
At80columns, the status uses two sanitized wrapped rows so PARTIAL stays visible.

## Main snapshots for ordinary authenticated constructors

Source review found that a plain CRTPGM/CRTCLPGM/CRTCBLPGM without includes or
modules omitted its main-input snapshot. All authenticated constructors now
capture main via the existing inputs_version=1 format, including FILE_ID and
SHA256. Legacy and raw CLI records are not adopted or rewritten. Successful
ordinary compilation now receives the same fresh CMD, main/include/module,
library authority and existing-target generation/ALL checks as bound/module
compilation before publication. No atomic cross-resource transaction is claimed.
Compiler listing admission and filesystem publication retain their existing
separate contracts. Failed revalidation preserves the previous target generation.

## Local evidence and remaining work

Final PASS:1145Rust tests,90Python tests, fmt/build/Clippy and native terminal;
37checks for the new native references fixture;42DSPPGM checks including a genuine
raw CLI zero-input record; C34/CL39/CBL50 catalog-module checks; AB30/AA48/Z33/Y41
and source-compilation86 regressions. Tests use private own-UID roots and actual
cached C/CL/glibc GnuCOBOL compilation/CALL; private libcob RPATH does not qualify
an installed Alpine/musl rootfs. Native viewer checks cover80x24/132x24, includes,
main snapshots, explicit rebuild, changed hash/FILE_ID, partial denied/corrupt/
legacy coverage, stale CMD, source access/revision, disconnect, pattern/cap and
observed-size admission. Six synchronized real-compiler pauses mutate private
source bytes/ID/authority, CMD schema, target ID/authority and verify refusal with
the previous program preserved. Synthetic xattr/owner fixtures are not foreignUID
or protected kernel tests.

Initial failures are retained separately: a unit helper used private Response
construction; single-line CPF rendering hid PARTIAL; an invalid-pattern fixture
searched the retained selector header instead of report rows. All were corrected
and applicable final gates repeated. The initial preservation helper inherited
count69; final evidence verifies70 prior checkpoints and74 archives.

The local release RC, frozen current19 artifact hashes before/after it, compressed
artifact recovery and fresh source fullbase+delta restore are recorded in the
external evidence directory source-references-20261020. Original18 cache outputs,
101older physical backup copies,74previous archives/70checkpoints, f5676ee5,
bd45189 and both other checkouts stay preserved. The active build cache was copied
to a separate /tmp target; the original target is frozen. Workspace reserve256MiB
and /tmp operating reserve512MiB remain enforced. No accepted old restore or old
35second batch was replayed.

Persistent date/sequence records, symbols/transitive references, debugger,
general ABI/byref/ILE/SRVPGM/activation, RPG/SQL/DSPF/PRTF/application and partial
original F05–F13 work remain useful local development. This does not complete
F07/R08 or add deferred v2 scope. Protected ARM64 CPYOBJ/RestrictSUIDSGID,
root0/foreignUID/full/BPF/LSM/ZFS/cgroups, current PostgreSQL, complete ISO
authentication+C+jobs+PG+installation+persistence+reboot, Oracle and optional LLVM
acceptance remain NOT_EXECUTED here. Prior SignOn and test totals do not certify
those flows.

GitHub/API/quota/fetch/push/PR/CI/auth operations remain suspended after the prior
PR17 GET returned401 Badcredentials. Its description PATCH was not attempted and
is pending; current external quotas are unknown and are not assumed sufficient.
This checkpoint is local only. PR17 remains last-verified draft against develop;
no main promotion, merge, force, tag/release, deploy, Oracle dispatch, host/security/
credential/access change, installation, container activity or Andrex operation.
