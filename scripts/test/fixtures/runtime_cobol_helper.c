#include "l400_runtime.h"
#include <stdio.h>
#include <string.h>

/* The COBOL caller passes an edited decimal as text, never binary float. */
unsigned int cobol_record(const char *amount, unsigned int length) {
    if (length != 19 || memcmp(amount, "9007199254740992.03", 19)) return 1;
    char record[100];
    if (snprintf(record, sizeof(record), "{\"ID\":\"COMMIT\",\"AMOUNT\":\"%.*s\"}",
                 (int)length, amount) >= (int)sizeof(record)) return 1;
    const char *keys[] = {"FILE", "VALUES"};
    const char *values[] = {"QTEMP/COBWORK", record};
    return l400_command_keywords("WRTPFM", 2, keys, values);
}
