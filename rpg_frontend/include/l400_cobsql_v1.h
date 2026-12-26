/* Existing COBSQL2 borrowed-context ABI 1. C11, same thread, no retained pointers.
   All spans and the exclusive record buffer belong to the caller. This layout
   neither creates a connection nor grants object/SQL authority. A COBOL entry
   receives the address of a context pointer; sql_step receives its value. */
#ifndef L400_COBSQL_CONTEXT_V1_H
#define L400_COBSQL_CONTEXT_V1_H
#include <stdint.h>
typedef uint32_t (*l400_cobsql_step_fn)(void *, uint32_t, uint8_t *, uint32_t);
typedef struct {
    uint32_t abi_version;
    const uint8_t *contract;
    uint32_t contract_length;
    void *data;
    l400_cobsql_step_fn step;
} l400_cobsql_context_v1;
#endif
