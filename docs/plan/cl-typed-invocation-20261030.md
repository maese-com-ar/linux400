# Typed CALL preparation on the real Resource frame — 2026-10-30

`cl_dynamic::Invocation` now prepares bounded CALL argument text without erasing
lexical types. `Context.call_cl_invocation` connects it to the existing authenticated
`call_cl_with` API and a mutable frame supplied by that actual Resource Context.
No dispatcher calls the new helper. The ordinary daemon and its binaries remain
unchanged; direct CLJOB2 wire CALL/PARM stays closed.

## Supported preparation and retained boundaries

The parser preserves argument order, shared reference names, explicit INT2/INT4
constants, quoted characters and untyped decimal spelling. It also distinguishes
absent PARM from an explicitly empty list. Binding still checks the receiver's
exact arity and width; a quoted or untyped number is not silently cast to INT.

Only named `PGM(LIBRARY/PROGRAM)`, optional `PARM(...)` and `DSPMODE(*NONE)` are
prepared, using explicit canonical catalog names. Duplicate/unknown fields,
legacy equals syntax, unqualified or noncanonical targets, LIB resolution,
display channels, NUL and bounded-input violations fail before execution. Existing
limits stay64 arguments,4096 bytes per lexical value and65536 bytes of input.
This remains a smaller supported subset of IBM CALL, not general command support.

`Invocation::parse_interactive` rejects variable references: interactive text has
no declaring CL frame. It does not create a frame, a session variable namespace,
a native admission or an executable wire entry. A trusted producer uses `parse`
and supplies its actual frame to the Context helper. Syntax failure marks the
same invocation budget rejected; catching it cannot accept producer output.

IBM's [CALL parameter contract](https://www.ibm.com/docs/en/i/7.6.0?topic=pp-using-call-program-command-pass-control-called-program)
distinguishes caller-owned variable storage from temporary constant copies and
excludes variables in an interactive CALL. Explicit integer type/length is also
specified there. The preparation layer retains those distinctions; unsupported
character/decimal receivers, expressions and general type defaults remain gated.

## Qualification

187 distinct core tests PASS, including six new parser cases and four new actual
Resource-consumer cases. The previous177 tests are included, not counted again.
TDD first compiled a rejecting parser and observed four expected positive-case
failures; the final implementation passes all six parser cases. Actual Job tests
exercise INT2/INT4 alias writes, private literal cells, unchanged caller Job and
same database object, foreign/unknown frame references, width/arity/lexical/syntax
rejection, work/calls/depth exhaustion and live program/CALL/message authority.
A deliberately catching producer cannot accept output after rejection. The data
driver in these core tests is synthetic; there is no new PostgreSQL run.

Production Clippy with `-D warnings`, targeted rustfmt and diff checks PASS.
The exact profile is private Rust1.99.1/default/opt0/debug0 with the existing e2
dependency graph and historical package-env0.1.0. It is not standard Cargo,
root-default/release, TUI/all-targets or normal daemon qualification. Stable
unprotected test/metadata output paths were reused; no SDK or executable copy
was retained per test block. All430 core source inputs matched the final test
build, and693 protected files plus the pinned current products remained intact.

Peak126,128,128B (120.3MiB),59.5585s cumulative execution, about5.89GiB free.
The512MiB compile limit,300s session,2GiB reserve and existing space gates remain
unchanged. No manual pruning, new credential, DB image/window, normal daemon
replacement or Cargo fingerprint modification.

## Next smallest real gate

The prepared offline gate design uses a separate fixed Resource producer with
`sql=false`, a pure INT2/INT4 alias/message CLJOB2 body and this typed-text helper.
It must publish/admit real OBJIDs and exercise success, malformed input, foreign
frame, rejection/caught-output and revoked admission, then close its own Jobs and
socket durably. Its pure-message fixture/runner still need implementation and
source pinning: the design is not an executed or ready acceptance recipe.

Build a single separate candidate rlib/host from the existing qualified graph,
retaining the normal daemon, current Cargo rlib and earlier PG fixture by hash.
Build remains512MiB/300s; fixture90s including cleanup and64MiB growth, no DB,
network, credential, Docker or pruning. Recheck ordinary wire rejection vectors;
do not connect the dispatcher before its own complete qualification. The private
recipe-design SHA256 is
`23f3354608fa5914ff8cf15814648f783d8a8fa8a83efbb96b51b7d86de89045`.
No additional permission or capacity blocker was encountered in the present block.

General wire copyout/reply mapping, receiver/default types, unsupported inputs,
installed/multiUID/crash qualification and full Cargo remain separate work. Native
C/CL/COBOL and packaging still require `.a`; previous rlib-only qualification does
not qualify a standard dual-output build. The [prior60-control PostgreSQL result](cljob2-pg-result-20261030.md)
remains attributed to source a3ed098 and its separate fixed host, not this API.

[Machine receipt](cl-typed-invocation-20261030.json).
