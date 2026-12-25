/* Standalone C consumer of the generated header and Rust static library. */
#include <stdio.h>
#include "ordline.h"
extern uint32_t l400_rpg_c_fixture(uint8_t *, uint32_t, uint32_t *, uint32_t *);
int main(void) {
    uint8_t payload[4096];
    uint32_t written = 0, checks = 0, status;
    l400_rpg_call_v1 call = ordline_call();
    status = ordline_invoke(&call);
    if (status != L400_RPG_OK) { fprintf(stderr, "C direct invocation status %u\n", status); return 1; }
    status = l400_rpg_c_fixture(payload, sizeof(payload), &written, &checks);
    if (status != 0) { fprintf(stderr, "C fixture line %u after %u checks\n", status, checks); return 1; }
    printf("PASS standalone C -> native RPG: %u assertions; %u typed record bytes\n", checks, written);
    return 0;
}
