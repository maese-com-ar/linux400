#include "column.h"
#include <stdio.h>

#define CHECK(test) do { if (!(test)) { fprintf(stderr, "check failed at line %d\n", __LINE__); return 1; } } while (0)
int main(void) {
    uint8_t total[16], number[16], note[16];
    l400_rpg_diagnostic_v1 diagnostic;
    l400_rpg_output_v1 outputs[] = {
        {column_variable_id("TOTAL", 5), total, sizeof(total), 11},
        {column_variable_id("N", 1), number, sizeof(number), 12},
        {column_variable_id("NOTE", 4), note, sizeof(note), 13}
    };
    l400_rpg_call_v1 call = column_call();
    call.outputs = outputs;
    call.output_count = 3;
    call.diagnostic = &diagnostic;
    CHECK(column_invoke(&call) == L400_RPG_OK);
    CHECK(outputs[0].length == 4 && memcmp(total, "0.40", 4) == 0);
    CHECK(outputs[1].length == 1 && number[0] == '6');
    CHECK(outputs[2].length == 8 && memcmp(note, "A; B    ", 8) == 0);
    l400_rpg_input_v1 input = {column_variable_id("PHASE", 5), (const uint8_t *)"1", 1};
    call.inputs = &input;
    call.input_count = 1;
    memset(total, '#', sizeof(total));
    memset(number, '#', sizeof(number));
    memset(note, '#', sizeof(note));
    CHECK(column_invoke(&call) == L400_RPG_PROGRAM);
    CHECK(diagnostic.line == 22 && diagnostic.column > 0);
    CHECK(outputs[0].length == 4 && outputs[1].length == 1 && outputs[2].length == 8);
    for (unsigned int i = 0; i < sizeof(total); ++i) CHECK(total[i] == '#' && number[i] == '#' && note[i] == '#');
    puts("PASS: compiled column RPG, loops/ITER/LEAVE/RETURN, physical overflow line 22, no partial outputs");
    return 0;
}
