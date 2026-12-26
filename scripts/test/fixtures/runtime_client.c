#include "l400_runtime.h"
int main(void) {
    const char *file[] = {"FILE"};
    const char *temporary[] = {"QTEMP/CFLOW"};
    const char *record_keys[] = {"FILE", "KEY", "DATA"};
    const char *record_values[] = {"QTEMP/CFLOW", "A", "C data with ' quotes and ) delimiters"};
    const char *library[] = {"LIB"};
    const char *qtemp[] = {"QTEMP"};
    const char *sql[] = {"SQL"};
    const char *statement[] = {"INSERT INTO qgpl.clresult(key,data) SELECT key,data FROM cflow"};
    if (l400_command_keywords("CRTPF", 1, file, temporary)) return 1;
    if (l400_command_keywords("WRTPFM", 3, record_keys, record_values)) return 1;
    if (l400_command_keywords("CHGCURLIB", 1, library, qtemp)) return 1;
    if (l400_command_keywords("STRCMTCTL", 0, 0, 0)) return 1;
    if (l400_command_keywords("RUNSQL", 1, sql, statement)) return 1;
    return l400_command_keywords("COMMIT", 0, 0, 0) ? 1 : 0;
}
