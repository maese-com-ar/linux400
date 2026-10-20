# D07X — Authenticated COBOL modules and static program binding

Original F07/R08/R09 requires useful language modules from cataloged source and
calls sharing the runtime. This increment extends the existing authenticated
compiler/collector rather than adopting standalone constructor attributes as
provenance. The starting d8235e0 native producer already existed; CRTCBLMOD and
COBOL-main catalog module binding were absent.

## Commands and collection

Constructor source references use the already resolved canonical source identity,
matching input0 and the listing. Lowercase input/main/include names compile and
bind without relaxing descriptor equality. The intermediate1d62814 raw-reference
case mismatch was reproduced and corrected; existing inconsistent records require
an explicit rebuild, not an attribute repair or automatic adoption.

`CRTCBLMOD MODULE(LIB/NAME) SRCFILE(LIB/SRC) SRCMBR(MEMBER)` supports explicit
REPLACE, TEXT, SRCFMT(*FREE|*FIXED), declared INCSRCFILE/INCSRCMBR copybooks and
held OUTPUT(*PRINT)/OUTQ compiler listings. MODULE names the new object; PGM and
ENTRY are rejected. Source and optional includes come from the existing authorized
bounded source service. The configured COBOL frontend runs under the existing
peer worker with compile-only mode. Only bounded native ET_REL bytes are imported;
worker xattrs are discarded. Namespace-journal publication creates MODULE/CBL0600.
Failed compilation/replacement preserves the previous object and catalog metadata.

The collector builds an unsigned construction record from the authenticated
request/source snapshots: cob400c constructor, inputs1..9 with logical refs,
source-file IDs and SHA, module_origin=CRTCBLMOD, module_abi=gnucobol-native and
module_format=*FREE|*FIXED. There is no inferred entry, signature or generic ABI.
Toolchain version names the frontend package, not an attestation of the configured
compiler/backend release. Current identity and authority are checked independently.

Fresh compiled command/NSS, main/include source identity/contents/authority,
library and existing replacement-target identity/authority are rechecked after
compilation and before publication. Changed inputs require an explicit rebuild;
no retry, adoption or replay is performed. Metadata79 adds shared prompt/helper/
CLI aliases and packaging entries. Old command schemas require explicit catalog
review/bootstrap; runtime requests do not silently repair stale command objects.

## Static binding

`CRTCBLPGM PGM(LIB/PGM) SRCFILE(LIB/SRC) SRCMBR(MAIN)
MODULE(LIB/A LIB/B)` accepts1..8 explicit catalog C, CL text-v1 and authenticated
native COBOL modules. Main source remains required. Existing16MiB/module,
64MiB combined and3072byte source/binding extension ceilings apply. C CRTPGM
continues accepting only C/CL: it does not automatically acquire libcob or claim
an interoperable COBOL calling convention.

COBOL module records are bounded to4096bytes, unique known fields, supported
versions/origin/ABI/format, canonical sizes/counts, exact source==input0, complete
1..9 input groups, unique refs and bounded IDs/lowercase hashes. Current size and
checksum, native type, object identity and library/module USE are verified. A
basic standalone cob400c MODULE constructor lacks the managed source record and
is refused. This is managed-catalog intent/integrity metadata, not a cryptographic
proof against an administrator able to edit object bytes and attributes.

The program captures ordered refs/catalog IDs/size/byte SHA and whole descriptor
SHA with the native COBOL ABI label. C/CL records retain their existing format.
DSPPGM retains nine module columns: a native COBOL row has ABI and descriptor SHA
with empty ENTRY, only in a cob400c/catalog-captured record. No symbol signature
is invented. Malformed, incomplete, ambiguous or incompatible records are errors,
not automatic repairs. Before publication, modules and complete descriptors,
permissions, CMD/NSS, main/includes and destination are checked again.

Already linked PGMs execute captured code after a module/source changes or is
deleted, until explicitly rebuilt. The query reports those historical snapshots
without resolving current dependencies. Copy/rename uses fresh catalog identities
while preserving construction records; it does not recompile or adopt processes.

## ABI and operational limits

Native GnuCOBOL conventions determine symbols, reference storage, return values
and working/local-storage lifecycle. Caller code must supply valid storage and
compatible prototypes. The fixture qualifies cached GnuCOBOL3.2/glibc/x86_64 and
an explicit C bridge; it does not define a portable Linux/400 by-reference ABI or
compatibility across compiler releases. CL text-v1 keeps its existing bounded
contract. Program CPF can be handled or explicitly propagated without a module
implicitly finishing the outer CALL. General SNDPGMMSG escape routing remains
an original F05 gap.

No ILE activation groups, SRVPGM, binding directories/signatures, RPG/SQL/DSPF/PRTF,
full dependency resolution or application acceptance is completed here. Optional
LLVM/BPF, protectedARM64/root0/full/foreignUID enforcement, currentPostgreSQL,
installedISO/auth/C/jobs/install/persist/reboot and Oracle CI are NOT_EXECUTED.
Private compiler wrapper/RPATH points only to already cached libcob for actual
service CALL tests; no host library/install/security/access change follows.

## Cloud evidence, 2026-10-20

PASS1122distinctRust (three new record/projection units included),90Python,
format/build/Clippy/terminal80x24. Final native50 covers canonical lowercase creation/binding and free/fixed/COPY, four
mixed C/CL/CBL modules and exact native reference updates, shared job/runtime,
explicit CPF and CL continuation, failed/valid module replacement, actual bound
COBOL link-failure replacement preserving usable program/all attrs, records,
listing/C/CLI/alias/transport, raw-constructor refusal and copy/rename/delete/
source-change/restart. Fifteen actual-compiler pauses reject labelled own-UID
synthetic changes to descriptor/provenance/module bytes/ID/authority, main/includes,
source IDs/authority, command schema or existing target; forged worker attrs are
ignored. None proves foreign-UID or host/kernel enforcement.

Current affected regressions pass: Ccatalog34/CLcatalog39/DSPPGM41 and cached
C/GnuCOBOL5. RC42.059s preserves12current artifact hashes. Earlier metadata
clients named29/jobs44/audit31/severity32/selection23/operator11/retention12/
policy21 and nativeCOBOL70 passed at1d62814; metadata and CLI producer source are
unchanged by the canonical-source fix. Their original evidence is retained with
precise historical binary-copy/hash status, not relabelled fresh. The48older binary
copies and all69previous archives/65checkpoints, original sources/index/history
and bd45189 remain intact. Only the new cumulative delta is independently
restored from the unchanged immutable fullbase.54historical missing commits
remain missing. Reserve256MiB maintained.

Two initial fixture failures were corrected without product/auth changes or
waivers: old C-only rejection wording and two structured schema strings78 left
behind after byte assertions became79. Original logs/before-gates snapshot remain.
Accepted core/regressions are reused after fixture-only fixes; final48 extends
initial47 with the necessary bound-PGM link-failure preservation case, not an
added test count. No old35s batch or prior checkpoint restore was repeated.

Source-only publication reuses draftPR17 against develop after current quota,
workflow/upstream/secrets review and ordinary fast-forward push. No main/merge/
force/tag/release/dispatch, new containers/installations, host/security/credentials/
access change or Andrex operation. Known billing/runners403 are not retried or
bypassed. Actions/OCI/storage/DockerHub workflow quotas remain unknown; REST
allowance does not qualify CI. Policy2.6, object types, C ABI and dependency/lock
are unchanged; official stable upgrades remain pending under no-install.
