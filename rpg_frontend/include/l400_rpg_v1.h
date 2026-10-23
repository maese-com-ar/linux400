#ifndef L400_RPG_V1_H
#define L400_RPG_V1_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
enum {
    L400_RPG_OK = 0,
    L400_RPG_ARGUMENT = 1,
    L400_RPG_CONTRACT = 2,
    L400_RPG_INPUT = 3,
    L400_RPG_CAPACITY = 4,
    L400_RPG_PROGRAM = 5,
    L400_RPG_INTERNAL = 6
};
enum { L400_RPG_CHAR = 1, L400_RPG_PACKED_TEXT = 2, L400_RPG_IND = 3, L400_RPG_INT16_TEXT = 4 };
typedef struct {
    uint32_t variable;
    const uint8_t *data;
    uint32_t length;
} l400_rpg_input_v1;
typedef struct {
    uint32_t variable;
    uint8_t *data;
    uint32_t capacity;
    uint32_t length;
} l400_rpg_output_v1;
typedef struct {
    uint32_t line;
    uint32_t column;
    uint32_t variable;
    uint32_t message_length;
    uint8_t message[256];
} l400_rpg_diagnostic_v1;
typedef struct {
    uint32_t abi_version;
    const uint8_t *contract;
    uint32_t contract_length;
    const l400_rpg_input_v1 *inputs;
    uint32_t input_count;
    l400_rpg_output_v1 *outputs;
    uint32_t output_count;
    l400_rpg_diagnostic_v1 *diagnostic;
} l400_rpg_call_v1;
typedef struct {
    char name[66];
    uint32_t kind;
    uint32_t max_bytes;
    uint32_t precision;
    uint32_t scale;
} l400_rpg_variable_v1;
/* Caller owns valid aligned descriptor spans and readable/writable byte spans.
   Call, descriptors, contract and optional diagnostic are disjoint from all
   other spans. Input byte spans may alias each other or output byte spans:
   inputs are copied before execution. Output written ranges must be disjoint.
   Counts are at most 256; zero counts permit NULL arrays. A NULL diagnostic is
   allowed. Outputs/data/lengths are untouched on any nonzero return, except the
   optional diagnostic. On success length is set and bytes beyond it are intact.
   Typed values are canonical ASCII, no terminator: CHAR padded, exact decimal
   text, INT(5) signed integer text, IND *ON or *OFF. SQL NULL is not represented
   by a special byte pattern in this ABI; embedded SQL uses a separate host binder.
   No pointer ownership transfer, retained addresses, catalog or job identity. */
#ifdef __cplusplus
}
#endif
#endif
