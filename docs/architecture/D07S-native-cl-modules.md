# D07S — Native CL text modules

`clc --module --entry L400CL_VALIDATE --input validate.clp --output validate.o`
now produces a native relocatable `*MODULE/CL`, mode0600. It uses the existing
validated CL AST and C backend, with PIC and private intermediates. No runtime
library is needed until final linking. Program compilation remains the default.
Both flags are required together. Entry names begin `L400CL_`, followed by an
uppercase ASCII letter and uppercase letters/digits/underscore, at most63bytes.
This namespace avoids C/runtime/generated-helper symbol collisions.

`c400c --link validate.o ...` snapshots these raw native bytes using the existing
bounded static binder. At the D07S checkpoint the authenticated catalog binder accepted C modules
only. [D07T](D07T-catalog-cl-modules.md) now adds CRTCLMOD and authenticated
C/CL binding. Dynamic loading, service programs and activation groups remain open. This is a step within originalF07/R08/R09, whose
remaining requirements stay open.

## Text-v1 ABI

The installed-source header `l400_runtime.h` defines `l400_cl_module_entry_v1`:

```c
extern uint32_t L400CL_VALIDATE(uint32_t count, const char *const *arguments);
const char *values[] = {"example", "9007199254740992.03"};
uint32_t cpf = L400CL_VALIDATE(2, values);
```

`count` means supplied `PGM PARM` values, without `argv[0]`. Zero/null permits
all defaults. Supplied empty values differ from omissions. The maximum is the
module's declared count, up to64; each value permits4096UTF-8bytes, total65536
including NULs. Declaration bounds can impose smaller values. All supplied
buffers and typed parameter assignments are checked before the CL banner/body;
invalid input returnsCPF0006 without executing CL statements. The caller must
supply valid C arrays, readable NUL-terminated pointers and stable storage for
the call; this ABI does not sandbox arbitrary pointers.

Parameters copy into fresh local text storage on every entry. Existing exact
DEC/INT/LGL/CHAR assignment, arithmetic, MONMSG and runtime operations remain
available. This is not a packed/numeric/by-reference ABI. There is no new runtime
job, transaction or activation frame; runtime calls share the caller's context.

Entry clears the previous current-thread CPF. Return is its numeric CPF, zero
on success; internal MONMSG may handle it. A module never calls
`l400_finish_program()` and never publishes `L400RETURNCPF` on the outer CALL
channel. C must capture, handle/clear or deliberately propagate the CPF. Its
own final `l400_finish_program()` retains existing program-return behavior.

## Publication and limits

Private same-filesystem emission, native bounded ET_REL sanity, metadata and
manifest precede fsync and atomic no-replace publication. Direct output has
`module_abi=l400-cl-text-v1` and `module_entry=...` in its constructor manifest,
with checksum/size. It has no program constructor-signature marker. Neither
manifest nor ELF header certifies trusted signing or a complete ABI. Exact
`L400_TOOLCHAIN_ARTIFACT_ONLY=1` emits bytes without catalog attrs, as before.
An existing target and caller's sibling intermediates are preserved on failure.
Optional LLVM module lowering is explicitly rejected and was not executed here.

Native acceptance uses actual cached C/compiler/linker and an own-UID private
runtime: four CL modules in one C program, exact decimals/Unicode/defaults,
repeated locals, invalid typed/pointer/count/size/UTF8 inputs without effects,
64parameters/65536bytes boundary, CPF handled versus explicitly propagated over
real authenticated CALL, non-executable type/C-only service rejection and
static PGM after module deletion/runtime restart. The deliberately malformed
successful producer case is synthetic and separately labelled. No installed
ARM64/full/BPF/root0/foreignUID/ISO/PostgreSQL/Oracle acceptance is claimed.
No dependency/lock/policy/command schema change, containers, installation,
host/security/access changes or CI dispatch are part of this increment.

## Cloud evidence,20/10/2026

1116 distinct Rust/90Python, format/build/Clippy/native terminal PASS. Native41,
CL publication22/logical59/C module29 and cached glibc C-GnuCOBOL5 PASS; subsets
and preflight runs are not added to Rust totals. Final workspace build changed
only clc among the preflight inputs; final41 revalidated that binary. RC43.304s
PASS,11 protected binary hashes unchanged. No product test failed. Recorder
schema mismatch was corrected against the existing helper's passed/5string
checks/artifact hashes, preserving the original recorder and without reruns.
No unrelated batch35s/previous restore/native client gates repeated. All old
archives/source/history remain protected; a new cumulative delta is independently
restorable from the immutable full base. See docs/plan/resume.md.
