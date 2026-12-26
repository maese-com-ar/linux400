/* CHECKV1 application validation ABI, synchronous and entirely in memory.
 * candidate: borrowed canonical L4DRSP1 CF data, same immutable snapshot for all calls.
 * row: 65535 principal; otherwise zero-based row index, including off-page rows.
 * output: caller-owned scratch for the generated CHECKV1 L400TXT1 record.
 * All scalar pointers are BY REFERENCE, uint32_t / COBOL BINARY-LONG UNSIGNED.
 * All spans/scalars must be valid, aligned where appropriate, and disjoint.
 * Return zero AND exactly capacity bytes written; any other result aborts CF
 * validation without changing form drafts/errors/focus/closed state. Never retain
 * pointers. No rollback of foreign program effects is promised: keep validators pure.
 * CHECKV1: explicit REJECT 0 or 1; FIELD fixed blank-padded 10, FIELDLEN 0..10;
 * MESSAGE1/2 each blank-padded 128; MSGLEN 0..256. Accept requires both lengths 0.
 * Reject requires editable field in current context and printable message 1..256.
 * The host assigns row ID, collects all verdicts, validates all, then applies.
 */
#ifndef L400_DSPF_VALIDATION_V1_H
#define L400_DSPF_VALIDATION_V1_H
#include <stdint.h>
#define L400_DSPF_VALIDATION_MAIN UINT32_C(65535)
typedef uint32_t (*l400_dspf_validator_v1)(const uint8_t *, const uint32_t *,
    const uint32_t *, uint8_t *, const uint32_t *, uint32_t *, void *);
#endif
