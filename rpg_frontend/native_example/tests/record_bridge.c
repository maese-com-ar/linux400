#include "ordline_records.h"
#define TEXT(s) (const uint8_t *)(s), (uint32_t)strlen(s)
#define CHECK(x) do { ++*checks; if (!(x)) return (uint32_t)__LINE__; } while (0)
static int marked(const uint8_t *p, uint32_t n) {
    uint32_t i; for (i = 0; i < n; ++i) if (p[i] != 0x5a) return 0; return 1;
}
uint32_t l400_rpg_record_adapter_fixture(uint8_t *output, uint32_t capacity, uint32_t *written, uint32_t *checks) {
    ordline_in_record_v1 input;
    uint8_t target[ORDLINE_OUT_RECORD_BYTES];
    uint8_t shared[ORDLINE_IN_RECORD_BYTES + ORDLINE_OUT_RECORD_BYTES];
    l400_rpg_diagnostic_v1 diag;
    uint32_t row, length = 77;
    const char *prices[] = {"0.10", "999999.99"};
    const char *qty[] = {"1", "9999999998"};
    if (written == NULL || checks == NULL) return 1;
    *checks = 0;
    CHECK(output != NULL && capacity >= 2u * ORDLINE_OUT_RECORD_BYTES);
    for (row = 0; row < 2; ++row) {
        CHECK(ordline_in_init(&input) == 0);
        CHECK(ordline_in_set_ID(&input, TEXT(row == 0 ? "A1" : "A2")) == 0);
        CHECK(ordline_in_set_NAME(&input, TEXT("Same  ")) == 0);
        CHECK(ordline_in_set_PRICE(&input, TEXT(prices[row])) == 0);
        CHECK(ordline_in_set_QTY(&input, TEXT(qty[row])) == 0);
        CHECK(ordline_in_set_ACTIVE(&input, TEXT("Y")) == 0);
        CHECK(ordline_records(input.bytes, sizeof(input.bytes), target, sizeof(target), &length, &diag) == 0);
        CHECK(length == ORDLINE_OUT_RECORD_BYTES && diag.message_length == 0);
        memcpy(output + row * ORDLINE_OUT_RECORD_BYTES, target, length);
    }
    memset(target, 0x5a, sizeof(target)); length = 77;
    CHECK(ordline_records(NULL, sizeof(input.bytes), target, sizeof(target), &length, &diag) == L400_RPG_ARGUMENT);
    CHECK(ordline_records(input.bytes, sizeof(input.bytes)-1, target, sizeof(target), &length, &diag) == L400_RPG_ARGUMENT);
    CHECK(ordline_records(input.bytes, sizeof(input.bytes), NULL, sizeof(target), &length, &diag) == L400_RPG_ARGUMENT);
    CHECK(ordline_records(input.bytes, sizeof(input.bytes), target, sizeof(target), NULL, &diag) == L400_RPG_ARGUMENT);
    CHECK(ordline_records(input.bytes, sizeof(input.bytes), target, sizeof(target)-1, &length, &diag) == L400_RPG_CAPACITY);
    CHECK(length == 77 && marked(target, sizeof(target)));
    input.bytes[0] ^= 1;
    CHECK(ordline_records(input.bytes, sizeof(input.bytes), target, sizeof(target), &length, &diag) == L400_RPG_INPUT);
    input.bytes[0] ^= 1;
    CHECK(ordline_in_set_PRICE(&input, TEXT("01.00")) == 0);
    CHECK(ordline_records(input.bytes, sizeof(input.bytes), target, sizeof(target), &length, &diag) == L400_RPG_INPUT);
    CHECK(diag.variable == ordline_variable_id("ITEM.PRICE", 10));
    CHECK(length == 77 && marked(target, sizeof(target)));
    CHECK(ordline_in_set_PRICE(&input, TEXT("0.10")) == 0);
    input.bytes[ORDLINE_IN_FIELD_ID_OFFSET + 2u + 2u] = 'X';
    CHECK(ordline_records(input.bytes, sizeof(input.bytes), target, sizeof(target), &length, &diag) == L400_RPG_INPUT);
    input.bytes[ORDLINE_IN_FIELD_ID_OFFSET + 2u + 2u] = 0;
    CHECK(ordline_in_set_QTY(&input, TEXT("9999999999")) == 0);
    CHECK(ordline_records(input.bytes, sizeof(input.bytes), target, sizeof(target), &length, &diag) == L400_RPG_PROGRAM);
    CHECK(diag.line > 20 && diag.message_length > 0);
    CHECK(length == 77 && marked(target, sizeof(target)));
    CHECK(ordline_in_set_QTY(&input, TEXT("1")) == 0);
    CHECK(ordline_in_set_ID(&input, TEXT("A1")) == 0);
    memcpy(shared, input.bytes, sizeof(input.bytes));
    CHECK(ordline_records(shared, sizeof(input.bytes), shared, sizeof(shared), &length, NULL) == L400_RPG_OK);
    CHECK(length == ORDLINE_OUT_RECORD_BYTES && memcmp(shared, output, length) == 0);
    /* All schema/typed-value validation still goes through existing contracts. */
    *written = 2u * ORDLINE_OUT_RECORD_BYTES;
    return 0;
}
/* Static C symbol for a COBOL CALL. No descriptors, offsets or field conversions
   are repeated here: the generated adapter implements the complete transfer. */
uint32_t rpg_record_transform(const uint8_t *input, uint32_t input_length, uint8_t *output, uint32_t output_capacity, uint32_t *written) {
    return ordline_records(input, input_length, output, output_capacity, written, NULL);
}
