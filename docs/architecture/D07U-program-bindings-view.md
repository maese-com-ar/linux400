# D07U — Authenticated captured program build records

`DSPPGM PGM(QGPL/BOUND) DETAIL(*BINDING)` displays constructor-backed program
versions, captured sources and ordered static module dependencies. DETAIL defaults
to `*BINDING`, the only supported detail in this Linux/400 subset. Explicit
LIB/PGM names are required; wildcard/library-list lookup is not supported.
This implements part of originalF07/R08/R09's dependency/version/reference tools.

The query requires fresh compiled command/NSS identity, current library `*USE`
and program `*ALL`. Build records can reveal internal source/module identifiers;
program execution `*USE` does not authorize this disclosure. Captured dependency
identifiers grant no permission on their current objects. Command metadata78,
F4 arguments, CLI aliases and compiled C/CL callers share the runtime parser.

## Returned records

The first table reports the program's current catalog ID, attribute, byte count,
SHA256, constructor toolchain/package version, recorded source/module counts and
`STATIC_CAPTURED_NOT_RESOLVED` scope. It does not report a compiler's opaque
standalone source path or claim actual compiler/backend release provenance.

The source table contains ordered logical source references, source-file IDs and
source SHA values. The module table preserves order and captured reference/ID,
byte count/SHA and optional CL ABI/entry/descriptor SHA. Rows distinguish
`CATALOG_CAPTURED` from raw CLI `RAW_CAPTURED` hashes with no invented logical
identity or ABI. Neither table contains source code or module payload.

The command never opens current dependency/source paths. Replacing, renaming,
revoking, deleting or making them unavailable does not rewrite the program's
static record. This view is useful for comparing built generations; it does not
establish current module availability/permission, resolve symbols, validate an
arbitrary machine ABI or prove a trusted signature. Constructor records remain
unsigned metadata within the existing administrator-controlled catalog.

A valid plain constructor without snapshot/binding extensions reports zero
recorded rows. A missing/malformed constructor is an error, not synthesized
"no dependencies". Legacy constructor-v1 C/CL/CBL and current source/binding-v1
records are supported, including raw CLI static binding.

## Read boundary

Library/PGM descriptors use no-follow/openat/nonblocking reads, regular single-link
non-setid program files, the existing128MiB collector ceiling and8192byte maximum
manifest. Hashing streams with a fixed buffer; program ELF header checks reuse
the collector's existing32/64bit little-endian program predicate. This is header
sanity, with no execution or new architecture qualification.

Strict parsing checks unique known fields, supported versions, current byte
size/checksum, complete input/module groups, bounded counts/sizes, references,
identities and hashes. CL fields retain the current explicit text-v1 contract.
Before response, fresh CMD/NSS, permissions and stable directory/program
identity/metadata are checked again. No object/command identity, authority,
constructor, dependency or program is created/repaired/relinked by the query.
There is no ambient CLI/catalog fallback or automatic replay.

## Scope

Native acceptance uses an own-UID private runtime and actual C/CL programs:
mixed catalog bindings with headers, legacy/raw records, structured C results,
compiled CL and actual CLI alias, integrity/authority/stale-command/path/schema
negatives, static captures after current dependencies become unavailable and
service restart. Synthetic private owner/xattr/corruption/sparse-size fixtures are
labelled and do not change accounts or host security. No current live-dependency
or signed-provenance assertion follows from those fixtures.

F05–F13 remain open beyond this subset, including general ILE/by-reference ABI,
SRVPGM/activation, other language modules/adapters, SQL/DSPF/PRTF and installed
acceptance. No current PostgreSQL, ISO/auth/install/persistence/reboot,
ARM64/full/BPF/root0/foreignUID, Oracle or optional LLVM qualification is claimed.
No dependency/lock/policy/type/C ABI change or installation/container/host/access
change is part of this work. Known billing/runners403 are not retried/bypassed;
CI Oracle remains pending, with no dispatch or runner alternative.

## Cloud evidence,20/10/2026

PASS1119distinctRust/90Python/fmt/build/Clippy/terminal80x24 and native41 final.
Current regressions CLcatalog39/Ccatalog34/CLraw41/CLpublication22, nine metadata
clients and cached glibc C-GnuCOBOL5 pass. RC43.304s passes and preserves11current
artifact hashes;22old binary copies stay byte-identical. No old35s batch or
checkpoint restore repeated. Initial check/lint and fixture-only failures are
retained and corrected without product permission changes or waivers; accepted
core reused after fixture correction. Same saved host continuity verified after
parent's disconnect notice. All65priorarchives61checkpoints/history/source/index
remain protected, along with bd45189 and256MiBreserve. New checkpoint only is
independently restored. No full phase/installed/ABI/signing claim follows.
