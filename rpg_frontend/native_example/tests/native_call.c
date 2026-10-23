#include <stdint.h>
#include <string.h>
#include "ordline.h"
#include "ordmath.h"
#include "ordempty.h"
#include "ordsmall.h"
#include "orditem.h"
#include "orddetail.h"
#define TEXT(s) (const uint8_t *)(s), (uint32_t)strlen(s)
#define CHECK(x) do { ++*checks; if (!(x)) return (uint32_t)__LINE__; } while (0)
static uint32_t variable(const char *name) { return ordline_variable_id(name, (uint32_t)strlen(name)); }
static int marked(const uint8_t *bytes, uint32_t count, uint8_t marker) {
    uint32_t i; for (i = 0; i < count; ++i) if (bytes[i] != marker) return 0; return 1;
}
uint32_t l400_rpg_c_fixture(uint8_t *payload, uint32_t capacity, uint32_t *written, uint32_t *checks) {
    const char *prices[] = {"0.10", "999999.99"};
    const char *quantities[] = {"1", "9999999998"};
    const char *amounts[] = {"0.20", "9999999899000000.01"};
    const char *changed[] = {"2", "9999999999"};
    const uint32_t required = 2u * (ORDDETAIL_RECORD_BYTES + ORDITEM_RECORD_BYTES);
    uint32_t row, i, needed;
    orditem_record_v1 item;
    orddetail_record_v1 detail;
    uint8_t input_data[5][64], output_data[7][64];
    l400_rpg_input_v1 inputs[5];
    l400_rpg_output_v1 outputs[7];
    l400_rpg_diagnostic_v1 diagnostic;
    l400_rpg_call_v1 call = ordline_call();
    const char *input_names[] = {"ITEM.ID", "ITEM.NAME", "ITEM.PRICE", "ITEM.QTY", "ITEM.ACTIVE"};
    const char *output_names[] = {"DETAIL.ID", "DETAIL.NAME", "DETAIL.PRICE", "DETAIL.QTY", "DETAIL.AMOUNT", "ITEM.QTY", "REJECTED"};
    if (written == NULL || checks == NULL) return 1;
    *written = 0; *checks = 0;
    CHECK(payload != NULL && capacity >= required);
    CHECK(ORDLINE_VARIABLE_COUNT == 11);
    CHECK(variable("MISSING") == UINT32_MAX);
    CHECK(ordline_variable_id(NULL, 1) == UINT32_MAX);
    CHECK(ordline_invoke(NULL) == L400_RPG_ARGUMENT);
    call.inputs = inputs; call.input_count = 5; call.outputs = outputs; call.output_count = 7; call.diagnostic = &diagnostic;
    for (row = 0; row < 2; ++row) {
        CHECK(orditem_init(&item) == 0);
        CHECK(orditem_set_ID(&item, TEXT(row == 0 ? "A1" : "A2")) == 0);
        CHECK(orditem_set_NAME(&item, TEXT("Same  ")) == 0);
        CHECK(orditem_set_PRICE(&item, TEXT(prices[row])) == 0);
        CHECK(orditem_set_QTY(&item, TEXT(quantities[row])) == 0);
        CHECK(orditem_set_ACTIVE(&item, TEXT("Y")) == 0);
        CHECK(orditem_get_ID(&item, input_data[0], 64, &needed) == 0); inputs[0].length = needed;
        CHECK(orditem_get_NAME(&item, input_data[1], 64, &needed) == 0); inputs[1].length = needed;
        CHECK(orditem_get_PRICE(&item, input_data[2], 64, &needed) == 0); inputs[2].length = needed;
        CHECK(orditem_get_QTY(&item, input_data[3], 64, &needed) == 0); inputs[3].length = needed;
        CHECK(orditem_get_ACTIVE(&item, input_data[4], 64, &needed) == 0); inputs[4].length = needed;
        for (i = 0; i < 5; ++i) { inputs[i].variable = variable(input_names[i]); inputs[i].data = input_data[i]; }
        memset(output_data, 0x5a, sizeof(output_data));
        for (i = 0; i < 7; ++i) { outputs[i].variable = variable(output_names[i]); outputs[i].data = output_data[i]; outputs[i].capacity = 64; outputs[i].length = 77; }
        CHECK(ordline_invoke(&call) == L400_RPG_OK);
        CHECK(diagnostic.message_length == 0);
        CHECK(outputs[4].length == strlen(amounts[row]) && memcmp(output_data[4], amounts[row], outputs[4].length) == 0);
        CHECK(outputs[5].length == strlen(changed[row]) && memcmp(output_data[5], changed[row], outputs[5].length) == 0);
        CHECK(outputs[1].length == 64 && memcmp(output_data[1], "Same  ", 6) == 0);
        CHECK(outputs[6].length == 4 && memcmp(output_data[6], "*OFF", 4) == 0);
        CHECK(marked(output_data[4] + outputs[4].length, 64 - outputs[4].length, 0x5a));
        CHECK(orddetail_init(&detail) == 0);
        CHECK(orddetail_set_ID(&detail, output_data[0], outputs[0].length) == 0);
        CHECK(orddetail_set_NAME(&detail, output_data[1], outputs[1].length) == 0);
        CHECK(orddetail_set_PRICE(&detail, output_data[2], outputs[2].length) == 0);
        CHECK(orddetail_set_QTY(&detail, output_data[3], outputs[3].length) == 0);
        CHECK(orddetail_set_AMOUNT(&detail, output_data[4], outputs[4].length) == 0);
        CHECK(orditem_set_QTY(&item, output_data[5], outputs[5].length) == 0);
        memcpy(payload + row * ORDDETAIL_RECORD_BYTES, detail.bytes, ORDDETAIL_RECORD_BYTES);
        memcpy(payload + 2u * ORDDETAIL_RECORD_BYTES + row * ORDITEM_RECORD_BYTES, item.bytes, ORDITEM_RECORD_BYTES);
    }
    /* One-parameter calls make every rejection independent of the record fixture. */
    call.input_count = 1; call.output_count = 2;
    inputs[0].variable = variable("ITEM.QTY"); inputs[0].data = (const uint8_t *)"1"; inputs[0].length = 1;
    outputs[0].variable = variable("ITEM.QTY"); outputs[1].variable = variable("DETAIL.AMOUNT");
    for (i = 0; i < 2; ++i) { outputs[i].data = output_data[i]; outputs[i].capacity = 64; outputs[i].length = 77; }
    memset(output_data, 0x5a, sizeof(output_data));
    call.abi_version = 2; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT); call.abi_version = 1;
    --call.contract_length; CHECK(ordline_invoke(&call) == L400_RPG_CONTRACT); ++call.contract_length;
    CHECK(marked(output_data[0], 64, 0x5a) && outputs[0].length == 77);
    call.input_count = 257; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT); call.input_count = 1;
    call.inputs = NULL; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT); call.inputs = inputs;
    inputs[0].variable = UINT32_MAX; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT); inputs[0].variable = variable("ITEM.QTY");
    inputs[1] = inputs[0]; call.input_count = 2; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT); call.input_count = 1;
    inputs[0].data = (const uint8_t *)"01"; inputs[0].length = 2;
    CHECK(ordline_invoke(&call) == L400_RPG_INPUT);
    CHECK(diagnostic.variable == inputs[0].variable && diagnostic.line > 0 && diagnostic.message_length > 0);
    inputs[0].data = NULL; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT);
    inputs[0].data = (const uint8_t *)"9999999999"; inputs[0].length = 10;
    CHECK(ordline_invoke(&call) == L400_RPG_PROGRAM && diagnostic.line > 20);
    CHECK(marked(output_data[0], 64, 0x5a) && outputs[0].length == 77);
    inputs[0].data = (const uint8_t *)"1"; inputs[0].length = 1;
    outputs[1].capacity = 0; CHECK(ordline_invoke(&call) == L400_RPG_CAPACITY); outputs[1].capacity = 64;
    CHECK(marked(output_data[0], 64, 0x5a) && marked(output_data[1], 64, 0x5a));
    CHECK(outputs[0].length == 77 && outputs[1].length == 77);
    outputs[1].data = outputs[0].data; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT); outputs[1].data = output_data[1];
    outputs[1].variable = outputs[0].variable; CHECK(ordline_invoke(&call) == L400_RPG_ARGUMENT); outputs[1].variable = variable("DETAIL.AMOUNT");
    CHECK(marked(output_data[0], 64, 0x5a));
    /* In/out data aliasing is explicitly supported: all inputs are copied first. */
    memcpy(output_data[0], "41", 2); inputs[0].data = output_data[0]; inputs[0].length = 2;
    CHECK(ordline_invoke(&call) == L400_RPG_OK);
    CHECK(outputs[0].length == 2 && memcmp(output_data[0], "42", 2) == 0);
    inputs[0].data = (const uint8_t *)"-1"; inputs[0].length = 2;
    outputs[0].variable = variable("REJECTED"); call.output_count = 1; call.diagnostic = NULL;
    CHECK(ordline_invoke(&call) == L400_RPG_OK);
    CHECK(outputs[0].length == 3 && memcmp(output_data[0], "*ON", 3) == 0);
    inputs[0].variable = variable("REJECTED"); inputs[0].data = (const uint8_t *)"*ON"; inputs[0].length = 3;
    CHECK(ordline_invoke(&call) == L400_RPG_OK);
    inputs[0].data = (const uint8_t *)"*BAD"; inputs[0].length = 4;
    CHECK(ordline_invoke(&call) == L400_RPG_INPUT);
    inputs[0].variable = variable("ITEM.NAME"); inputs[0].data = NULL; inputs[0].length = 0;
    outputs[0].variable = variable("ITEM.NAME");
    CHECK(ordline_invoke(&call) == L400_RPG_OK);
    CHECK(outputs[0].length == 64 && marked(output_data[0], 64, ' '));
    call.input_count = 0; call.inputs = NULL; call.output_count = 0; call.outputs = NULL;
    CHECK(ordline_invoke(&call) == L400_RPG_OK);
    /* Maximum scale with a negative coefficient needs 34 canonical text bytes. */
    call = ordmath_call(); call.inputs = inputs; call.input_count = 1; call.outputs = outputs; call.output_count = 1;
    inputs[0].variable = ordmath_variable_id("TINY", 4);
    inputs[0].data = (const uint8_t *)"-0.0000000000000000000000000000001"; inputs[0].length = 34;
    outputs[0].variable = inputs[0].variable; outputs[0].data = output_data[0]; outputs[0].capacity = 64;
    CHECK(ordmath_variables[inputs[0].variable].max_bytes == 34);
    CHECK(ordmath_invoke(&call) == L400_RPG_OK);
    CHECK(outputs[0].length == 34 && memcmp(output_data[0], inputs[0].data, 34) == 0);
    call = ordempty_call();
    CHECK(ORDEMPTY_VARIABLE_COUNT == 0);
    CHECK(ordempty_variable_id("ANY", 3) == UINT32_MAX);
    CHECK(ordempty_invoke(&call) == L400_RPG_OK);
    call = ordsmall_call(); call.inputs = inputs; call.input_count = 1; call.outputs = outputs; call.output_count = 1;
    inputs[0].variable = ordsmall_variable_id("N", 1);
    inputs[0].data = (const uint8_t *)"-32768"; inputs[0].length = 6;
    outputs[0].variable = ordsmall_variable_id("SAVED", 5); outputs[0].data = output_data[0]; outputs[0].capacity = 64;
    CHECK(ordsmall_variables[inputs[0].variable].kind == L400_RPG_INT16_TEXT);
    CHECK(ordsmall_variables[inputs[0].variable].max_bytes == 6);
    CHECK(ordsmall_invoke(&call) == L400_RPG_OK);
    CHECK(outputs[0].length == 6 && memcmp(output_data[0], "-32768", 6) == 0);
    inputs[0].data = (const uint8_t *)"32767"; inputs[0].length = 5;
    CHECK(ordsmall_invoke(&call) == L400_RPG_PROGRAM);
    inputs[0].data = (const uint8_t *)"32768";
    CHECK(ordsmall_invoke(&call) == L400_RPG_INPUT);
    CHECK(outputs[0].length == 6 && memcmp(output_data[0], "-32768", 6) == 0);
    *written = required;
    return 0;
}
