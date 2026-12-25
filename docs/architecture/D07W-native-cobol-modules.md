# D07W — Native COBOL modules

This implements the native COBOL module producer required by original F07/R09,
following the existing C and CL producers. It is a usable static native subset;
authenticated COBOL module creation/binding and the general program model remain
partial requirements. The starting frontend962d923 rejected `--module`; the
existing cached GnuCOBOL produced the needed relocatable without installation.

## Producer and publication

`cob400c --input subprogram.cob --output subprogram.o --module` invokes GnuCOBOL
in compile-only mode with PIC C generation. Free/fixed formats and explicit COPY
include directories remain available. `--module` conflicts with `--link`; a
compile-only request never silently ignores link inputs. Module compilation does
not resolve or link `libl400.a`. GnuCOBOL runtime/toolchain libraries are still
needed to run the compiler and ultimately link a useful program.

Before metadata or publication, the shared FD validator requires a regular,
single-link, non-setid file from64bytes through16MiB, no-follow/nonblocking open,
stable metadata and native64bit little-endian ET_REL header. Module output becomes
0600 using the validated FD. Program validation retains its existing128MiB ceiling,
program ELF type and owner-execute requirement. Final output path/FD identity,
type/link/setid checks precede sync and atomic no-clobber publication. Existing
files and aliases are preserved; compiler failures remove only private staging.
The existing post-publication directory-sync uncertainty message is unchanged.

Direct output is `*MODULE/CBL` with a basic cob400c constructor and current
checksum/size/source. Exact artifact-only1 omits catalog attrs. No generic ABI,
entry signature or authenticated construction origin is invented. A constructor's
toolchain version names the cob400c package, not a compiler-version attestation.
Header validation is not full ELF/ABI/signature verification or a hostile same-UID
sandbox. Source PROGRAM-ID and the selected GnuCOBOL native convention determine
symbols, parameter storage and lifecycle.

## Native calls and boundaries

Existing program-mode `--link` can link these modules and native C objects into a
COBOL main. Its additional-COBOL-source path remains supported. This increment
adds no bounded binding snapshots or dependency records to that legacy CLI path.
A plain resulting constructor still reports zero structured module rows through
DSPPGM; it does not invent a complete dependency graph.

The qualified fixture uses GnuCOBOL3.2/glibc/x86_64: a real C bridge calls a COBOL
subprogram with caller-provided binary-long and packed-decimal storage. Repeated
calls update an integer and9007199254740992.03 exactly, preserving caller job
context and reaching the runtime data-area command through its existing buffer
API. Native working storage persists while local storage resets per subprogram
entry. A fresh outer CALL starts a new process/native COBOL instance. These
observations do not define ILE activation groups, a portable Linux/400 by-reference
ABI, validation of arbitrary pointers or compatibility across compiler releases.

A program CPF9898 is deliberately set through the existing native runtime API,
returned by the COBOL module and explicitly cleared by its C caller, allowing the
outer CALL to continue. A separate main explicitly finishes with that CPF; a real
CL monitor catches it and continues into the mixed program. GOBACK does not
implicitly finish the outer Linux/400 CALL. General SNDPGMMSG *ESCAPE command
routing remains an original F05 gap and is not qualified by this fixture.

The existing authenticated C/CL binder still rejects `*MODULE/CBL`; this is tested.
There is no CRTCBLMOD command or inferred COBOL ABI admission, SRVPGM/binding
directory/signature or activation emulation. Module source effects/STOP RUN retain
native GnuCOBOL semantics. Native examples use valid caller-owned storage and
GOBACK; they do not establish a memory-safe interface for arbitrary callers.

## Cloud qualification, 2026-10-20

PASS1119distinctRust/90Python/fmt/build/Clippy/local80x24 terminal and70new native
checks. They cover free/fixed/COPY/no-runtime-archive production,0600/native
module metadata, no-clobber aliases and an actual-compiler publication race,
caller sidecars, existing source links, interlanguage/runtime/status/lifecycle
paths, already linked programs after raw modules change/disappear and restart.
Sixteen labelled synthetic successful-producer forms in both modes test bad
ELF/type/size, links/FIFO/directory/missing output and setid metadata before
publication. The setid fixtures are never executed and do not certify kernel
or ARM64 RestrictSUIDSGID. An incidental executable mode on a valid private ET_REL
is normalized to0600. Service CALL uses private program RPATH to trusted cached
libcob, with no host installation/library/security change or rootfs qualification.

The first native57checks passed before a fixture attempted unsupported general
SNDPGMMSG escape routing and correctly ended with exit15. The fixture now raises
an intentional program CPF through the existing API while retaining the real
runtime command test. Product code/auth is unchanged by that correction; original
failure logs remain and accepted core gates are reused.

Affected regressions: COBOL output66, native C29/CL41, DSPPGM41 and cached
C/GnuCOBOL5. RC42.295s passes and preserves12current artifact hashes, recorded in private validation.
The22older binary copies and two previous cob400c copies remain byte-identical.
All67prior archives/63checkpoints, original source/index/history and bd45189 stay
protected; only the new cumulative delta is independently restored from immutable
fullbase. The54original missing commits remain missing. Reserve256MiB maintained.
No metadata78/policy2.6/type/C ABI/dependency/lock change.

Publication is restricted to the same draft PR17 against develop after current
quota/workflow/upstream/secrets review. No merge/main/force/tag/release/dispatch,
container/install/host/security/credentials/access change or Andrex operation.
Known billing/runners403 are not retried/bypassed; Actions/OCI/storage/Docker Hub
workflow quotas stay unknown. ProtectedARM64/full/root0/foreignUID, currentPG,
installedISO/auth/C/jobs/install/persistence/reboot, Oracle and optionalLLVM/BPF
are NOT_EXECUTED. Original F05–F13 remains open beyond the native subset, including
resources/cgroups, journaling/recovery, authenticated COBOL modules/general ABI,
RPG/SQL/DSPF/PRTF, coordinated writer recovery/backups and signed maintenance.
