# Service programs and call boundaries

**Waimanu Linux® distribution**

A program enters through the [authenticated runtime](runtime.md). A service
program exposes named procedures to a caller. Publishing a package, binding
an import and admitting executable code are separate decisions. Trace each
one when investigating a rejected call.

## Construction and binding

1. [Compiler packages](../../libl400/src/compiler/service.rs) describe
   bounded build inputs and the procedure contract. `L400SRVC1` and
   `L400SRVC2` identify package formats. The recipe limit is 128 KiB.
   Producers must carry the exact entry, ABI and export types. A successful
   compile provides data for review.
2. [Catalog operations](../../libl400/src/service/service_program.rs)
   implement `CRTSRVPGM`, `DSPSRVPGM` and `L400BNDSRV`. Capture the original
   library, type, attribute, object ID and bytes. Check authority against
   the actual caller. Reject a changed object even when its name matches.
3. [Binding directories](../../libl400/src/service/binding_directory.rs)
   use a private immutable `*FILE/BNDDIR` with a `L400BNDDIR1` manifest.
   `CRTBNDDIR` records 1–8 entries. `DSPBNDDIR` exposes the pinned service
   references. Check the whole contract and imports before entering a
   procedure. Replacement requires an explicit new review.
4. The [static binder](../../libl400/src/service/activation/binder.rs)
   checks the `L400SERVICE1` header, bounded to 32 KiB, and uses
   `l400-service-text-static-v1` for the static text profile. Resolve
   declared imports against registered providers. Validate input shape,
   exact reply format and destination capacity before copy-out.

## Residence and authority

[Activation](../../libl400/src/service/activation.rs) binds owner state to
the original root device and inode, job, UID, GID, profile and groups. The
host constructs this state from an authenticated session. Revalidate the
owner and object at entry and before returning data. Resident state is
private to the job and version. Other jobs get independent instances.

Initialize one slot at a time. Failed initialization leaves an unusable slot.
Changed versions invalidate prior bindings, even after a byte-for-byte
rollback. A failed final check withholds output. It cannot undo a side effect
that already occurred. Stage at most 65,536 output bytes and validate the
caller's buffer before copying. On closure invalidate handles and release
the resident providers according to their ownership rules. Do not infer
permission to reclaim the job's physical namespace from provider teardown.

## Native interfaces

| Boundary | Supported use | Limit |
| --- | --- | --- |
| [Local images](../../libl400/src/compiler/service/image.rs) | Explicit initialization, calls and disposal of reviewed C, COBOL and RPG images. | The freestanding ELF64 little-endian profile and managed language profile have separate validators. Managed code requires an explicitly supplied resident runtime. |
| [Borrowed imports](../../libl400/src/compiler/service/borrowed.rs) | ABI 2 producers can invoke declared procedures through the supplied import table. Mixed graphs can include linked Rust procedures and reviewed language images. | No ambient session, library search or implicit transaction. Bound plan size, call count, depth and work across the graph. |
| [Caller resources](../../libl400/src/compiler/service/resources.rs) | ABI 3 declares resource access explicitly. A reviewed host can lend data and display access to the invocation. | A service cannot create a new identity by presenting a descriptor, digest or constructor result. |
| [Host embedding](../../libl400/src/service/own_services/embedding.rs) | A trusted same-thread provider retains its review and language runtime through teardown. | Native in-process loading is for reviewed project code. It provides no sandbox for arbitrary binaries. |

The [shared budget](../../libl400/src/service/activation/binder/imports/budget.rs)
covers nested imports and local CL calls. Keep one stack and charge work
before executing. An inner call cannot reset a limit. A failed dependency
or stale review blocks that graph. A signature identifies bytes and signer.
It cannot create the host's opaque technical approval.

## Authenticated execution

[Provider configuration](../../libl400/src/service/own_services.rs) binds a
reviewed candidate to the service's root and generation. A host can configure
a provider without admitting it. [Resource commands](../../libl400/src/service/own_services/commands.rs)
keep `CRTSRVPGM` publication distinct from `L400BNDSRV`. The latter checks
the complete contract. `ACTION(*CHECK)` is the default. Administrative
`*ADMIT` and `*REVOKE` change availability for a reviewed candidate.
`*PGM` binds the reviewed export and any display requirement to a program.
The resource service and program attributes are `SRVRES3` and `RSPGM3`.

Each connection keeps a job owner. It lends the current session to the
resource call through normal request handling and history.

- [Data access](../../libl400/src/service/own_services/data.rs) uses the
  current parser, namespace, authorities and physical connection. SQL and
  record operations see the same uncommitted changes. Keep cursor lifetime,
  transaction control and close responsibility with the caller.
- [Display access](../../libl400/src/service/own_services/display.rs) uses
  the existing authenticated channel and a local read-only catalog view.
  Validate display identity before the single-use [exchange](D07AL-prtf-layout.md).
  Opening a nested service connection would lose the original job context.
- [CL calls](../../libl400/src/service/own_services/cl_job.rs) interpret
  the selected plan on that retained job. RPG record procedures and the
  combined COBOL `COBRECSQL1` Context2 path require their own reviewed
  bindings and a live language runtime. The context adapter cannot reinterpret
  a plain SQL-only entry as a combined record/SQL program.

## Checks and remaining scope

`cargo test --locked -p l400 service::activation` exercises binding,
residence and version changes. Under `scripts/test/`, use
`test_service_language_modes.py`, `test_borrowed_service_cli.py`,
`test_resource_languages_cli.py` and `test_resource_service_cli.py`.
The [preliminary implementation](../../libl400/src/service/own_services/preliminary.rs)
links `PRELIM/STEP` with C, RPG and COBOL flows. Preserve native toolchain
and image identities when running `qualify_service_tools.py` and
`qualify_native_languages.py`. Use `installed_services_probe.py` for the
actual installed path. New graphs, runtimes and target architectures each
need their own admission and qualification.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
