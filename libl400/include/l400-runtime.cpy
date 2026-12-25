      *> Linux/400 ABI: UTF-8 text or explicit HEX->bytes; u32 lengths/status.
      *> CALL STATIC: BY VALUE SIZE 4 lengths, BY REFERENCE character data.
       01 L400-COMMAND             PIC X(4096).
       01 L400-COMMAND-LENGTH      USAGE BINARY-LONG UNSIGNED.
       01 L400-CPF                 USAGE BINARY-LONG UNSIGNED.
       01 L400-RESULT              PIC X(4096).
       01 L400-RESULT-CAPACITY     USAGE BINARY-LONG UNSIGNED
                                  VALUE 4096.
       01 L400-RESULT-LENGTH       USAGE BINARY-LONG UNSIGNED.
       01 L400-RESULT-STATUS       USAGE BINARY-LONG UNSIGNED.
          88 L400-VALUE            VALUE 0.
          88 L400-NULL             VALUE 1.
          88 L400-NOT-FOUND        VALUE 2.
          88 L400-BUFFER-SMALL     VALUE 3.
          88 L400-BUFFER-INVALID   VALUE 4.
          88 L400-HEX-INVALID      VALUE 5.
