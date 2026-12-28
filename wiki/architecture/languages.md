# Source tools and native languages

**Waimanu Linux® distribution**

## Edit, inspect and build

[Source files](../../libl400/src/service/source.rs) are cataloged `*FILE`
objects with attribute `SRC`. Members carry a source type, description and
UTF-8 text up to 65,536 bytes. Use the authenticated session to create,
list, copy and update members. A source path supplied by a client cannot
substitute for a catalog lookup.

```text
CRTSRCPF FILE(QGPL/QCLSRC) TEXT('Control programs')
ADDPFM FILE(QGPL/QCLSRC) MBR(TEST) SRCTYPE(CLP)
WRKMBRPDM FILE(QGPL/QCLSRC)
```

Source text stays plain. [Record observations](../../libl400/src/service/source/records.rs)
use `user.l400.source.records` to bind line dates to content. Displayed
sequence ordinals are positions. Preserve unknown dates. File modification
times cannot establish when a line changed. `CPYSRCF` accepts `*FIRST`
for the first member in PDM name order. Preserve spaces in fixed-column
editing. Preview line commands and review the saved member before compiling.

In PDM and SEU, F4 opens the metadata-driven compilation prompt. F14 in SEU
saves the edited member before compilation. PDM uses the saved member.
Explicit replacement requires authority on the existing object. Review
listing output and source locations when a build fails. Project copying and
prototype navigation help inspect related members. They cannot prove every
dependency was included.

[Source tools](../../source_tools/src/lib.rs) expose current-buffer references,
native symbols, definitions, prototypes, SQL and record resources, diagnostics
and build-source navigation. The cooperative RPG debugger works with supplied
state. SEU F22 can step supported scalar calculations in an isolated editor
session. A breakpoint stops before the instruction. Closing the session
discards local values and breakpoints. These checks do not attach to a live
job or authorize SQL, file writes or a production call.

### Step through a compiled RPG program

Use a direct interactive [CALL](../../libl400/src/service/call/inspection.rs)
on the authenticated terminal. Save the [invoice calculation](../../rpg_frontend/examples/compiler_invoice.rpgle)
as `QGPL/DEVSRC(FREE)` without renumbering its lines. Compile with the
current runtime and matching RPG compiler.

```text
CRTRPGPGM PGM(QGPL/FREE) SRCFILE(QGPL/DEVSRC) SRCMBR(FREE) PARMVAR(PRICE QTY) RESULTVAR(TOTAL)
CALL PGM(QGPL/FREE) PARM(12.50 3) DSPMODE(*CHANNEL) BRKPT(16)
```

Execution pauses before the first statement. Use F6 to enter `AMOUNT`,
then F5 to reach line 16. Check that `WORK.NET` is `37.50` and press F5
to return. F1 opens help. F9 toggles the current breakpoint. PgUp and
PgDn page through read-only variables. F3 and F12 stop the invocation.
The elapsed time limit includes pauses. The caller keeps its job and
transaction and decides when to commit or roll back.

Use `BRKPT(*ENTRY)` or up to 16 distinct executable line numbers separated
by spaces. Breakpoints last for one invocation. The debugger stops at most
256 times and shows at most 128 variables with 64 KiB of values per stop.
It supports newly compiled free-form and fixed-column calculations.
Record, SQL and report entries, nested calls, batch jobs and previously
compiled programs are outside this interface.

The caller needs `*ALL` on the program and `*USE` on its library, source
and the `CALL` and `DSPPGM` commands. Changing the program, editing the
captured source or withdrawing access during a pause prevents continuation.
Resolve the change before trying again. Recompile after editing source.

## Compiler and publication boundary

| Input | Entry point | Contract |
| --- | --- | --- |
| C | `CRTPGM` and [c400c](../../c400_compiler/src/main.rs) | Explicit program or module output, reviewed entry and native link inputs. |
| CL | `CRTCLPGM` and [clc](../../cl_compiler/clc/src/lib.rs) | Shared invocation grammar, declarations, expression checks and generated code. |
| COBOL | `CRTCBLPGM` and [cob400c](../../cob400_compiler/src/main.rs) | Free source by default, explicit fixed source where supported. Separate SQL and record profiles. |
| RPG | `CRTRPGPGM` and [RPG frontend](../../rpg_frontend/src/lib.rs) | Typed source, entry descriptor and explicit bindings validated before native generation. |
| DDS | `CRTPF`, `CRTLF`, `CRTDSPF` and `CRTPRTF` | [Compiled definitions and checked records](D07AL-prtf-layout.md). |

For example, after saving a valid member, run
`CRTCLPGM PGM(QGPL/TEST) SRCFILE(QGPL/QCLSRC) SRCMBR(TEST)`.
Source access needs `*USE` and the destination library needs `*CHANGE`.
`REPLACE(*YES)` additionally needs `*ALL` on the target. Never replace a
different object type. For C or COBOL, [declared includes](../../libl400/src/service/compile/inputs.rs)
pair `INCSRCFILE` with 1–8 distinct `INCSRCMBR` names from one qualified
source file. Capture their exact inputs and the principal source. Reject
implicit traversal and undeclared member substitution.

