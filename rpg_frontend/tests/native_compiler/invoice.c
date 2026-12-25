#include "invoice.h"
#include <stdio.h>

#define CHECK(test) do { if (!(test)) { fprintf(stderr, "check failed at line %d\n", __LINE__); return 1; } } while (0)
int main(void) {
    uint8_t value[64];
    l400_rpg_diagnostic_v1 diagnostic;
    l400_rpg_output_v1 output = {invoice_variable_id("TOTAL", 5), value, sizeof(value), 47};
    l400_rpg_call_v1 call = invoice_call();
    call.outputs = &output;
    call.output_count = 1;
    call.diagnostic = &diagnostic;
    memset(value, '#', sizeof(value));
    CHECK(invoice_invoke(&call) == L400_RPG_OK);
    CHECK(output.length == 5 && memcmp(value, "25.00", 5) == 0 && value[5] == '#');

    l400_rpg_input_v1 inputs[] = {
        {invoice_variable_id("PRICE", 5), (const uint8_t *)"9007199254740992.03", 19},
        {invoice_variable_id("QTY", 3), (const uint8_t *)"2", 1}
    };
    call.inputs = inputs;
    call.input_count = 2;
    CHECK(invoice_invoke(&call) == L400_RPG_OK);
    CHECK(output.length == 20 && memcmp(value, "18014398509481984.06", 20) == 0);
    /* Typed input and arithmetic errors leave all caller output bytes/length intact. */
    memset(value, '#', sizeof(value));
    output.length = 47;
    inputs[1].data = (const uint8_t *)"02";
    inputs[1].length = 2;
    CHECK(invoice_invoke(&call) == L400_RPG_INPUT);
    CHECK(output.length == 47);
    for (unsigned int i = 0; i < sizeof(value); ++i) CHECK(value[i] == '#');
    inputs[0].data = (const uint8_t *)"999999999999999999.99";
    inputs[0].length = 21;
    inputs[1].data = (const uint8_t *)"99999";
    inputs[1].length = 5;
    CHECK(invoice_invoke(&call) == L400_RPG_PROGRAM);
    CHECK(diagnostic.line > 0 && diagnostic.column > 0 && diagnostic.message_length > 0);
    CHECK(output.length == 47);
    for (unsigned int i = 0; i < sizeof(value); ++i) CHECK(value[i] == '#');
    puts("PASS: compiled free RPG, local procedure/DS, exact decimal 18014398509481984.06, typed failures preserve outputs");
    return 0;
}
