# D07T — Authenticated CL modules and mixed static binding

`CRTCLMOD MODULE(LIB/NAME) SRCFILE(LIB/SRC) SRCMBR(MEMBER)
ENTRY(L400CL_NAME)` creates a native non-executable `*MODULE/CL` using the
configured CL frontend under the existing peer worker. The validated text-v1
entry/ABI from D07S are shared by the producer and service. `REPLACE(*YES)`,
`TEXT`, held `OUTPUT(*PRINT)`/`OUTQ` and normal command/catalog authority apply.
`ENTRY` is required and applies only to CRTCLMOD. CL module includes, `PGM` and
`SRCFMT` are rejected. Compilation still requires a catalog source member.

The collector imports bounded ET_REL bytes and discards worker xattrs. It
constructs the source/ABI/entry descriptor from the authenticated request and
captured source, then publishes through the existing namespace journal, mode0600.
Failed replacement leaves the previous usable bytes, identity, owner and grants.
Root0/foreign-UID worker enforcement was not executed in this Cloud increment.

## Binding and provenance

C `CRTPGM` retains its required main source and accepts up to8 explicit
`MODULE(LIB/A LIB/B)` dependencies, now mixing C and CL. Existing16MiB/module,
64MiB combined and3072byte source/binding extension limits apply. CL parameters
remain the bounded by-value UTF8 text-v1 ABI; C handles or explicitly propagates
its numeric CPF without a module closing the outer CALL.

Current library/module *USE, catalog identity/type, checksum and native artifact
sanity precede binding. CL descriptors require exactly14 known unique fields,
up to4096bytes, supported ABI/entry, captured logical source/file ID/hash, matching
size, clc constructor and CRTCLMOD construction record. Standalone clc constructor
attrs alone lack this source record and remain refused by the service binder.
The raw standalone C `--link` path remains available with its existing contract.

These constructor fields do not grant authority or constitute a trusted signature.
The existing administrator-controlled catalog is the integrity boundary; module
permissions and identity are checked independently. This does not attest arbitrary
machine code or provide signed provenance. A compiler's output attrs are never
used as authority, ABI selection or construction evidence.

The PGM binding manifest preserves existing C fields unchanged and appends ABI,
entry and complete descriptor SHA only for CL dependencies, alongside logical
reference/catalog ID/byte SHA/size. Before publication it rechecks fresh compiled
CMD/NSS, library/target authority and module bytes, identity and descriptor. It
also re-reads main/include snapshots with current source authority and compares
logical references, IDs and contents for every catalog module/binding operation.
Any change fails before publication and requires an explicit rebuild. No retry,
adoption or replay occurs. Already bound PGMs keep their captured code after
module replacement, deletion or permission changes, until explicitly rebuilt.

## Shared commands and validation scope

Metadata77 adds CRTCLMOD/ENTRY and updates the CRTPGM dependency description,
service/CLI aliases and packaging lists. Prompted arguments and compiled CL/C
callers use the same runtime parser. Command definitions from older schemas need
explicit catalog review/bootstrap; they are not silently repaired. Policy2.6,
object types, text-v1 ABI, dependencies and Cargo.lock remain unchanged.

Acceptance uses actual cached CL/C compilers, private peer worker/runtime and
own-UID fixtures: two CL modules plus C, typed values/defaults, CPF handling and
propagation, listings, controlled module/PGM replacement, lifecycle and restart.
Controlled pauses in the real compiler verify refusal after synthetic changes
in entry, ABI, source provenance, catalog identity/bytes/authority, target, source
identity/content/authority or command schema. Forged worker attrs are separately
labelled synthetic. Malformed/duplicate/unsupported descriptors and size lies
are rejected before linking. These are private fixture mutations, without host
account, security, credentials or access changes.

F07 remains open for general ILE/by-reference ABI, RPG/COBOL modules/adapters,
SRVPGM/binding directories/signatures, activation, SQL/DSPF/PRTF and application
acceptance. Current PostgreSQL, ISO installation/auth/C/jobs/persistence/reboot,
ARM64/full/BPF/root0/foreignUID, Oracle CI and optional LLVM are not qualified.
No container or installation is part of this increment. Known billing/runner403
are not retried or bypassed; CI stays pending with no dispatch/runner alternative.

## Cloud evidence,20/10/2026

PASS1117 distinct Rust (698library/76CL/9creator included),90Python, build/fmt/
Clippy/terminal80x24. Final39 actual authenticated checks after initial38 and
additional real-size guard; current regressions Ccatalog34/CLraw41/CLpublication22/
Craw29, nine metadata clients and cached glibc C-GnuCOBOL5. RC42.804s passes and
keeps11current binary hashes;11previous binaries remain byte-identical in private
Cloud copies. Initial draft delimiter and Clippy filter-next failures are retained,
fixed without waivers; full core-v2 passes. No failed current gate. Neither
subsets nor RC repetitions add to the distinct Rust total. No classified35s batch
or old checkpoint restore repeated. Preserve all64priorarchives60checkpoints,
original sources/history/bd45189 and256MiBreserve; independent new restore only.
