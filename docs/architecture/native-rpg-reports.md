# Native RPG report program profile

`PRTFPGM2` connects the existing pure free-RPG native backend to the cataloged
PRTF/report/spool contracts. It is an explicit Linux/400 subset, not general RPG,
IBM printer-file `WRITE`, an ILE ABI or installed acceptance.

The producer executes one compiled body and snapshots one optional qualified
header DS followed by an explicitly ordered list of qualified detail DS. Every
DS must match the actual PRTF record binding exactly. All calculations and record
encodings succeed before any record callback. The shared renderer then validates
all totals/pages before one spool admission. There is no partial successful report,
automatic retry, new job identity or separate database/session.

The supported language is the pure free subset accepted by the existing native
backend (typed expressions, assignments, control flow and supported procedures).
SQL, DCL-F, record I/O and dynamic WRITE are rejected by this report producer.
It does not interpret source at program startup. C/COBOL retain `PRTFPGM1` with
unchanged serialized fields; `PRTFPGM2` adds a required `rpg` object:

```json
{"prefix":"rpgentry","header":"HEADER","details":["LINE1","LINE2","LINE3","LINE4"],"parameters":["INPUTPRICE","INPUTQTY"]}
```

The other configuration fields retain the compiled PRTF manifest, page/total
layout, explicit OUTQ and output name. `version` is 2 and `entry` must be
`rpgentry_prtf_producer_v1`. The manifest is pinned to the definition reviewed at
compile time and resolved again through the current authenticated authority.
Use `Config::new_rpg` to construct a canonical configuration from a real
`CompiledFile` and `ReportPlan`; JSON is bounded to 65536 bytes.

Limits: at most32 global DS and256 fields, 65536 bytes of CHAR storage, at most32
selected output DS including the header, 4 MiB of encoded input buffers and63
ordered text parameters. The submission key is a separate first argument.
Parameters are canonical global or qualified field names. Missing values retain
INZ; supplied values are fully checked before execution. No RESULTVAR messages
are combined with this profile. A selected DS appears once; there is no implicit
loop-to-record emission.

`source_tools`' `rpg400c` accepts `--prtf-config FILE` with the existing source-bound
`--bindings FILE` and explicit SHA256-pinned matching frontend/runtime libraries.
The descriptor must select free source, matching prefix and parameter order, and
empty results. Existing output is refused. The generated main borrows only the
inherited authenticated job channel and context; it does not discover a socket.
The service's `CRTRPGPGM` accepts `RPTSRCFILE`/`RPTSRCMBR`, validates the matching
PARMVAR profile and records `PRTFPGM2` source/config provenance. This development
does not activate an administrator toolchain or publish/call an installed object.

The reproducible source fixture is
[`examples/native_rpg_report/report.rpgle`](../../examples/native_rpg_report/report.rpgle)
with the existing ORDAPP report DDS. Defaults produce4 details,2 pages and the
exact NETSUM `9007199254740992.20`; PRICE `1.25` and QTY `3` produce NETSUM `3.82`.
These are synthetic data. Runtime fixture tests compile/inspect the main ELF,
then load only the ordinary producer function generated from the same native
body. Installed Worker/CALL, physical printing, ISO/ARM64/Alpine and Db2 are
separate, unexecuted acceptance work. F09 and its denied operation remain excluded.

Cloud qualification for this increment:43 distinct Rust tests PASS (7 new),
strict Clippy for core/frontend/producer, formatting, native build/link and TUI
build check. The C/COBOL regressions remain qualified with their existing
libxml212/209 warning; XML is not certified. Earlier symbol-inspection and
fixture-column failures were corrected and retained in local evidence.