[The compiler service](../../libl400/src/service/compile.rs) separates
untrusted compiler output from catalog publication. The artifact-only mode
returns bytes. The service checks file identity, size and [ELF structure](../../libl400/src/compiler/elf.rs),
assigns metadata and publishes the result. The [shared bounds](../../libl400/src/compiler.rs)
are 128 MiB per native program, 16 MiB per module, eight modules and 64 MiB
aggregate module input. Diagnostics are bounded to 128 KiB. Use
`OUTPUT(*PRINT)` with an explicit `OUTQ` for a retained compiler listing.
A listing or a temporary artifact does not establish successful publication.

A `*MODULE` is link input. Inspect the bindings of the resulting program
and preserve its source, module and compiler identities. A replaced module
requires an explicit rebuild and new checks. [Service program binding](services.md)
has its own admission rules.

## Language boundaries

### CL

The C backend validates scalar targets, character capacity, decimal
precision and scale, signed integer widths 2, 4 and 8 and logical values.
Preserve supplied parameters through declaration initialization. Distinguish
missing arguments from empty text. Check bounds before updating a target.
A failed assignment must leave the previous value available to the handler.

Conditions support numeric and character comparisons, grouping, `*NOT`,
`*AND` and `*OR` with short-circuit evaluation. Check arithmetic with exact
values and explicit precedence. Loop control, inline conditionals, return and
CPF monitoring follow the parsed block structure. Preserve an unhandled
escape across nested calls. Queue receipts and data-area values require
their declared types. The optional LLVM backend has separate feature tests.
Do not assume feature parity from a successful C build.

[CLJOB1](../../libl400/src/compiler/cl_plan.rs) validates a closed plan before
borrowing the authenticated host. [CLJOB2](../../libl400/src/compiler/cl_dynamic.rs)
uses a parameterized template for reviewed resource hosts. The explicit
`CRTCLPGM` options `L400CTX(*JOB)` and `L400CTX(*JOBPARM)` select these
formats. Bad plan bytes fail in their selected path. A trusted host can
opt into typed literals through [the ingress adapter](../../libl400/src/service/own_services/cl_job/ingress.rs).
The template alone cannot enable arbitrary wire `CALL PARM` or confer native
admission. A controlled stop must preserve the original job and transaction
ownership.

### RPG and COBOL

The [RPG parser](../../rpg_frontend/src/parser.rs) and
[fixed-column adapter](../../rpg_frontend/src/fixed.rs) accept bounded
language subsets. Inspect typed procedures, references, structures, local
record buffers and source positions before selecting the backend. In-memory
evaluation, generated native execution and catalog publication are three
distinct checks.

`SRCFMT(*COLUMN)` accepts standalone D fields with character, packed,
indicator and 5-digit integer types. Traditional C calculations include
`ADD`, `SUB`, `MULT`, `Z-ADD` and `Z-SUB`. The comparison suffixes
`EQ`, `NE`, `GT`, `GE`, `LT` and `LE` work with `IF`, `DOW` and `DOU`.
The editor and debugger use the physical source positions. Unsupported
indicators and operation extenders produce a diagnostic.

Save the [invoice example](../../rpg_frontend/examples/column_invoice.rpgle)
as member `INVOICE` of `APP/QRPGLESRC`, preserving leading spaces. Compile
and call it on a system with the native RPG toolchain. The expected total
is `37.00`.

```text
CRTRPGPGM PGM(APP/INVOICE) SRCFILE(APP/QRPGLESRC) SRCMBR(INVOICE) SRCFMT(*COLUMN) PARMVAR(QTY PRICE) RESULTVAR(TOTAL)
CALL PGM(APP/INVOICE) PARM(3 12.50)
```

[RPGREC1](../../rpg_frontend/src/record_program.rs) combines explicit file
declarations, keys and record mutations with declared SQL cursors.
`CHAIN`, `SETLL` and `READE` can use a leading key prefix. Opening still
validates the entire schema and key directions. Preserve NULL indicators
for fields and keys. Bind the compiled entry through the
[descriptor](../../libl400/src/compiler/rpg_descriptor.rs). Report generation
and display responses use their own declared profiles.

[COBOL record adapters](../../libl400/src/cobol_records.rs) bind working
storage to typed fields and caller-owned cursors. The
[SQL producer](../../libl400/src/compiler/cobol_sql.rs) carries explicit
resources, host slots, null indicators and diagnostics. Validate the
complete target before copy-out. Combined record and SQL operations must
use the same [data session](data.md) and respect the caller's transaction.
A fetched row, end of data and a failed statement need distinct outcomes.
Check each producer's actual accepted forms before translating source.

## Verification

- `cargo test --locked -p clc` checks the shared compiler. Run
  `cargo test --locked --manifest-path rpg_frontend/Cargo.toml` and
  `cargo test --locked --manifest-path source_tools/Cargo.toml` separately.
- Under `scripts/test/`, use `test_source_records.py`, `test_seu_fixed_columns.py`,
  `test_source_compile_options.py`, `test_compiler_identity.py`,
  `test_compiler_artifact_mode.py`, `test_cl_integrated_runtime.py`,
  `test_program_bindings_view.py` and the catalog module suites. Native
  controlled-stop checks require `test_private_native_control.sh` in its
  isolated environment.
- The [native RPG gate](../../scripts/build/rpg_native.sh) uses a pinned
  musl SDK, signed package cache and offline Cargo registry. Preserve both
  build and gate receipts. A host test cannot qualify an installed compiler.
  Consult [dependencies](../DEPENDENCIES.md) and [installed checks](installed-capacity.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
