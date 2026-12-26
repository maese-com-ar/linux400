*> Generated paragraphs; main flow must return before this COPY.
BRD-CHECK.
    MOVE 0 TO BRD-STATUS
    IF BRD-SCHEMA NOT = BRD-EXPECTED-SCHEMA
        MOVE 5 TO BRD-STATUS
    END-IF.
BRD-INIT.
    MOVE LOW-VALUES TO BRD-RECORD
    MOVE BRD-EXPECTED-SCHEMA TO BRD-SCHEMA
    MOVE 0 TO BRD-STATUS BRD-LENGTH
    MOVE LOW-VALUES TO BRD-VALUE.
BRD-GET-RESULT.
    PERFORM BRD-CHECK
    IF BRD-STATUS = 0
        COMPUTE BRD-LENGTH =
            FUNCTION ORD(BRD-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BRD-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF BRD-LENGTH > BRD-F-RESULT-WIDTH
            MOVE 5 TO BRD-STATUS
        ELSE
            PERFORM VARYING BRD-INDEX FROM 1 BY 1
                UNTIL BRD-INDEX > BRD-F-RESULT-WIDTH
                    OR BRD-STATUS NOT = 0
                COMPUTE BRD-OCTET =
                    FUNCTION ORD(BRD-F-RESULT-TEXT(BRD-INDEX:1)) - 1
                END-COMPUTE
                IF BRD-INDEX <= BRD-LENGTH
                    IF BRD-OCTET < 32 OR BRD-OCTET > 126
                        MOVE 5 TO BRD-STATUS
                    END-IF
                ELSE
                    IF BRD-OCTET NOT = 0
                        MOVE 5 TO BRD-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BRD-STATUS = 0
                MOVE LOW-VALUES TO BRD-VALUE
                IF BRD-LENGTH > 0
                    MOVE BRD-F-RESULT-TEXT(1:BRD-LENGTH)
                        TO BRD-VALUE(1:BRD-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BRD-SET-RESULT.
    PERFORM BRD-CHECK
    IF BRD-STATUS = 0
        IF BRD-LENGTH > BRD-F-RESULT-WIDTH
            MOVE 4 TO BRD-STATUS
        ELSE
            PERFORM VARYING BRD-INDEX FROM 1 BY 1
                UNTIL BRD-INDEX > BRD-LENGTH
                    OR BRD-STATUS NOT = 0
                COMPUTE BRD-OCTET =
                    FUNCTION ORD(BRD-VALUE(BRD-INDEX:1)) - 1
                END-COMPUTE
                IF BRD-OCTET < 32 OR BRD-OCTET > 126
                    MOVE 5 TO BRD-STATUS
                END-IF
            END-PERFORM
            IF BRD-STATUS = 0
                MOVE LOW-VALUES TO BRD-F-RESULT-TEXT
                IF BRD-LENGTH > 0
                    MOVE BRD-VALUE(1:BRD-LENGTH)
                        TO BRD-F-RESULT-TEXT(1:BRD-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BRD-LENGTH, 256) + 1)
                    TO BRD-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BRD-LENGTH / 256) + 1)
                    TO BRD-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

BRD-FRAME-INIT.
    MOVE BRD-EXPECTED-CONTRACT TO BRD-CONTRACT
    PERFORM BRD-INIT.
BRD-WORK.
    CALL STATIC "l400_service_cobol_borrowed_work_v1"
        USING BY REFERENCE BRD-HOST BRD-WORK-UNITS
        RETURNING BRD-STATUS
    END-CALL.
