# Record, display and printer formats

**Waimanu Linux® distribution**

## Source and catalog

For fixed-column DDS, use sequence numbers or spaces in 1–5, `A` in 6,
`*` in 7 for comments, specification type in 17, name in 19–28, length
or precision in 30–34, data type in 35 and decimals in 36–37. Keywords
start in column 45. A format starts with `R`. Check diagnostics by line
and column. Unknown constructs must not disappear during compilation.

[Data definitions](../../libl400/src/dds.rs) allow one record format, up to
256 fields, 65,536 source bytes and 1,024 bytes per line. `A` fields can have
1–32,766 characters. `P` and `S` represent exact logical decimals with
1–63 digits and an explicit scale. `L`, `T` and `Z` are date, time and
timestamp with length and decimals blank. Specify `ALWNULL` for nullable
fields. `K` declares key components, optionally `DESCEND`. A PF may require
`UNIQUE`. An LF supplies `PFILE` and explicit keys, inheriting the base
fields. The recorded source names the original base. The live link follows
its object identity. See [data access](data.md).

`l400-dds --input balances.dds --kind pf --file QGPL/BALANCES --check`
can test local grammar. Creation requires a service
connection and a second check of the definition, dependencies and authority.
The service commits PF/LF source and definition together. For display and
printer objects, capture an authorized source member, validate its format
and publish the compiled `*FILE`. Inspect the result before binding.

```text
CRTPRTF FILE(ORDAPP/REPORT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(REPORT)
L400DSPPRT PRTF(ORDAPP/REPORT)
CRTDSPF FILE(ORDAPP/DISPLAY) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(DISPLAY)
L400DSPDSP DSPF(ORDAPP/DISPLAY)
```

[Compiled descriptions](../../format_file/src/lib.rs) use `L400FMTFILE1`.
In-memory preflight bounds files and references to 256 each and manifests
to 262,144 bytes. A matching layout settles structural compatibility.
Check catalog identity, current authority and source provenance separately.

## Display and printer layout

The [layout parser](../../prtf_compiler/src/parser.rs) uses printable ASCII,
LF or CRLF, up to 65,536 bytes, 132 columns per line, 32 distinct nonempty
formats and 128 fields per format. A name begins with an uppercase letter,
then uppercase letters, digits or underscore, up to ten characters. Use
explicit line 39–41 and column 42–44, both 1–255. Reject overlap and output
beyond column 255, accounting for the full rendered width.

| Item | Required representation |
| --- | --- |
| Character | `A`, length 1–255 and blank decimals. Left align without truncation. |
| Decimal | `S`, 1–31 digits and explicit scale 0 through precision. Fixed-point canonical text, no exponent, leading plus, superfluous zeros, negative zero or rounding. |
| Constant | Blank name, type, length, decimals and usage. Quote nonempty text with apostrophes and double embedded apostrophes. |
| Printer-only page number | `PAGNBR` on an unnamed field with blank type, length, decimals and usage. Four right-aligned columns. |
| Usage in column 38 | Printer output uses `O` or blank. Named display fields require `I`, `O` or `B`. |

For a decimal, reserve `max(1, precision − scale) + scale + (scale > 0) + 1`
columns, including space for the sign. Display the sign only when negative.
`Field::decimal_value` and `decimal_text` use the compiled scale and reject
overflow. A logical decimal alone specifies no packed binary layout.

## Printer files and report publication

[ReportPlan](../../prtf_compiler/src/render.rs) selects a mandatory detail
format, optional header and total, page size and explicit sum bindings.
The roles use distinct formats. Include exactly the declared field names.
Use equal decimal scales on both ends of a sum. Accumulate checked `i128`
coefficients and validate the final target precision.

Pages have 1–255 lines and columns. Repeat the header, place whole details
in input order and add the total once, starting a new page if necessary.
Reject any block that cannot fit below the header. An empty report still
has one page and zero totals where declared. The limits are 10,000 rows,
256 pages and 1,048,576 text cells. Validate the complete report before
returning it. Strip trailing spaces per line, end pages with LF and separate
them with FF followed by LF.

The pure renderer does no I/O. [Report collection](../../libl400/src/report_spool.rs)
checks the cataloged plan and typed header/detail buffers. Its input budget
is 4 MiB and spool payload limit is 65,536 bytes. A valid rendered result
can still exceed the output limit. Bind publication to the request and
[output queue](messaging.md). A native report producer, including the RPG
`PRTFPGM2` profile, cannot certify printer delivery.

## Display session and language buffers

[DisplayPlan](../../dspf_compiler/src/lib.rs) selects a main format for
24×80 or 27×132 and optionally a distinct subfile format, first row, page
size and capacity. Position complete row blocks without overlap. Validate
editable fields on all pages, including hidden drafts. Full conditional
DDS, general `SFLCTL` behavior and implicit device control remain outside
this layout contract.

Declare `CF01`–`CF24` or `CA01`–`CA24` on the main record or a dedicated
continuation. Each declaration may name an indicator 01–99 and a label.
Once keys are declared, only those declarations apply. Without a table,
F1, F3 and F12 retain help, exit and cancel behavior.

- A CF response validates and transfers the complete submission. On error,
  preserve edits and focus the first rejected field.
- A CA response discards local drafts without calling the data validator.
  It returns the key and optional indicator without field data. The caller's
  input record must remain untouched.
- Each completed exchange has one response. Repeated or released keyboard
  events must not produce a second action.

[Record bindings](../../format_bindings/src/lib.rs) encode `L4T1`, a
little-endian 16-bit schema length, canonical ASCII `L400TXT1` schema and
one slot per named field in declaration order. Each slot begins with a
little-endian 16-bit used length and has a fixed width with zero padding.
Preserve trailing spaces within the used bytes. Compare the complete schema
and exact record size, at most 65,535 bytes, before copying. Constants and
page numbers occupy no slots.

[The exchange](../../libl400/src/display_exchange.rs) binds the program
record to a single cataloged display. The [byte transport](../../libl400/src/display_transport.rs)
carries framed events on the authenticated caller's existing channel.
The format codec cannot create a session or bypass display authority.

## Checks

```sh
cargo test --locked --manifest-path prtf_compiler/Cargo.toml
cargo run --locked --manifest-path prtf_compiler/Cargo.toml --example ordapp_preview
cargo test --locked --manifest-path dspf_compiler/Cargo.toml
cargo test --locked --manifest-path format_bindings/Cargo.toml
cargo test --locked --manifest-path format_file/Cargo.toml
```

The preview uses synthetic rows. Use `scripts/test/test_dds_compiler.py`
for syntax and `scripts/test/test_runtime_database.py --dds` for database
effects. For application evidence, follow the [order example](orders.md)
through display validation, transaction and retained output.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
