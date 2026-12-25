# D07V — COBOL output validation and constructor compatibility

This closes a concrete original F07/G07 compiler-output gap. The previous
`cob400c` already compiled in a private directory and published without replacing
an existing target. It nevertheless trusted a successful COBC exit before
checking the output. A preserved baseline producer accepted synthetic plaintext,
a symlink and a real ELF without execute permission. Those observations do not
claim that a real GnuCOBOL compilation generated these malformed outputs.

## Output boundary

Before assigning any constructor attributes or publishing, `cob400c` opens the
compiler output with no-follow, nonblocking and close-on-exec flags. The FD must
describe a regular, single-link, non-setid, owner-executable file between64bytes
and128MiB. Its64bit little-endian ELF header must match the build architecture
(x86_64 or ARM64), program type and header version/size. Metadata is checked for
stability around the header read. The128MiB ceiling is shared with the service
collector without changing that collector's existing program-header predicate.

This is bounded header sanity, not complete ELF/ABI/signature verification or a
sandbox against a hostile process with the same UID. The native loader remains
responsible for executable loading. The existing service worker/collector remains
responsible for authenticated compilation and catalog publication.

COBC scratch uses the private0700 destination staging directory. The original
working directory is retained, preserving existing relative COPY behavior.
Free/fixed formats, canonical input/include/link arguments and static C linkage
remain available. Output identity/type/link/setid checks precede file sync and
atomic no-clobber hard-link publication. A directory-sync error after publication
explicitly reports the possibly published target; it does not roll back or retry.
There is no injected sync failure or power-loss qualification in this batch.

## Constructor attributes

New standalone outputs are `*PGM/CBL`, matching `CRTCBLPGM` and the `cob400c`
constructor. Exact artifact-only mode `L400_TOOLCHAIN_ARTIFACT_ONLY=1` still omits
catalog attributes; other values retain ordinary catalog mode.

Read-only `DSPPGM` also accepts historical `ELF` attributes when the validated
constructor is specifically `cob400c`. It reports that original attribute and
does not relabel, adopt or repair the object. Existing fresh command/NSS,
library `*USE`, program `*ALL`, identity/checksum/schema and bounded-read checks
still apply. An `ELF` attribute on a C or CL constructor remains inconsistent.
Plain constructors continue reporting zero structured input rows; their base
source field does not become an invented selected-input snapshot.

## Cloud evidence, 2026-10-20

From424a62a82037783c94f9a4a5a6e07f1bdbbdf3f4, PASS1119distinct Rust tests,
90Python, format/build/Clippy and local80x24 terminal. Native66checks cover real
cached GnuCOBOL free/fixed/COPY/static-C linkage, private scratch/caller sidecars,
standalone/artifact modes, preexisting aliases and an actual-compiler target race.
Seventeen explicitly synthetic successful-producer forms run in both modes:
plaintext, symlink, hardlink, FIFO, directory, missing/truncated/relocatable output,
wrong machine/class/endian/version/header size, sparse oversize, no-execute and
setuid/setgid metadata. Victim bytes/attributes remain unchanged. Private setid
files are never executed and do not qualify kernel/RestrictSUIDSGID enforcement.

Actual authenticated COBOL compilation/CALL, syntax/link replacement failures,
valid replacement preserving catalog ID/owner/grants, compiler listings, a CL
caller and service restart pass. A genuine preserved baseline `cob400c/ELF`
program remains readable without metadata changes. Service CALL uses only a
private compiler wrapper embedding the trusted cached libcob library directory
as ELF RPATH; this is a cached glibc fixture, not installed rootfs qualification
or a host library/security change.

Current regressions pass: DSPPGM41, Cpublication18, CLpublication22, authenticated
source compilation86, artifact modes36 and cached C/GnuCOBOL toolchain5. RC passes
in43.053s and preserves12current artifact hashes (the previous11plus cob400c).
The22older binary copies and the separately preserved previous cob400c remain
byte-identical. Initial fixture failures are retained: GnuCOBOL rejects a leading
hyphen source basename, and a plain constructor has zero selected-input rows.
Both expectations were corrected without changing product behavior, weakening
assertions or repeating the already accepted core gates.

All66prior archives/62checkpoints, original sources/indexes/history, bd45189 and
the256MiB reserve remain protected. Only this new checkpoint is independently
restored from the immutable full base plus cumulative delta. Private baseline
output files remain preserved in Cloud outside the portable source archive;
their JSON receipts remain included. The original54missing commits remain
missing. No lock/dependency/type/policy2.6/C ABI or command metadata78 change.

Publication is limited to the existing draft PR17 against `develop`, after
quota/workflow/upstream/secrets checks and ordinary fetch/fast-forward push.
No main promotion, merge, force push, tag, release or CI dispatch. Known billing
and runner-administration403 are not retried or bypassed; Actions/OCI/storage
and workflow Docker Hub identity quotas remain unknown. No new container,
installation, host/security/credentials/access change or alternate environment.

Full ARM64/root0/kernel/foreignUID enforcement, current PostgreSQL, installed
ISO authentication/C/jobs/install/persistence/reboot, Oracle and optional LLVM/BPF
are NOT_EXECUTED. F05–F13 remain open, including resources/cgroups, coordinated
writer recovery/backups, operational journal, general ILE/by-reference ABI,
SRVPGM/activation, RPG/adapters/SQL/DSPF/PRTF and signed maintenance. No original
scope is deferred to v2 by this increment.
