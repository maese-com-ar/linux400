# R06/F05: binary queue input and result-buffer ABI

Decision, 2026-10-18, from66942cd884719650836cf17260cd93c9694d9141. Extend the
existing binary/keyed contract, without changing queue storage or legacy text.

Metadata58 supersedes only its FIFO empty-send/receive limitation with
[D05AJ](D05AJ-fifo-binary-receive.md); keyed semantics and cached accessor ABI
remain as specified below. The following describes the metadata57 checkpoint.

Metadata57: SNDDTAQ accepts exactly one of MSG(text) and DATAHEX(hex). DATAHEX
must be nonempty ASCII hex, even length, encoding1..64512 bytes; upper/lowercase
digits are accepted. Prefixes, whitespace, invalid digits, odd lengths, both
fields and missing payload fail before enqueue. This is an explicit Linux/400
encoding extension, not IBM command compatibility. The bound applies to the
new input path; it does not silently redefine legacy MSG or FIFO core limits.
Existing library/object authority, KEYHEX, OBJID and persistence checks apply.
Legacy DTAQ creation grants PUBLIC USE through the common catalog; that default
is unchanged. The revocation fixture explicitly makes its synthetic queue's
PUBLIC authority EXCLUDE before granting the two test peers their own rights.

KEYED receive already returns exact DATA_HEX, selected KEYHEX and original
SEARCH_KEYHEX. The new native l400_result_hex_field(table,row,column,buffer,
capacity,length) decodes one explicitly hex-encoded cached result field. It
copies all bytes including NUL/FF, without padding or terminator, leaving bytes
beyond the returned length untouched. The caller chooses a field using its
known response schema; this API does not infer application types from text.

Status0=value,1=NULL,2=absent,3=small buffer,4=invalid buffer/size,5=invalid hex.
Length counts decoded bytes. Small buffers report required length without any
partial write. Malformed hex leaves length0 and the whole destination intact.
Empty hex is a valid empty value for this generic accessor; sending an empty
queue message through DATAHEX is rejected. Null/absent preserve the buffer.
Pointer/alignment/non-overlap requirements match the existing unsafe C ABI.
The copybook adds the L400-HEX-INVALID condition; native lengths/status are u32.

The accessor preserves CPF and the current thread's cached response. It never
sends a command, receives another entry, reconnects or retries. After status3,
the caller may allocate a larger buffer and repeat the accessor against that
same cached response, not RCVDTAQ. Any later command replaces the cached result;
an error removes old rows. Invalid encoding must be handled using the accessor
status even when the preceding command CPF was successful.

Exact consuming roundtrip is qualified for the existing keyed receipt. FIFO
DATAHEX send and DSPDTAQ view preserve bytes, but FIFO RCVDTAQ retains its legacy
lossy UTF-8 message interface. No new binary FIFO receipt or typed/mutable CL
destination is implied. Existing C/COBOL command-buffer transport remains text
with explicit hex; this is not a new typed native call/boolean ABI.

Formats1 FIFO/2 keyed, identity, on-disk data and kernel allowlist do not change.
No migration, server token, application ACK, retry/exactly-once guarantee, global
quota, wait fairness, general backend/CL ABI, backup/replay or cross-host identity
policy is introduced. A lost command response remains uncertain. Decoder errors
do not undo a receive that already completed. Existing frame and queue bounds
continue to apply; the keyed data bound makes its structured receipt finite.

Tests use synthetic data: all256 byte values, strict malformed/ambiguous input,
64512 boundary including worst-case NUL JSON escaping, buffer queries, no partial write/padding, empty/NULL/absent,
per-thread caches and CPF preservation. Native C and COBOL use real runtime
sessions and the cached toolchain; a separate existing cross-UID fixture checks
USE/CHANGE/revocation and binary persistence across runtime restart. No tools,
credentials, user mappings, host security or infrastructure are changed.
This does not accept F05/G05, installed ISO, ARM64 or kernel/full gates.
